//! Narrowed reads and conditions through the API (INT-006, D-227, D-228):
//! a read the checker narrowed is the contract's `Narrowed` around the
//! plain read, cast to the type the checker gave it, whoever assigns the
//! variable; a condition, `!`, `&&`, `||`, `??`, `? :`, `===` and `!==`
//! take a value of any type (an operator whose right operand TypeScript
//! leaves out of its type is its left operand); `typeof x`
//! beside a tag is a `TypeofTag`; `x!` is a `NonNullAssert`. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/169_*.ts` and on).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::{runtime, typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::narrowing::{
    BindingId, CastInfo, CastKind, ReferencePath, ScopeId, cast_info_for,
};
use submilli_front_end::typed_ast::{
    Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind, TypeofTagKind,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{
    BinOp, Diagnostic, ExprId, FileId, MangledName, PackageDeclaration, Span, Type, TypedAst, UnOp,
    ValueKind, ValueSymbol,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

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

fn not_lowered_message(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The span of the last `needle` of `source`.
fn last_span(source: &str, needle: &str) -> Span {
    let start = u32::try_from(source.rfind(needle).expect("the needle")).unwrap();
    Span::new(FILE, start, start + u32::try_from(needle.len()).unwrap()).unwrap()
}

fn mangled(name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol("main", name)
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

/// A narrowed read of a tree.
#[derive(Debug)]
struct NarrowedRead<'t> {
    path: &'t ReferencePath,
    source: &'t TypedExpr,
    binding: &'t str,
    cast_info: &'t CastInfo,
    inner: &'t TypedExpr,
    node: &'t TypedExpr,
}

/// The narrowed reads of `typed_ast`, in the tree's order.
fn narrowed_reads(typed_ast: &TypedAst) -> Vec<NarrowedRead<'_>> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|node| match &node.kind {
            TypedExprKind::Narrowed {
                path,
                source,
                binding,
                cast_info,
                inner,
            } => {
                assert_eq!(binding.span, node.span);
                Some(NarrowedRead {
                    path,
                    source: typed_ast.try_expr(*source).unwrap(),
                    binding: &binding.name,
                    cast_info,
                    inner: typed_ast.try_expr(*inner).unwrap(),
                    node,
                })
            }
            _ => None,
        })
        .collect()
}

/// The one expression of `typed_ast` that `pick` takes.
fn only<'t, T>(typed_ast: &'t TypedAst, pick: impl Fn(&'t TypedExpr) -> Option<T>) -> T {
    let mut found: Vec<T> = expressions(typed_ast)
        .into_iter()
        .filter_map(pick)
        .collect();
    assert_eq!(found.len(), 1, "{:#?}", expressions(typed_ast));
    found.remove(0)
}

fn nullable(ty: Type) -> Type {
    Type::union(vec![ty, Type::Null])
}

#[test]
fn a_narrowed_read_is_the_plain_read_cast_and_read_back_through_its_binding() {
    let source = "function f(s: string | null): number {\n  if (s === null) {\n    return 0;\n  }\n  return s.length;\n}\n";
    let typed_ast = lowered(source);
    let reads = narrowed_reads(&typed_ast);
    let [read] = reads.as_slice() else {
        panic!("{reads:#?}");
    };
    // The path names the parameter, in its function's scope.
    let path = ReferencePath::root(BindingId::Local {
        name: "s".to_string(),
        decl_scope: ScopeId(1),
    });
    assert_eq!(*read.path, path);
    // The source is the plain read, at the declared type.
    let span = last_span(source, "s.length");
    let span = Span::new(FILE, span.start, span.start + 1).unwrap();
    assert!(matches!(
        &read.source.kind,
        TypedExprKind::LocalRef { ident, boxed: false } if ident.name == "s" && ident.span == span
    ));
    assert_eq!(read.source.ty, nullable(Type::String));
    assert_eq!(read.source.span, span);
    // The binding is the read's own, read back at the narrowed type.
    assert_eq!(read.binding, "#narrow_0");
    assert!(matches!(
        &read.inner.kind,
        TypedExprKind::LocalNarrowRef { binding, path: read_path }
            if binding.name == "#narrow_0" && binding.span == span && *read_path == path
    ));
    assert_eq!(read.inner.ty, Type::String);
    assert_eq!(read.inner.span, span);
    assert_eq!(read.node.ty, Type::String);
    assert_eq!(read.node.span, span);
    // The cast is the contract's between the two types.
    assert_eq!(
        *read.cast_info,
        CastInfo {
            from_ty: nullable(Type::String),
            to_ty: Type::String,
            cast_kind: CastKind::NonNull,
        }
    );
    // The read that the condition compares is the declared one: no other
    // node of the tree is a narrowed one, and every narrowed type has its
    // runtime test.
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::String));
    assert_eq!(
        expressions(&typed_ast)
            .iter()
            .filter(|expr| matches!(expr.kind, TypedExprKind::LocalRef { .. }))
            .count(),
        2
    );
}

#[test]
fn the_cast_of_a_narrowed_read_is_the_contracts_between_its_two_types() {
    // (A class since SUB-489, INT-123.)
    let map = |args: Vec<Type>| Type::ClassRef {
        mangled: submilli_front_end::mangle::package_symbol("submilli:prelude", "Map"),
        package: submilli_front_end::Package::prelude(),
        name: "Map".to_string(),
        args,
    };
    for (declared, condition, from, to, kind) in [
        (
            "number | null",
            "x !== null",
            nullable(Type::Number),
            Type::Number,
            CastKind::Unbox,
        ),
        (
            "string | undefined",
            "x !== undefined",
            Type::union(vec![Type::String, Type::Undefined]),
            Type::String,
            CastKind::NonNull,
        ),
        (
            "unknown",
            "typeof x === \"string\"",
            Type::Unknown,
            Type::String,
            CastKind::RefSubtype,
        ),
        (
            "unknown",
            "typeof x === \"number\"",
            Type::Unknown,
            Type::Number,
            CastKind::Unbox,
        ),
        (
            "string[] | null",
            "x !== null",
            nullable(Type::Array(Box::new(Type::String))),
            Type::Array(Box::new(Type::String)),
            CastKind::NonNull,
        ),
        (
            "Map<string, number> | null",
            "x !== null",
            nullable(map(vec![Type::String, Type::Number])),
            map(vec![Type::String, Type::Number]),
            CastKind::RefSubtype,
        ),
        (
            "string | number",
            "typeof x !== \"number\"",
            Type::union(vec![Type::String, Type::Number]),
            Type::String,
            CastKind::NonNull,
        ),
        (
            "boolean",
            "x",
            Type::Boolean,
            Type::BooleanLiteral(true),
            CastKind::Unbox,
        ),
        (
            "number",
            "x === 2",
            Type::Number,
            Type::NumberLiteral(LiteralF64(2.0)),
            CastKind::Unbox,
        ),
    ] {
        let source = format!(
            "function f(x: {declared}): number {{\n  if ({condition}) {{\n    const y = x;\n  }}\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let reads = narrowed_reads(&typed_ast);
        let [read] = reads.as_slice() else {
            panic!("{declared}: {reads:#?}");
        };
        assert_eq!(read.source.ty, from, "{declared}");
        assert_eq!(read.node.ty, to, "{declared}");
        assert_eq!(read.inner.ty, to, "{declared}");
        assert_eq!(
            *read.cast_info,
            CastInfo {
                from_ty: from.clone(),
                to_ty: to.clone(),
                cast_kind: kind,
            },
            "{declared}"
        );
        assert_eq!(*read.cast_info, cast_info_for(from, to), "{declared}");
    }
}

#[test]
fn each_narrowed_read_has_a_binding_of_its_own_and_names_its_locals_scope() {
    // The parameters' scope is the function's first, its body's block the
    // second, and each block after it one more, in the order they open;
    // a local declared after a block closed is its own block's. The next
    // function's go on.
    let source = "function f(a: number | null, flag: boolean): number {\n  if (flag) {\n    const early: number | null = flag ? 1 : null;\n    if (early !== null) {\n      return early;\n    }\n  }\n  let b: number | null = flag ? 1 : null;\n  if (a !== null && b !== null) {\n    const c: number | undefined = flag ? a : undefined;\n    if (c !== undefined) {\n      return a + b + c;\n    }\n  }\n  return 0;\n}\nfunction g(d: string | null): string {\n  return d === null ? \"\" : d;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<(&str, String, u32)> = narrowed_reads(&typed_ast)
        .iter()
        .map(|read| match &read.path.root {
            BindingId::Local { name, decl_scope } => {
                assert!(read.path.chain.is_empty());
                (read.binding, name.clone(), decl_scope.0)
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        reads,
        [
            // `flag` is `true` inside its own check.
            ("#narrow_0", "flag".to_string(), 1),
            ("#narrow_1", "early".to_string(), 3),
            ("#narrow_2", "a".to_string(), 1),
            ("#narrow_3", "a".to_string(), 1),
            ("#narrow_4", "b".to_string(), 2),
            ("#narrow_5", "c".to_string(), 5),
            ("#narrow_6", "d".to_string(), 7),
        ]
    );
}

#[test]
fn a_read_whose_two_types_are_one_in_the_contract_is_the_plain_read() {
    // A place declared `NoInfer<T>` holds a `T`: the checker's type of
    // the read is not the declared one, and the mark is no narrowing.
    let typed_ast = lowered("function f<T>(x: NoInfer<T>, y: T): T {\n  return x;\n}\n");
    assert!(narrowed_reads(&typed_ast).is_empty());
    let value = returned(&typed_ast);
    assert!(matches!(value.kind, TypedExprKind::LocalRef { .. }));
    assert_eq!(value.ty, Type::TypeVar("T".to_string()));
}

#[test]
fn a_global_of_the_script_is_narrowed_by_its_mangled_name() {
    // A `const`, and a `let` that only the top level assigns: narrowed at
    // the top level and in a function.
    let source = "const name: string | null = \"abc\";\nconst size = name.length;\nlet count: number | null = null;\ncount = 2;\nconst twice = count * 2;\nfunction f(): number {\n  if (count !== null) {\n    return count;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<(BindingId, Type, Type)> = narrowed_reads(&typed_ast)
        .iter()
        .map(|read| {
            let TypedExprKind::GlobalRef { mangled, .. } = &read.source.kind else {
                panic!("{read:#?}");
            };
            assert_eq!(read.path.root, BindingId::Global(mangled.clone()));
            (
                read.path.root.clone(),
                read.source.ty.clone(),
                read.node.ty.clone(),
            )
        })
        .collect();
    assert_eq!(
        reads,
        [
            (
                BindingId::Global(mangled("name")),
                nullable(Type::String),
                Type::String
            ),
            (
                BindingId::Global(mangled("count")),
                nullable(Type::Number),
                Type::Number
            ),
            (
                BindingId::Global(mangled("count")),
                nullable(Type::Number),
                Type::Number
            ),
        ]
    );
}

/// The types the narrowed reads of `name` in `typed_ast` are narrowed to.
fn narrowed_types(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    narrowed_reads(typed_ast)
        .iter()
        .filter(|read| match &read.source.kind {
            TypedExprKind::LocalRef { ident, .. }
            | TypedExprKind::GlobalRef { name: ident, .. } => ident.name == name,
            _ => false,
        })
        .map(|read| read.node.ty.clone())
        .collect()
}

#[test]
fn a_read_of_a_variable_another_function_assigns_is_narrowed_as_typescript_narrows_it() {
    // Row `narrowing-across-calls` (O-127, D-1021): a variable that another
    // function assigns keeps the narrowing past the call, and the read is a
    // `Narrowed` of the place, which the runtime reads and checks where a
    // use needs the type; so does the value read into a `const`.
    let source = "let found: string | null = null;\nfunction find(): void {\n  found = \"x\";\n}\nfunction main(): number {\n  if (found !== null) {\n    find();\n    return found.length;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(narrowed_types(&typed_ast, "found"), [Type::String]);
    assert!(matches!(
        narrowed_reads(&typed_ast)[0].path.root,
        BindingId::Global(_)
    ));
    let source = "let found: string | null = null;\nfunction find(): void {\n  found = \"x\";\n}\nfunction main(): number {\n  const value = found;\n  if (value !== null) {\n    find();\n    return value.length;\n  }\n  return 0;\n}\n";
    assert_eq!(narrowed_types(&lowered(source), "value"), [Type::String]);
    assert_eq!(narrowed_types(&lowered(source), "found"), []);
    // The flag a function sets, read at the top level.
    let source = "let done = false;\nfunction finish(): void {\n  done = true;\n}\nfinish();\nconst seen = done;\n";
    assert_eq!(
        narrowed_types(&lowered(source), "done"),
        [Type::BooleanLiteral(false)]
    );
    // The lazily filled global its one writer reads, with no call between
    // that may run it again (O-132): narrowed as TypeScript narrows it.
    let source = "let cache: string | null = null;\nfunction get(): string {\n  if (cache === null) {\n    cache = \"v\";\n  }\n  return cache;\n}\n";
    assert_eq!(narrowed_types(&lowered(source), "cache"), [Type::String]);
    // A variable that only its own function assigns, a parameter too.
    let source = "function main(p: number | null): number {\n  let x: number | null = null;\n  x = 1;\n  if (p === null) {\n    p = 2;\n  }\n  return x + p;\n}\n";
    assert_eq!(narrowed_reads(&lowered(source)).len(), 2);
}

#[test]
fn an_and_has_both_operands_types_where_its_left_operand_may_be_falsy() {
    // Row `and-falsy-operand` (O-129, D-232): the pin types `a && b` as
    // the falsy part of `a`'s type or `b`'s, and a type parameter, `{}`
    // and `number`'s `NaN` have no falsy part to it, though their values
    // may be falsy; in `submilli` mode such a member is kept whole, so the
    // node has both operands' types, and both operands are lowered.
    let and_of = |typed_ast: &TypedAst| {
        only(typed_ast, |expr| {
            matches!(expr.kind, TypedExprKind::Binary { op: BinOp::And, .. })
                .then(|| expr.ty.clone())
        })
    };
    let typed_ast = lowered(
        "function f<T>(x: T, y: number): number | T {\n  const v = x && y;\n  return v;\n}\n",
    );
    assert_eq!(
        and_of(&typed_ast),
        Type::union(vec![Type::Number, Type::TypeVar("T".to_string())])
    );
    let typed_ast = lowered(
        "function f(s: string | null, u: unknown): unknown {\n  return (u || s) && s !== null;\n}\n",
    );
    // (`u || s` is `{} | null` to the pin, and `{}` may be falsy.)
    assert_eq!(
        and_of(&typed_ast),
        Type::union(vec![
            Type::Boolean,
            Type::Null,
            Type::Object {
                fields: std::collections::BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
            },
        ])
    );
    // `n && s` is a `number` or `s`'s type: `NaN` is falsy too.
    let typed_ast =
        lowered("function f(n: number, s: string): string | number {\n  return n && s;\n}\n");
    assert_eq!(
        and_of(&typed_ast),
        Type::union(vec![Type::String, Type::Number])
    );
    // A use that needs the pin's narrower type is a type error.
    for source in [
        "function f<T>(x: T, y: number): number {\n  const v = x && y;\n  return v;\n}\n",
        "function f(n: number, s: string): string | 0 {\n  return n && s;\n}\n",
    ] {
        assert!(
            messages(source)
                .iter()
                .any(|message| message.contains("is not assignable to type")),
            "{source}"
        );
    }
}

#[test]
fn a_value_of_an_object_type_a_primitive_is_assignable_to_may_be_falsy() {
    // Row `object-type-truthiness` (O-131, D-234): TypeScript assigns a
    // `number` to `Number` and a `string` to `String`, and in `submilli`
    // mode such a type has `{}`'s facts: `!n` is a `boolean`, `s || d`
    // keeps both operands, `n && y` has both operands' types, and a read
    // after `if (n)` returned is no `never`.
    let typed_ast = lowered("function f(n: Number): boolean {\n  return !n;\n}\n");
    assert_eq!(returned(&typed_ast).ty, Type::Boolean);
    let source = "function f(s: String, d: string): String {\n  return s || d;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        matches!(
            returned(&typed_ast).kind,
            TypedExprKind::Binary { op: BinOp::Or, .. }
        ),
        "{:?}",
        returned(&typed_ast)
    );
    let typed_ast =
        lowered("function f(n: Number, y: string): Number | string {\n  return n && y;\n}\n");
    assert!(
        matches!(
            returned(&typed_ast).kind,
            TypedExprKind::Binary { op: BinOp::And, .. }
        ),
        "{:?}",
        returned(&typed_ast)
    );
    let source = "function f(n: Number): number {\n  if (n) {\n    return 1;\n  }\n  const m = n;\n  return 0;\n}\n";
    assert_eq!(narrowed_types(&lowered(source), "n"), []);
    // `typeof` may name the primitive such a value holds.
    let source = "function f(h: Number | string): string | Number {\n  if (typeof h === \"object\") {\n    return \"object\";\n  }\n  return h;\n}\n";
    assert_eq!(narrowed_types(&lowered(source), "h"), []);
    // A use that needs the pin's narrower type is a type error.
    for source in [
        "function f(n: Number, y: string): string {\n  return n && y;\n}\n",
        "function f(h: Number | string): string {\n  if (typeof h === \"object\") {\n    return \"object\";\n  }\n  return h;\n}\n",
    ] {
        assert!(
            messages(source)
                .iter()
                .any(|message| message.contains("is not assignable to type")),
            "{source}"
        );
    }
}

#[test]
fn a_read_in_a_loop_has_the_type_of_a_finished_analysis() {
    // Row `loop-incomplete-narrowing` (O-130, built by PRF-026): the pin's
    // flow walk gives a read in a loop a type of an analysis it had not
    // finished, and `submilli` mode gives the read the type of the
    // finished analysis.
    // A loop's result cached while an enclosing analysis is in progress:
    // the pin reads `b` in the inner loop as a `string`, though the outer
    // loop's second turn assigned it `true`; the finished analysis reads
    // both.
    let source = "function f(p: number): string {\n  let acc = \"\";\n  let b: boolean | string = \"q\";\n  let k1 = 0;\n  while (k1 < 2) {\n    k1 = k1 + 1;\n    b = b;\n    let k3 = 0;\n    while (k3 < 1) {\n      k3 = k3 + 1;\n      acc = acc.concat(String(b), \",\");\n    }\n    if (p > 0) {\n      b = true;\n    }\n  }\n  return acc;\n}\n";
    let typed_ast = lowered(source);
    let read_at = |typed_ast: &TypedAst, span: Span| {
        narrowed_reads(typed_ast)
            .into_iter()
            .find(|read| read.node.span == span)
            .map(|read| read.node.ty.clone())
    };
    assert_eq!(
        read_at(&typed_ast, last_span(source, "b), \",\"").with_len(1)),
        Some(Type::Union(vec![Type::String, Type::BooleanLiteral(true)]))
    );
    // The same with no assignment of a variable to itself: the pin reads
    // `a` as `false` where it is compared with `b`, though `b = "t"`
    // reaches it through `a = b`; the finished analysis reads both.
    let source = "function f(): string {\n  let a: string | boolean = false;\n  let b: string | boolean = false;\n  let k1 = 0;\n  while (k1 < 2) {\n    k1 = k1 + 1;\n    a = b;\n    let k2 = 0;\n    while (k2 < 2) {\n      k2 = k2 + 1;\n      if (a === b) {\n        b = a;\n        b = \"t\";\n      }\n    }\n  }\n  return String(a).concat(String(b));\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        read_at(&typed_ast, last_span(source, "a === b").with_len(1)),
        Some(Type::Union(vec![Type::String, Type::BooleanLiteral(false)]))
    );
    // A type the walk marked incomplete, handed back as the read's own:
    // the pin reads the `x` of `x!` as a `string`, though the loop's
    // second turn holds `5`; the finished analysis reads both.
    let source = "function f(c: boolean): string {\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    acc = acc.concat(String(x!), \",\");\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        read_at(&typed_ast, last_span(source, "x!)").with_len(1)),
        Some(Type::Union(vec![Type::Number, Type::String]))
    );
    // A read after the loops: the pin reads `x` as a `string`, though the
    // innermost loop assigned it `y`, a number; the finished analysis
    // reads both.
    let source = "function f(): string {\n  let x: string | number | null = \"a\";\n  let y: string | number | null = 2;\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    let k1 = 0;\n    while (k1 < 2) {\n      k1 = k1 + 1;\n      let k2 = 0;\n      while (k2 < 3) {\n        k2 = k2 + 1;\n        x = y;\n      }\n    }\n    if (typeof x === \"string\") {\n      i = i + 0;\n    }\n  }\n  return String(x);\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        read_at(&typed_ast, last_span(source, "x);").with_len(1)),
        Some(Type::Union(vec![Type::Number, Type::String]))
    );
}

#[test]
fn an_operator_and_its_operands_have_the_types_of_one_check() {
    // The pin checks the right operand of a condition's `&&` a second time
    // (`checkTestingKnownTruthyType`), and where its flow walk gave the
    // first check an unfinished loop's silent `never` for `x`, typing `!x`
    // `never`, the second types `!x` otherwise: the `&&` was typed with the
    // first, and so is its operand in the tree (D-230). In `submilli` mode
    // both checks read the finished analysis's `never` (the test rules out
    // both values of `x`, O-130, PRF-026), and agree: `!x` is a `boolean`,
    // and the `&&` of a left operand that may be falsy has both operands'
    // types (row `and-falsy-operand`).
    let source = "function f(x: \"a\" | \"b\", u: unknown): string {\n  let acc = \"\";\n  if (x !== \"a\" && x !== \"b\") {\n    let p: boolean | string = true;\n    let i = 0;\n    while (i < 1) {\n      i = i + 1;\n      if (typeof u === \"number\") {\n        acc = acc.concat(\"n\");\n      }\n      p = \"\";\n      acc = acc.concat(String(p && !x ? u : \"s\"), \",\");\n    }\n  }\n  return acc.concat(\"R\");\n}\n";
    let typed_ast = lowered(source);
    let (and, rhs) = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::Binary {
            op: BinOp::And,
            rhs,
            ..
        } if expr.span == last_span(source, "p && !x") => Some((expr, rhs)),
        _ => None,
    });
    assert_eq!(
        and.ty,
        Type::Union(vec![Type::StringLiteral(String::new()), Type::Boolean])
    );
    assert_eq!(typed_ast.try_expr(rhs).unwrap().ty, Type::Boolean);
}

#[test]
fn the_flow_walks_reading_of_an_assignments_right_side_replaces_no_record() {
    // What the pin checks again after a statement's check changes no
    // record of the tree (D-230). The flow walk reads an assignment's right side again
    // (`getTypeOfExpression`), here while the second loop's analysis is
    // unfinished: `x` is `1` and `!x` is `false` to that reading, and
    // `0 | 1` and `boolean` to the statement's own check, whose records
    // the tree has. (With the reading's records the `&&` was lowered as
    // `!x` alone.)
    let source = "function f(p: \"a\" | \"b\", q: boolean): string {\n  let x: 0 | 1 = 1;\n  let k = 0;\n  while (k < 3) {\n    k = k + 1;\n    if (q) {\n      break;\n    }\n  }\n  let j = 0;\n  while (j < 2) {\n    j = j + 1;\n    x = !x && p !== \"b\" ? 1 : 0;\n  }\n  return String(x);\n}\n";
    let typed_ast = lowered(source);
    let lhs = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::Binary {
            op: BinOp::And,
            lhs,
            ..
        } => Some(lhs),
        _ => None,
    });
    assert_eq!(typed_ast.try_expr(lhs).unwrap().ty, Type::Boolean);
    assert!(narrowed_types(&typed_ast, "x").is_empty());
}

#[test]
fn the_contextual_type_read_from_a_left_operand_replaces_no_record() {
    // The right operand of `||` reads its contextual type from the left
    // one (`getContextualTypeForBinaryOperand`), after the `||` was typed
    // from the left operand's first check: the `||` is of the type of that
    // check in the tree too. The pin's first check gave the unfinished
    // silent `never` of the loop, and the tree's `||` was of `never`; in
    // `submilli` mode every check reads the finished analysis's `number`
    // (the `5` a later turn assigns, O-130, PRF-026), and they agree.
    let source = "function id<T>(v: T): T {\n  return v;\n}\nfunction f(c: boolean): string {\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof x === \"number\") {\n      const v = x! || id(7);\n      acc = acc.concat(String(v));\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n";
    let typed_ast = lowered(source);
    let or = only(&typed_ast, |expr| {
        matches!(expr.kind, TypedExprKind::Binary { op: BinOp::Or, .. }).then_some(expr)
    });
    assert_eq!(or.ty, Type::Number);
    let asserted = only(&typed_ast, |expr| {
        matches!(expr.kind, TypedExprKind::NonNullAssert { .. }).then_some(expr)
    });
    assert_eq!(asserted.ty, Type::Number);
}

#[test]
fn the_second_check_of_a_returned_conditionals_branches_replaces_no_record() {
    // Each branch of a returned conditional is checked again
    // (`checkReturnExpression`): the conditional was typed from the first
    // check of `x!`, and so is `x!` in the tree. The pin's first check read
    // the unfinished silent `never`, and the conditional was a `"z"`; in
    // `submilli` mode both checks read the finished analysis's `number`
    // (the `5` a later turn assigns, O-130, PRF-026), and agree.
    let source = "function f(c: boolean): number | string {\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof x === \"number\") {\n      return c ? x! : \"z\";\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n";
    let typed_ast = lowered(source);
    let (conditional, then_) = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::Ternary { then_, .. } => Some((expr, then_)),
        _ => None,
    });
    let number_or_z = Type::Union(vec![Type::Number, Type::StringLiteral("z".to_string())]);
    assert_eq!(conditional.ty, number_or_z);
    assert_eq!(typed_ast.try_expr(then_).unwrap().ty, Type::Number);
    // The other branch.
    let source = source.replace("c ? x! : \"z\"", "c ? \"z\" : x!");
    let typed_ast = lowered(&source);
    let (conditional, else_) = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::Ternary { else_, .. } => Some((expr, else_)),
        _ => None,
    });
    assert_eq!(conditional.ty, number_or_z);
    assert_eq!(typed_ast.try_expr(else_).unwrap().ty, Type::Number);
    // A question inside a question: the branch holds an `||` whose right
    // operand reads its contextual type, and the `&&` after it is still
    // of the statement's check, a `number` alone (`number`, not the pin's
    // `0`, row `and-falsy-operand`).
    let source = source.replace("c ? \"z\" : x!", "c ? ((s || id(7)) && x!) : \"z\"");
    let source = format!(
        "function id<T>(v: T): T {{\n  return v;\n}}\n{}",
        source.replace(
            "let acc = \"\";",
            "let acc = \"\";\n  let s: string | number = 0;"
        )
    );
    let typed_ast = lowered(&source);
    let and = only(&typed_ast, |expr| {
        matches!(expr.kind, TypedExprKind::Binary { op: BinOp::And, .. }).then_some(expr)
    });
    assert_eq!(and.ty, Type::Number);
}

#[test]
fn the_flow_walks_check_of_a_calls_callee_replaces_no_record() {
    // A call that is a condition is asked for its effects by the flow walk
    // of a later read of its receiver (`getEffectsSignature`), which checks
    // the callee again. To the pin's statement check, which typed the call,
    // the receiver is of the unfinished silent `never`, and a member of a
    // value of `never` is none: the lowering refused it (STC0025), and with
    // the walk's records the receiver was a `string` under a call of
    // `never`, a tree of two checks. In `submilli` mode both checks read
    // the finished analysis's `string` (the `"ab"` a later turn assigns,
    // O-130, PRF-026), and agree: the program lowers, with and without the
    // later read.
    let frame = |branch: &str| {
        format!(
            "function f(c: boolean): string {{\n  let x: string | number | null = 5;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"number\") {{\n      acc = acc.concat(\"n\");\n    }}\n    if (typeof x === \"string\") {{\n      if (x!.trim()) {{\n        {branch}\n      }}\n    }}\n    if (c) {{\n      x = \"ab\";\n    }}\n  }}\n  return acc;\n}}\n"
        )
    };
    lowered(&frame("acc = acc.concat(\"t\");"));
    lowered(&frame("acc = acc.concat(String(x));"));
    // The copy into a `const` that the pin's refusal named as its repair
    // is read as a `string` too.
    lowered(
        &frame("acc = acc.concat(\"t\");")
            .replace("if (x!.trim()) {", "const y = x;\n      if (y.trim()) {"),
    );
    // A read of a member lowers too.
    let read = frame("acc = acc.concat(\"t\");").replace("x!.trim()", "x!.length");
    lowered(&read);
    // A call of a variable no value reaches, which the test before the
    // loop rules out (`fn` is always truthy): the pin reads it as the
    // silent `never` and reports nothing only because the loop lies
    // between the test and the call, and the lowering refused the call
    // (STC0025, "a call of a value of type `never`"). The finished
    // analysis reads the `never` too, and the call of it is TS2349, as
    // TypeScript reports it without the loop (O-130, D-234).
    let source = "function f(fn: () => number, x: string | number | null): string {\n  let acc = \"\";\n  if (fn) {\n    acc = acc.concat(String(fn()), \",\");\n    return acc;\n  }\n  let i = 0;\n  while (i < 3 && typeof x === \"string\") {\n    i = i + 1;\n  }\n  acc = acc.concat(String(fn()), \",\");\n  return acc;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, "This expression is not callable.");
    assert_eq!(
        diagnostics[0].help,
        ["Type 'never' has no call signatures."]
    );
    assert_eq!(diagnostics[0].span, last_span(source, "fn()").with_len(2));
    // No copy made after the test that rules every value out is anything
    // but `never`: the repair is to remove the code that never runs.
    lowered(&source.replace(
        "  acc = acc.concat(String(fn()), \",\");\n  return acc;\n}\n",
        "  return acc;\n}\n",
    ));
    // What the lowering asks the checker after the check changes no
    // record: for a statement of the top level it looks up the symbol at
    // each name of the functions the statement runs, which checks a
    // property access's receiver again. The pin's call was the same
    // refusal, and not one of a receiver read as a `string`; in `submilli`
    // mode the call lowers, its receiver a `string` to every check.
    let source = format!(
        "{}const out = f(true).concat(\"|\", f(false));\n",
        frame("acc = acc.concat(\"t\");").replace("x!.trim()", "x!.startsWith(\"a\")")
    );
    lowered(&source);
}

/// The types of the `||` nodes and the `x!` nodes of the tree of `source`.
fn or_and_non_null(source: &str) -> Vec<(&'static str, Type)> {
    let typed_ast = lowered(source);
    expressions(&typed_ast)
        .iter()
        .filter_map(|expr| match expr.kind {
            TypedExprKind::Binary { op: BinOp::Or, .. } => Some(("||", expr.ty.clone())),
            TypedExprKind::NonNullAssert { .. } => Some(("x!", expr.ty.clone())),
            _ => None,
        })
        .collect()
}

const ID: &str = "function id<T>(v: T): T {\n  return v;\n}\n";

#[test]
fn a_check_first_reached_by_a_question_is_its_statements_own() {
    // The pin checks the initializer of a declaration with no type, and
    // the expression of a `return`, once, and keeps the type: wherever
    // that check is first reached it is the statement's own, and no
    // question inside it or after it replaces its records. The pin types
    // `x! || id(7)` as `never` here, from a left operand of the unfinished
    // silent `never`, where the question the right operand asks of the
    // left one reads it otherwise. In `submilli` mode every check reads the
    // finished analysis's `number` (the `5` a later turn assigns, O-130,
    // PRF-026), and they agree.
    let one = [("x!", Type::Number), ("||", Type::Number)];
    // First reached by a caller's check, which infers the return type of
    // a function declared after it and walks its flow.
    let h = "function h(c: boolean) {\n  let x: string | number | null = \"a\";\n  let w: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof x === \"number\") {\n      const v = x! || id(7);\n      w = v;\n      return acc.concat(String(w));\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n";
    let main = "function main(): string {\n  return h(true).concat(\"|\", h(false));\n}\n";
    assert_eq!(or_and_non_null(&format!("{ID}{h}{main}")), one);
    assert_eq!(or_and_non_null(&format!("{ID}{main}{h}")), one);
    // First reached by a flow walk through the loop's back edge: `t` is
    // read at the top of the loop, and `t = v` asks for `v`'s type before
    // the declaration of `v` is checked.
    let source = format!(
        "{ID}function f(c: boolean): string {{\n  let x: string | number | null = \"a\";\n  let t: number | string = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof t === \"string\") {{\n      acc = acc.concat(\"T\");\n    }}\n    if (typeof x === \"string\") {{\n      acc = acc.concat(\"s\");\n    }}\n    if (typeof x === \"number\") {{\n      const v = x! || id(7);\n      t = v;\n      acc = acc.concat(String(v));\n    }}\n    if (c) {{\n      x = 5;\n    }}\n  }}\n  return acc;\n}}\n"
    );
    assert_eq!(or_and_non_null(&source), one);
    // The expression of a `return`, in a function with no return type
    // that its caller's flow walk infers.
    let source = format!(
        "{ID}function main(): string {{\n  let t: number | string = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {{\n    i = i + 1;\n    if (typeof t === \"string\") {{\n      acc = acc.concat(\"T\");\n    }}\n    t = h(i === 1);\n    acc = acc.concat(String(t), \"|\");\n  }}\n  return acc;\n}}\nfunction h(c: boolean) {{\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"string\") {{\n      acc = acc.concat(\"s\");\n    }}\n    if (typeof x === \"number\") {{\n      return x! || id(7);\n    }}\n    if (c) {{\n      x = 5;\n    }}\n  }}\n  return acc;\n}}\n"
    );
    assert_eq!(or_and_non_null(&source), one);
    // First reached by the always-truthy test of `if (trim)`, which looks
    // at the uses of `trim` in the body and so at `v.trim()`. (Here the
    // finished analysis reads the `" ab "` a later turn assigns, a
    // `string`.)
    let source = format!(
        "{ID}function f(c: boolean, trim: () => number): string {{\n  let x: string | number | null = 5;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"number\") {{\n      acc = acc.concat(\"n\");\n    }}\n    if (typeof x === \"string\") {{\n      if (trim) {{\n        const v = (x! || id(\"q\")) === \"z\" ? \"a\" : \"b\";\n        acc = acc.concat(v.trim(), String(trim()));\n      }}\n    }}\n    if (c) {{\n      x = \" ab \";\n    }}\n  }}\n  return acc;\n}}\n"
    );
    assert_eq!(
        or_and_non_null(&source),
        [("x!", Type::String), ("||", Type::String)]
    );
    // A later question: the flow walk of a read after the declaration
    // asks the call in the returned conditional for its effects and
    // checks its callee again. In the pin the receiver stays the unfinished
    // silent `never` the kept check read, and a member of it is none: the
    // lowering refused it (STC0025), and declared before its caller the
    // function is checked from another state of the pin's flow analysis,
    // which reads a `string` there (row `loop-incomplete-narrowing`). In
    // `submilli` mode every check, in either order, reads the finished
    // analysis's `string` (the `"ab"` a later turn assigns, O-130,
    // PRF-026), and the program lowers.
    let f = "function f(c: boolean) {\n  let x: string | number | null = 5;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"number\") {\n      acc = acc.concat(\"n\");\n    }\n    if (typeof x === \"string\") {\n      return x.trim() ? acc.concat(String(x)) : \"e\";\n    }\n    if (c) {\n      x = \"ab\";\n    }\n  }\n  return acc;\n}\n";
    let main = "function main(): string {\n  let r: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {\n    i = i + 1;\n    if (typeof r === \"string\") {\n      acc = acc.concat(r);\n    }\n    r = f(i > 1);\n  }\n  return acc;\n}\n";
    lowered(&format!("{main}{f}"));
    lowered(&format!("{f}{main}"));
}

#[test]
fn a_returned_expression_is_of_the_check_its_functions_type_came_from() {
    // A function with no return type, inferred by its caller: inference
    // keeps the check of the returned expression inside its parentheses,
    // and the function's type is that check's. The `return` then checks
    // the parenthesized expression again, whole: the expression in the
    // tree stays the one the function's type came from, as it is with no
    // parentheses. In the pin inference's check read the unfinished
    // silent `never` and the `return`'s the loop's finished types, and the
    // tree was of `never`; in `submilli` mode both read the finished
    // analysis's `number` (the `5` a later turn assigns, O-130, PRF-026),
    // and agree.
    let program = |returned: &str| {
        format!(
            "{ID}function main(): string {{\n  let t: number | string = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {{\n    i = i + 1;\n    if (typeof t === \"string\") {{\n      acc = acc.concat(\"T\");\n    }}\n    t = h(i === 1);\n    acc = acc.concat(String(t), \"|\");\n  }}\n  return acc;\n}}\nfunction h(c: boolean) {{\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"string\") {{\n      acc = acc.concat(\"s\");\n    }}\n    if (typeof x === \"number\") {{\n      return {returned};\n    }}\n    if (c) {{\n      x = 5;\n    }}\n  }}\n  return acc;\n}}\n"
        )
    };
    let one = [("x!", Type::Number), ("||", Type::Number)];
    assert_eq!(or_and_non_null(&program("x! || id(7)")), one);
    assert_eq!(or_and_non_null(&program("(x! || id(7))")), one);
    assert_eq!(or_and_non_null(&program("((x! || id(7)))")), one);
    // With the function declared before its caller the `return` is
    // checked first, and inference checks the expression inside the
    // parentheses afterwards: the function's type (`number | string`) is
    // of that later check, and so is the expression in the tree. (In the
    // pin both checks read the loop's finished types in this order, and
    // the tree is the one of the other order in `submilli` mode.)
    let source = program("(x! || id(7))");
    let (main, h) = source
        .split_once("function h(")
        .map(|(before, h)| (before.trim_start_matches(ID), format!("function h({h}")))
        .unwrap();
    assert_eq!(or_and_non_null(&format!("{ID}{h}{main}")), one);
}

/// The tree of each of `functions` when they are declared in `order`:
/// the function's signature, then each of its expressions with its kind,
/// its type and its place in the function, and each of its statements,
/// in the tree's order. Nothing in it tells where the function is
/// declared.
fn trees_in_order(functions: &[&str], order: &[usize]) -> Vec<Vec<String>> {
    let mut source = String::new();
    let mut starts = vec![0; functions.len()];
    for &index in order {
        starts[index] = u32::try_from(source.len()).unwrap();
        source.push_str(functions[index]);
    }
    let typed_ast = lowered(&source);
    let owner = |span: Span| {
        (0..functions.len())
            .find(|&index| {
                let end = starts[index] + u32::try_from(functions[index].len()).unwrap();
                (starts[index]..end).contains(&span.start)
            })
            .expect("a node of one of the functions")
    };
    let kind = |debug: String| {
        debug
            .split(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap()
            .to_string()
    };
    let mut trees = vec![Vec::new(); functions.len()];
    for function in &typed_ast.functions {
        let parameters: Vec<&Type> = function.params.iter().map(|param| &param.ty).collect();
        trees[owner(function.name.span)]
            .push(format!("{parameters:?} -> {:?}", function.return_type));
    }
    for expr in expressions(&typed_ast) {
        let index = owner(expr.span);
        trees[index].push(format!(
            "{} {:?} {}..{}",
            kind(format!("{:?}", expr.kind)),
            expr.ty,
            expr.span.start - starts[index],
            expr.span.end - starts[index]
        ));
    }
    for id in typed_ast.stmt_ids().unwrap() {
        let stmt = typed_ast.try_stmt(id).unwrap();
        let index = owner(stmt.span);
        trees[index].push(format!(
            "{} {}..{}",
            kind(format!("{:?}", stmt.kind)),
            stmt.span.start - starts[index],
            stmt.span.end - starts[index]
        ));
    }
    trees
}

/// Every order of `count` things.
fn orders(count: usize) -> Vec<Vec<usize>> {
    let mut orders = vec![Vec::new()];
    for _ in 0..count {
        orders = orders
            .into_iter()
            .flat_map(|order| {
                (0..count)
                    .filter(|index| !order.contains(index))
                    .map(|index| {
                        let mut longer = order.clone();
                        longer.push(index);
                        longer
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    orders
}

#[test]
fn a_functions_tree_is_the_same_wherever_the_functions_are_declared() {
    // The pin checks a function when it comes to its declaration, and
    // earlier where a caller declared before it needs its type: with no
    // return type, its returned expressions are then checked for the
    // caller, and by their `return`s afterwards. The tree of each
    // function is one, in every order of the declarations: a record that
    // depended on which check came first would show as another type at a
    // node (D-230). (Where the pin's own types depend on the order, a
    // function inferred while a loop of its caller is analysed, row
    // `loop-incomplete-narrowing`, its trees differ as the types do; in
    // `submilli` mode such a read has the finished analysis's type in
    // every order (O-130, PRF-026):
    // `a_returned_expression_is_of_the_check_its_functions_type_came_from`.
    // None of these programs is one, though the last two have such
    // loops.) What this test holds is the order of declarations, not the
    // table's rule: where two checks of a node gave two types in the pin,
    // an unfinished loop analysis was the cause, and no program is known
    // whose types TypeScript then keeps the same in every order. The
    // audit of the typed facts and the tests of one order hold the rule.
    let programs: [&[&str]; 15] = [
        // Callers before and after their callees; narrowed reads and
        // conditions.
        &[
            "function main(): string {\n  let acc = \"\";\n  acc = acc.concat(pick(null, \"d\"), \"|\", label(3), \"|\", String(size(\"ab\")));\n  return acc;\n}\n",
            "function pick(x: string | null, d: string): string {\n  if (x === null) {\n    return d;\n  }\n  return x;\n}\n",
            "function label(n: number | string): string {\n  return typeof n === \"string\" ? n : String(n);\n}\n",
            "function size(s: string | undefined): number {\n  return s ? 1 : 0;\n}\n",
        ],
        // Return types inferred from returned expressions, in
        // parentheses and not.
        &[
            ID,
            "function first(x: string | null) {\n  return (x ?? \"d\");\n}\n",
            "function second(x: number | null, c: boolean) {\n  if (c) {\n    return x!;\n  }\n  return (x || id(7));\n}\n",
            "function main(): string {\n  let acc = \"\";\n  acc = acc.concat(first(null), \"|\", String(second(null, false)));\n  return acc;\n}\n",
        ],
        // A return type inferred from an expression a loop narrows.
        &[
            ID,
            "function scan(c: boolean) {\n  let x: string | number | null = \"a\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"number\") {\n      return (x || id(7));\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return \"none\";\n}\n",
            "function show(r: string | number): string {\n  return typeof r === \"string\" ? r : String(r);\n}\n",
            "function main(): string {\n  return show(scan(true));\n}\n",
        ],
        // A call inside an argument of a generic call, whose signature
        // the pin keeps, and a read narrowed by an equality with it.
        &[
            ID,
            "function wrap(s: string, x: string | null) {\n  if (x !== null && s === id(x.concat(\"a\"))) {\n    return s;\n  }\n  return id(s.concat(\"b\"));\n}\n",
            "function twice(s: string) {\n  return wrap(wrap(s, null), s);\n}\n",
            "function main(): string {\n  return twice(\"a\");\n}\n",
        ],
        // An inferred function called in a loop of its caller.
        &[
            "function step(n: number, s: string | null) {\n  return s === null ? n + 1 : n;\n}\n",
            "function next(n: number) {\n  return step(n, null);\n}\n",
            "function main(): string {\n  let r: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {\n    i = i + 1;\n    if (typeof r === \"number\") {\n      r = next(r);\n    }\n    acc = acc.concat(String(r), \"|\");\n  }\n  return acc;\n}\n",
        ],
        // The two programs whose trees the review found to depend on the
        // order, under rules of the table that D-230 replaced (rounds 6
        // and 7). An initializer that the pin checks once and keeps, in a
        // function whose return type its caller infers when the caller is
        // declared first: the right operand of `||` asks the left one
        // again (`a_check_first_reached_by_a_question_is_its_statements_own`).
        &[
            ID,
            "function h(c: boolean) {\n  let x: string | number | null = \"a\";\n  let w: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof x === \"number\") {\n      const v = x! || id(7);\n      w = v;\n      return acc.concat(String(w));\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n",
            "function main(): string {\n  return h(true).concat(\"|\", h(false));\n}\n",
        ],
        // And the callee of a returned call, which inference checks alone
        // before the call is checked
        // (`an_operand_has_the_record_its_parents_check_made`).
        &[
            "function h(c: boolean, p: () => number) {\n  let g: (() => number) | string | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof g === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof g === \"function\") {\n      return g();\n    }\n    if (c) {\n      g = p;\n    }\n  }\n  return acc;\n}\n",
            "function seven(): number {\n  return 7;\n}\n",
            "function main(): string {\n  let r: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {\n    i = i + 1;\n    if (typeof r === \"string\") {\n      acc = acc.concat(r);\n    }\n    r = h(i > 1, seven);\n    acc = acc.concat(String(r), \";\");\n  }\n  return acc;\n}\n",
        ],
        // Structural values (INT-019): a return type inferred from an
        // object literal with an array and a spread, read by its callers'
        // fields and elements, and a record written and read.
        &[
            "function make(n: number | null) {\n  return { n: n ?? 0, list: [1, n ?? 2], ...{ tag: \"t\" } };\n}\n",
            "function total(n: number) {\n  const o = make(n);\n  return o.n + o.list[1] + o.tag.length;\n}\n",
            "function main(): number {\n  const r: Record<string, number> = { a: total(1) };\n  r[\"b\"] = total(2);\n  return r[\"a\"] + r.b + make(null).list[0];\n}\n",
        ],
        // Members and paths (INT-030): a return type inferred from a read
        // decided by the value, a narrowed path and an `in`, read by
        // callers before and after.
        &[
            "function size(x: string | string[]) {\n  return x.length;\n}\n",
            "function first(h: { v: number | null }) {\n  if (h.v !== null && \"v\" in h) {\n    return h.v + size(\"ab\");\n  }\n  return size([\"a\"]);\n}\n",
            "function main(): number {\n  return first({ v: 1 }) + size(\"abc\");\n}\n",
        ],
        // Run-time keys (INT-031): return types inferred from an element of
        // a union, a key held by its name and a type parameter's element,
        // read by callers before and after.
        &[
            "function at(x: string | (string | null)[], k: `${number}`) {\n  const v = x[k];\n  if (v !== null) {\n    return v.length;\n  }\n  return 0;\n}\n",
            "function get<O, K extends keyof O>(o: O, k: K) {\n  return o[k];\n}\n",
            "function main(): number {\n  return at([\"ab\"], \"0\") + get({ a: 1 }, \"a\") + at(\"abc\", \"1\");\n}\n",
        ],
        // Spreads (INT-032): return types inferred from a literal of a
        // union type, an interface's spread and a type parameter's, read
        // by callers before and after.
        &[
            "function copy(v: { a: number } | { b: string }) {\n  return { ...v, w: 1 };\n}\n",
            "interface P {\n  p: number;\n}\nfunction lift<T extends object>(t: T, q: P) {\n  return { ...t, ...q, z: copy({ a: 1 }).w };\n}\n",
            "function main(): number {\n  return copy({ b: \"s\" }).w + lift({ y: 2 }, { p: 3 }).p;\n}\n",
        ],
        // Keys and elements (INT-033): return types inferred from a key
        // that may name a member, a union's intersection member and a
        // generic intersection's field, read by callers before and after.
        &[
            "function pick(x: number[] | string, k: \"length\" | 0) {\n  return x[k];\n}\n",
            "function part<T extends { a: number }>(x: T & { e?: number }, y: (number[] & { e?: number }) | string) {\n  return x.a + String(y[0]).length + String(pick(\"ab\", \"length\")).length;\n}\n",
            "function main(): number {\n  return String(pick([1], 0)).length + part({ a: 1 }, [2]);\n}\n",
        ],
        // Operators and literal forms (INT-020): return types inferred
        // from a template, `+` with a string, an assignment used as a
        // value, updates, `typeof` as a value and the comma, read by
        // callers before and after.
        &[
            "function tag(x: number | string | null) {\n  let n = 0;\n  n += 2;\n  const t = typeof x;\n  return `${t}:${n++}:${x ?? \"z\"}` + 1n;\n}\n",
            "function count(s: string) {\n  let k: number | null = null;\n  let i = 0;\n  while ((k = s.length) > i) {\n    ++i;\n  }\n  return (tag(k), i);\n}\n",
            "function main(): number {\n  return tag(1).length + count(tag(null)) + count(\"ab\");\n}\n",
        ],
        // Writes of members and elements (INT-034): return types inferred
        // from a member's compound assignment, updates, a logical
        // assignment, an assignment used as a value, a narrowed target and
        // a write by a key's name, read by callers before and after.
        &[
            "function bump(o: { n: number; m?: number }, xs: number[], i: number) {\n  o.n += 2;\n  o.m ??= xs[i]++;\n  return (xs[i] = o.n++) + --xs[0];\n}\n",
            "function grow(o: { v?: number }, xs: number[], k: \"length\" | 0) {\n  if (o.v !== undefined) {\n    o.v *= 2;\n  }\n  xs[k] = 1;\n  return o.v ?? bump({ n: 1 }, [1], 0);\n}\n",
            "function main(): number {\n  return bump({ n: 0 }, [3, 4], 1) + grow({ v: 2 }, [5], 0);\n}\n",
        ],
        // Closures (INT-021): return types inferred from a closure's
        // call, a nested function, a closure given to a generic function
        // (typed by the call's inference) and one called where it is
        // written, read by callers before and after.
        &[
            "function apply<T>(v: T, f: (x: T) => T) {\n  return f(v);\n}\n",
            "function twice(n: number | null) {\n  const add = (x: number) => x + (n ?? 1);\n  function go(k: number) {\n    return k > 0 ? add(k) : 0;\n  }\n  return apply(go(2), (x) => add(x)) + (() => n ?? 0)();\n}\n",
            "function main(): number {\n  const pick = (s: string | number) => (typeof s === \"string\" ? s.length : twice(s));\n  return twice(null) + pick(\"ab\") + pick(3);\n}\n",
        ],
    ];
    for functions in programs {
        let declared: Vec<usize> = (0..functions.len()).collect();
        let expected = trees_in_order(functions, &declared);
        assert!(expected.iter().all(|tree| tree.len() > 3), "{expected:#?}");
        for order in orders(functions.len()) {
            assert_eq!(
                trees_in_order(functions, &order),
                expected,
                "{functions:?} in the order {order:?}"
            );
        }
    }
}

#[test]
fn an_operand_has_the_record_its_parents_check_made() {
    // The callee of a returned call is checked alone, for return-type
    // inference, before the call is: the call is typed from its own
    // check of the callee, and the tree has that one, wherever the
    // functions are declared.
    let h = "function h(c: boolean, p: () => number) {\n  let g: (() => number) | string | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof g === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    if (typeof g === \"function\") {\n      return g();\n    }\n    if (c) {\n      g = p;\n    }\n  }\n  return acc;\n}\n";
    let seven = "function seven(): number {\n  return 7;\n}\n";
    let main = "function main(): string {\n  let r: string | number = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {\n    i = i + 1;\n    if (typeof r === \"string\") {\n      acc = acc.concat(r);\n    }\n    r = h(i > 1, seven);\n    acc = acc.concat(String(r), \";\");\n  }\n  return acc;\n}\n";
    for source in [format!("{main}{seven}{h}"), format!("{seven}{h}{main}")] {
        let typed_ast = lowered(&source);
        let (call, callee) = only(&typed_ast, |expr| match expr.kind {
            TypedExprKind::CallClosure { callee, .. } => Some((expr, callee)),
            _ => None,
        });
        assert_eq!(call.ty, Type::Number);
        assert!(matches!(
            typed_ast.try_expr(callee).unwrap().ty,
            Type::Function { .. }
        ));
    }
}

#[test]
fn a_call_typed_from_a_kept_signature_has_the_callee_that_signature_was_resolved_with() {
    // A call inside an argument of a generic call is resolved in the
    // inferring pass of that call, and the pin keeps its signature: the
    // settling pass types the call from it and checks the callee no
    // more. The read of `s` in the branch narrows by `s === x.…()`, which
    // checks the callee alone again. The callee in the tree is the one the
    // kept signature was resolved with. The function has no return type
    // and is declared after its caller, whose check infers it: in the pin
    // the kept signature's receiver is the unfinished silent `never`, as
    // the call's type is, and a member of it is none, so the lowering
    // refused it (STC0025; with the later record, of the loop's finished
    // types, the receiver was a `string` under a call of `never`). In
    // `submilli` mode every check reads the finished analysis's `string`
    // (the `" q "` a later turn assigns, O-130, PRF-026), and the program
    // lowers.
    let f = |returned: &str, result: &str| {
        format!(
            "function f(c: boolean){result} {{\n  let x: string | number | null = 5;\n  let s: string | number = \"t\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof x === \"number\") {{\n      acc = acc.concat(\"o\");\n    }}\n    if (typeof x === \"string\") {{\n      return {returned};\n    }}\n    if (c) {{\n      x = \" q \";\n    }}\n  }}\n  return acc;\n}}\n"
        )
    };
    let main =
        "function main(): string {\n  return String(f(true)).concat(\"|\", String(f(false)));\n}\n";
    for returned in [
        "id(s === x.toUpperCase() ? s : \"\")",
        "id(s === x.concat(\"k\") ? s : \"\")",
        "s === x.toUpperCase() ? s : \"\"",
    ] {
        lowered(&format!("{ID}{main}{}", f(returned, "")));
    }
    // With a return type (the second repair the pin's refusal named) the
    // function is checked on its own, and the receiver is a `string` in
    // either mode.
    lowered(&format!(
        "{ID}{main}{}",
        f("id(s === x.toUpperCase() ? s : \"\")", ": string | number")
    ));
    // A function variable in the callee's place: in the pin a call of a
    // value of `never`, refused; in `submilli` mode a call of the
    // `() => number` a later turn assigns, which lowers.
    let source = format!(
        "{ID}function seven(): number {{\n  return 7;\n}}\nfunction main(): string {{\n  return String(f(true, seven)).concat(\"|\", String(f(false, seven)));\n}}\nfunction f(c: boolean, p: () => number) {{\n  let g: (() => number) | string | null = \"a\";\n  let n: number | string = 0;\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (typeof g === \"string\") {{\n      acc = acc.concat(\"o\");\n    }}\n    if (typeof g === \"function\") {{\n      return id(n === g() ? n : 0);\n    }}\n    if (c) {{\n      g = p;\n    }}\n  }}\n  return acc;\n}}\n"
    );
    lowered(&source);
}

#[test]
fn an_argument_and_its_operands_are_of_one_pass_of_their_call() {
    // An initializer the pin checks once and keeps, first reached by a
    // question, holds a generic call, which checks its argument once to
    // infer and once to see that it applies: `x!` and the `x` under it
    // are of one pass, the one the call was typed with.
    let source = format!(
        "{ID}function main(): string {{\n  return h(true).concat(\"|\", h(false));\n}}\nfunction h(c: boolean) {{\n  let x: string | number | null = null;\n  let b: boolean | string = \"q\";\n  let w: string | number = 1;\n  let acc = \"\";\n  let i = 0;\n  while (i < 2) {{\n    i = i + 1;\n    if (typeof x === \"string\") {{\n      acc = acc.concat(\"s\");\n    }}\n    const v1 = id(id(b && x! ? 1 : \"s\"));\n    w = v1;\n    if (i === 1) {{\n      x = i;\n    }}\n  }}\n  return acc.concat(String(w));\n}}\n"
    );
    let typed_ast = lowered(&source);
    let (asserted, value) = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::NonNullAssert { value } => Some((expr, value)),
        _ => None,
    });
    assert_eq!(asserted.ty, Type::Number);
    assert_eq!(
        typed_ast.try_expr(value).unwrap().ty,
        nullable(Type::Number)
    );
}

#[test]
fn a_node_that_only_questions_check_has_the_record_of_the_last() {
    // A function declared after its caller, with no return type: the
    // caller's check infers it, which walks the flow to an assignment of
    // a call, and the call is resolved under that question and its
    // signature kept. The statement's check never checks the arguments
    // again, so their records are the question's.
    lowered(
        "function pick<T>(a: T, b: T): T {\n  return a;\n}\nfunction main(): string {\n  return h(true);\n}\nfunction h(c: boolean) {\n  let w: string | number = 0;\n  w = pick(\"a\", \"b\");\n  return String(w);\n}\n",
    );
    // The call checks its arguments more than once, and the last check is
    // the one its signature was chosen with, under a question as outside
    // one: the tree is the same wherever `h` is declared.
    let h = "function h(c: boolean) {\n  let x: string | number | null = \"a\";\n  let w: string | number = 0;\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      w = 1;\n    }\n    if (typeof x === \"number\") {\n      w = pick(x!, 7);\n      return String(w);\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return \"end\";\n}\n";
    let pick = "function pick<T>(a: T | number, b: T): T {\n  return b;\n}\n";
    let main = "function main(): string {\n  return h(true).concat(\"|\", h(false));\n}\n";
    for source in [format!("{pick}{main}{h}"), format!("{pick}{h}{main}")] {
        let typed_ast = lowered(&source);
        let (asserted, value) = only(&typed_ast, |expr| match expr.kind {
            TypedExprKind::NonNullAssert { value } => Some((expr, value)),
            _ => None,
        });
        assert_eq!(asserted.ty, Type::Number);
        assert_eq!(typed_ast.try_expr(value).unwrap().ty, Type::Number);
    }
}

#[test]
fn an_operator_takes_a_read_narrowed_to_never() {
    // After every member of its type is ruled out, a read is of `never`,
    // and the pin types an operator on it as on its operands' primitive.
    for (params, checks, value, ty) in [
        ("x: 1 | 2", "x === 1 || x === 2", "x + 1", Type::Number),
        ("x: 3", "x === 3", "-x", Type::Number),
        ("x: 1 | 2", "x === 1 || x === 2", "x < 3", Type::Boolean),
    ] {
        let source = format!(
            "function f({params}): number {{\n  if ({checks}) {{\n    return 0;\n  }}\n  const v = {value};\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let operator = only(&typed_ast, |expr| {
            (expr.span == last_span(&source, value)).then_some(expr)
        });
        assert_eq!(operator.ty, ty, "{value}");
        assert_eq!(narrowed_types(&typed_ast, "x").last(), Some(&Type::Never));
    }
    // `%=` takes one too.
    let source = "function f(y: 1 | 2): number {\n  let n = 7;\n  if (y === 1 || y === 2) {\n    return 0;\n  }\n  n %= y;\n  return n;\n}\n";
    assert_eq!(
        narrowed_types(&lowered(source), "y").last(),
        Some(&Type::Never)
    );
    // And as its target, where the pin reads the target as its silent
    // `never` (in a loop; elsewhere TypeScript reports the assignment),
    // and the result is of `never` too. In `submilli` mode the target is
    // the finished analysis's `number` (the `5` a later turn assigns,
    // O-130, PRF-026), and so is the result.
    let source = "function f(c: boolean): number {\n  let x: number | string | null = \"a\";\n  let n = 0;\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x! === \"string\") {\n      n = n + 1;\n    }\n    if (typeof x! === \"number\") {\n      x %= 3;\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return n;\n}\n";
    let typed_ast = lowered(source);
    let remainder = only(&typed_ast, |expr| match expr.kind {
        TypedExprKind::Binary { op: BinOp::Rem, .. } => Some(expr),
        _ => None,
    });
    assert_eq!(remainder.ty, Type::Number);
    // `-` of a string is row `unary-numeric`'s error (PRF-003), its place
    // in the tree a placeholder (INT-026), with no error of the lowering's.
    let source = "function f(x: string): number {\n  return -x;\n}\n";
    assert_eq!(
        messages(source),
        ["Unary '-' takes a number or a bigint in this language profile, not 'string'."]
    );
}

#[test]
fn a_read_after_a_coalescing_condition_has_the_type_before_it() {
    // The pin reads `p` as `null` where `p ?? false` is false (its flow
    // walk takes `??` in a condition as `||` and narrows the left operand
    // by whether it is nullish), though JavaScript takes that branch for
    // `0` too. In `submilli` mode a `??` in a condition narrows nothing
    // (row `coalesce-condition-narrowing`, O-128, PRF-026): the read has
    // the type before the condition, `number | null`, which is no
    // narrowed read.
    let source = "function f(p: number | null): number {\n  if (p ?? false) {\n    return 1;\n  } else {\n    if (p) {\n      return 4;\n    }\n    return 2;\n  }\n}\n";
    assert!(narrowed_types(&lowered(source), "p").is_empty());
}

const KIT: &str = "@acme/state";

fn kit_name(name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol(KIT, name)
}

/// `@acme/state`: a `const` and a `let`, each a number or `null`.
fn state() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    let value = |name: &str, kind: ValueKind| {
        (
            name.to_string(),
            ValueSymbol {
                name: name.to_string(),
                mangled_name: kit_name(name),
                declaration_span: Span::at(FileId(0)),
                kind,
            },
        )
    };
    declaration.values.extend([
        value(
            "fixed",
            ValueKind::Const {
                ty: nullable(Type::Number),
                doc: None,
            },
        ),
        value(
            "level",
            ValueKind::Let {
                ty: nullable(Type::Number),
                doc: None,
            },
        ),
    ]);
    declaration
}

/// The typed AST and the diagnostics of `source` inferred with the
/// runtime's declarations and `@acme/state`.
fn with_state(source: &str) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([state()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap()
}

#[test]
fn a_value_of_a_package_is_narrowed_by_its_mangled_name() {
    // A `const` by a namespace's member and by a named import, and a
    // `let` by a namespace's member (a property path, row
    // `path-narrowing-across-calls`'s, PRF-025).
    for (import, read, value) in [
        (
            "import * as state from \"@acme/state\";\n",
            "state.fixed",
            "fixed",
        ),
        ("import { fixed } from \"@acme/state\";\n", "fixed", "fixed"),
        (
            "import * as state from \"@acme/state\";\n",
            "state.level",
            "level",
        ),
    ] {
        let source = format!(
            "{import}function f(): number {{\n  if ({read} !== null) {{\n    return {read};\n  }}\n  return 0;\n}}\n"
        );
        let (typed_ast, diagnostics) = with_state(&source);
        assert_eq!(diagnostics, [], "{read}");
        let reads = narrowed_reads(&typed_ast);
        let [narrowed] = reads.as_slice() else {
            panic!("{reads:#?}");
        };
        assert_eq!(
            *narrowed.path,
            ReferencePath::root(BindingId::Global(kit_name(value)))
        );
        assert!(matches!(
            &narrowed.source.kind,
            TypedExprKind::GlobalRef { mangled, .. } if *mangled == kit_name(value)
        ));
        assert_eq!(narrowed.source.ty, nullable(Type::Number));
        assert_eq!(narrowed.node.ty, Type::Number);
        assert_eq!(narrowed.node.span, last_span(&source, read));
    }
    // A package's `let` by a named import, too (row
    // `narrowing-across-calls`, D-1021).
    let source = "import { level } from \"@acme/state\";\nfunction f(): number {\n  if (level !== null) {\n    return level;\n  }\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = with_state(source);
    assert_eq!(diagnostics, []);
    let reads = narrowed_reads(&typed_ast);
    let [narrowed] = reads.as_slice() else {
        panic!("{reads:#?}");
    };
    assert_eq!(
        *narrowed.path,
        ReferencePath::root(BindingId::Global(kit_name("level")))
    );
    assert_eq!(narrowed.node.ty, Type::Number);
}

#[test]
fn a_narrowed_read_to_a_type_outside_the_subset_is_that_types_error() {
    let source = "function f(x: unknown): number {\n  if (typeof x === \"symbol\") {\n    const y = x;\n  }\n  return 0;\n}\n";
    assert_eq!(messages(source), [not_lowered_message("the type `symbol`")]);
    // TypeScript's `Function`, which `typeof x === \"function\"` narrows
    // an `unknown` to, is a type the lowering has not: row
    // `no-function-type`'s error (STC0072, PRF-017) at the read, which
    // covers the refusal.
    let source = "function f(x: unknown): number {\n  if (typeof x === \"function\") {\n    const g = x;\n  }\n  return 0;\n}\n";
    let found = messages(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("TypeScript narrows 'x' here to 'Function'"),
        "{found:?}"
    );
    // A read narrowed to `never` is one of no value.
    let source = "function f(x: string): number {\n  if (typeof x === \"string\") {\n    return 1;\n  }\n  const rest: never = x;\n  return rest;\n}\n";
    let typed_ast = lowered(source);
    let types: Vec<Type> = narrowed_reads(&typed_ast)
        .iter()
        .map(|read| read.node.ty.clone())
        .collect();
    assert_eq!(types, [Type::Never]);
}

/// The condition of the one `if` or `while` of `typed_ast`.
fn condition(typed_ast: &TypedAst) -> &TypedExpr {
    let mut conditions = Vec::new();
    for index in 0..typed_ast.stmts_len() {
        let id = submilli_front_end::StmtId(u32::try_from(index).unwrap());
        match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::If { condition, .. } | TypedStmtKind::While { condition, .. } => {
                conditions.push(typed_ast.try_expr(*condition).unwrap());
            }
            _ => {}
        }
    }
    assert_eq!(conditions.len(), 1);
    conditions.remove(0)
}

#[test]
fn a_condition_is_a_value_of_any_type() {
    let array = Type::Array(Box::new(Type::String));
    for (declared, ty) in [
        ("null", Type::Null),
        ("undefined", Type::Undefined),
        (
            "string | number | null",
            Type::union(vec![Type::String, Type::Number, Type::Null]),
        ),
        ("unknown", Type::Unknown),
        ("string[]", array.clone()),
        (
            "string[] | undefined",
            Type::union(vec![array, Type::Undefined]),
        ),
        ("bigint", Type::BigInt),
        (
            "0 | \"\"",
            Type::union(vec![
                Type::NumberLiteral(LiteralF64(0.0)),
                Type::StringLiteral(String::new()),
            ]),
        ),
    ] {
        for statement in ["if", "while"] {
            let source = format!(
                "function f(x: {declared}): number {{\n  {statement} (x) {{\n    return 1;\n  }}\n  return 0;\n}}\n"
            );
            let typed_ast = lowered(&source);
            let condition = condition(&typed_ast);
            assert!(
                matches!(condition.kind, TypedExprKind::LocalRef { .. }),
                "{declared}"
            );
            assert_eq!(condition.ty, ty, "{declared}");
        }
    }
    // A type parameter's value and an enum's.
    let typed_ast =
        lowered("function f<T>(x: T): number {\n  if (x) {\n    return 1;\n  }\n  return 0;\n}\n");
    assert_eq!(condition(&typed_ast).ty, Type::TypeVar("T".to_string()));
    lowered(
        "enum E {\n  A,\n  B,\n}\nfunction f(x: E): number {\n  while (x) {\n    return 1;\n  }\n  return 0;\n}\n",
    );
}

/// The value the one function of `typed_ast` returns.
fn returned(typed_ast: &TypedAst) -> &TypedExpr {
    let mut values = Vec::new();
    for index in 0..typed_ast.stmts_len() {
        let id = submilli_front_end::StmtId(u32::try_from(index).unwrap());
        if let TypedStmtKind::Return(Some(value)) = &typed_ast.try_stmt(id).unwrap().kind {
            values.push(typed_ast.try_expr(*value).unwrap());
        }
    }
    assert_eq!(values.len(), 1);
    values.remove(0)
}

#[test]
fn the_operators_of_truth_and_equality_take_values_of_any_type() {
    let operand = |typed_ast: &TypedAst, id: ExprId| typed_ast.try_expr(id).unwrap().ty.clone();
    // `!`: a boolean of a value of any type.
    for (declared, ty) in [
        ("string", Type::Boolean),
        ("number | null", Type::Boolean),
        ("unknown", Type::Boolean),
        // The checker knows an array's truth.
        ("string[]", Type::BooleanLiteral(false)),
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: {declared}): boolean {{\n  return !x;\n}}\n"
        ));
        let value = returned(&typed_ast);
        assert!(
            matches!(value.kind, TypedExprKind::Unary { op: UnOp::Not, .. }),
            "{declared}"
        );
        assert_eq!(value.ty, ty, "{declared}");
    }
    // `&&` and `||` give one of their operands: the type is the
    // checker's.
    let typed_ast =
        lowered("function f(a: string, b: number): string | number {\n  return a && b;\n}\n");
    let value = returned(&typed_ast);
    let TypedExprKind::Binary {
        op: BinOp::And,
        lhs,
        rhs,
    } = &value.kind
    else {
        panic!("{value:?}");
    };
    assert_eq!(operand(&typed_ast, *lhs), Type::String);
    assert_eq!(operand(&typed_ast, *rhs), Type::Number);
    assert_eq!(
        value.ty,
        Type::union(vec![Type::StringLiteral(String::new()), Type::Number])
    );
    let typed_ast =
        lowered("function f(a: string | null, b: string): string {\n  return a || b;\n}\n");
    let value = returned(&typed_ast);
    assert!(matches!(
        value.kind,
        TypedExprKind::Binary { op: BinOp::Or, .. }
    ));
    assert_eq!(value.ty, Type::String);
    // `===` and `!==` compare two values of any types the checker
    // compares.
    for (params, comparison, op) in [
        ("a: unknown, b: unknown", "a === b", BinOp::Eq),
        ("a: string | null, b: null", "a !== b", BinOp::NotEq),
        ("a: string[], b: string[]", "a === b", BinOp::Eq),
        (
            "a: string | number, b: number | boolean",
            "a === b",
            BinOp::Eq,
        ),
        ("a: () => number, b: () => number", "a !== b", BinOp::NotEq),
        ("a: number | undefined", "a === undefined", BinOp::Eq),
    ] {
        let typed_ast = lowered(&format!(
            "function f({params}): boolean {{\n  return {comparison};\n}}\n"
        ));
        let value = returned(&typed_ast);
        assert!(
            matches!(&value.kind, TypedExprKind::Binary { op: found, .. } if *found == op),
            "{comparison}"
        );
        assert_eq!(value.ty, Type::Boolean, "{comparison}");
    }
    // `==` and `!=` compare like `===` and `!==` (row `loose-eq-as-strict`,
    // PRF-003): the same operators; against a nullish value they are row
    // `eq-null`'s error (`tests/operator_rules.rs`), the tree still lowered
    // with it.
    for (params, comparison, op) in [
        ("a: number, b: number", "a == b", BinOp::Eq),
        ("a: string, b: string", "a != b", BinOp::NotEq),
        ("a: string | null, b: string", "a == b", BinOp::Eq),
        ("a: boolean", "a != true", BinOp::NotEq),
    ] {
        let typed_ast = lowered(&format!(
            "function f({params}): boolean {{\n  return {comparison};\n}}\n"
        ));
        let value = returned(&typed_ast);
        assert!(
            matches!(&value.kind, TypedExprKind::Binary { op: found, .. } if *found == op),
            "{comparison}"
        );
        assert_eq!(value.ty, Type::Boolean, "{comparison}");
    }
    for comparison in ["a == null", "a != undefined"] {
        let source =
            format!("function f(a: string | null): boolean {{\n  return {comparison};\n}}\n");
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("compares like"), "{found:?}");
    }
}

#[test]
fn an_operator_whose_right_operand_typescript_leaves_out_keeps_it() {
    // TypeScript gives `a ?? b` its left operand's type where the left is
    // never nullish, `a || b` where it is never falsy and `a && b` where
    // it is never truthy. The left operand may be a read narrowed to a type
    // it no longer has (rows `narrowing-across-calls` and
    // `path-narrowing-across-calls`, D-1021), so the node holds both; a
    // right operand of no type of the operator's, beside a value that had
    // its type when it was held, is checked at the operator's type.
    for (params, check, expression, ty) in [
        ("s: string | null", "s === null", "s ?? 5", Type::String),
        (
            "s: string",
            "s !== \"t\"",
            "s || 5",
            Type::StringLiteral("t".to_string()),
        ),
        ("n: number | null", "n !== null", "n && 5", Type::Null),
        // A left operand in parentheses.
        ("s: string | null", "s === null", "(s) ?? 5", Type::String),
    ] {
        let source = format!(
            "function f({params}): number {{\n  if ({check}) {{\n    return 0;\n  }}\n  const t = {expression};\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let whole = last_span(&source, expression);
        // (The cast of the right operand is the operator's too.)
        let node = only(&typed_ast, |expr| {
            let cast = matches!(expr.kind, TypedExprKind::Cast { .. });
            (expr.span == whole && !cast).then_some(expr)
        });
        assert_eq!(node.ty, ty, "{expression}");
        let (TypedExprKind::NullishCoalesce { lhs, rhs }
        | TypedExprKind::Binary {
            op: BinOp::And | BinOp::Or,
            lhs,
            rhs,
        }) = &node.kind
        else {
            panic!("{node:?}");
        };
        let expr = |id: &ExprId| typed_ast.try_expr(*id).unwrap();
        assert!(
            matches!(expr(lhs).kind, TypedExprKind::Narrowed { .. }),
            "{expression}"
        );
        let TypedExprKind::Cast {
            value,
            check: Some(check),
            ..
        } = &expr(rhs).kind
        else {
            panic!("{:?}", expr(rhs));
        };
        assert_eq!((&expr(rhs).ty, &**check), (&ty, &ty), "{expression}");
        assert_eq!(expr(value).kind, TypedExprKind::Number(5.0));
    }
}

#[test]
fn a_template_typescript_types_never_is_a_string() {
    // One whose substitution the left operand's test rules out takes the
    // substitution's `never`; it is a string where it is reached.
    for (params, expression) in [
        ("s: \"a\" | \"b\"", "s ?? `no ${s}`"),
        ("s: \"a\" | \"b\"", "s || `no ${s}`"),
        ("s: `p${string}`", "s ?? `no ${s}`"),
        (
            "s: \"a\" | \"b\", c: boolean",
            "s ?? (c ? `no ${s}` : \"\")",
        ),
    ] {
        let source = format!(
            "function f({params}): string {{\n  const t = {expression};\n  return t;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let whole = last_span(&source, "`no ${s}`");
        let template = only(&typed_ast, |expr| {
            let concatenation = matches!(expr.kind, TypedExprKind::Binary { op: BinOp::Add, .. });
            (expr.span == whole && concatenation).then_some(expr)
        });
        assert_eq!(template.ty, Type::String, "{expression}");
    }
}

#[test]
fn a_generic_value_an_array_spreads_in_a_left_out_operand_is_no_conversion() {
    // (An assertion's type is a slot of its own: the conversion is refused.)
    for (statement, lowers) in [
        ("const v = ok ?? [...t];", true),
        ("const v = ok ?? [...[...t]];", true),
        ("const v = ok ?? [t];", true),
        ("const v = h ?? [...[id]];", true),
        ("const v = h ?? (id as unknown);", false),
    ] {
        let source = format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\nfunction f<T>(t: T[], ok: string[], h: (n: number) => number): void {{\n  {statement}\n}}\n"
        );
        let refused = messages(&source);
        assert_eq!(refused.is_empty(), lowers, "{statement}: {refused:?}");
    }
}

/// The operands the tree holds to an operator's type (`stale_reads`): the
/// types of the casts with no check to a string or a bigint.
fn held_operands(typed_ast: &TypedAst) -> Vec<Type> {
    expressions(typed_ast)
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Cast {
                check: None,
                target_ty: target_ty @ (Type::String | Type::BigInt),
                ..
            } => Some(target_ty.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_string_beside_a_converted_operand_is_held_to_its_type() {
    // `text + 1` converts the `1` by TypeScript's type of `text`, which is
    // then held to it, but where it is a string whatever its operands hold.
    for (statement, held) in [
        ("return s + n;", 1),
        ("return n + s;", 1),
        ("return (s) + n;", 1),
        ("return s + s;", 0),
        ("return \"a\" + n;", 0),
        ("return `a` + n;", 0),
        // (A template holds its own substitution.)
        ("return `${s}` + n;", 1),
        ("return typeof s + n;", 0),
        // (A converted operand makes the sum before it a string.)
        ("return s + n + n;", 1),
        ("return \"a\" + s + n;", 0),
        ("return s + s + n;", 1),
        ("return s + (n + \"a\");", 0),
        // (An object's ToPrimitive is the addition's: nothing is converted.)
        ("return s + String(u);", 0),
        ("return s + `${u}`;", 0),
        // (A key of a type parameter's object is of no type the back end
        // tests as a string.)
        (
            "let t = \"\"; for (const k in o) { t = k + n; } return t;",
            0,
        ),
        ("return x + n;", 0),
        ("s += n; return s;", 1),
        ("s += s; return s;", 0),
        ("return `${E.a}`;", 0),
        ("return E.a + n;", 0),
        ("let t = \"a\"; t += n; return t;", 1),
        ("let i = 1n; ++i; return `${i}`;", 1),
        ("let i = 1n; --i; return `${i}`;", 0),
        ("let i = 1; ++i; return `${i}`;", 0),
    ] {
        let source = format!(
            "enum E {{ a = \"a\" }}\nfunction f<T>(s: string, n: number, u: unknown, o: T, x: Extract<keyof T, string>): string {{ {statement} }}\n"
        );
        assert_eq!(held_operands(&lowered(&source)).len(), held, "{statement}");
    }
}

#[test]
fn an_operand_converted_beside_a_string_is_held_to_the_primitives() {
    // JavaScript's `+` asks an object for its `valueOf`, ToString for its
    // `toString`: a value TypeScript has as a primitive is held to them
    // before it is converted, but where it is one whatever it reads.
    let is_primitives = |ty: &Type| matches!(ty, Type::Union(members) if members.len() == 6);
    for (operand, held) in [
        ("n", 1),
        ("(n)", 1),
        ("b.n", 1),
        ("c", 1),
        ("(c ? n : 1)", 1),
        ("n!", 1),
        // A literal, an operator that makes a primitive, a constant.
        ("1", 0),
        ("null", 0),
        ("-n", 0),
        ("(n * 2)", 0),
        ("(n > 1)", 0),
        ("!c", 0),
        ("E.a", 0),
        ("(E.a)", 0),
        ("undefined", 0),
        // A string, and a value that may be an object: neither is converted.
        ("s", 0),
        ("u", 0),
        // A template converts any value by ToString, as JavaScript does.
        ("`${n}`", 0),
    ] {
        let source = format!(
            "enum E {{ a }}\nfunction f(s: string, n: number, c: boolean, u: unknown, b: {{ n: number }}): string {{ return \"a\" + {operand}; }}\n"
        );
        let found = expressions(&lowered(&source))
            .iter()
            .filter(|expr| {
                matches!(&expr.kind, TypedExprKind::Cast { check: None, target_ty, .. } if is_primitives(target_ty))
            })
            .count();
        assert_eq!(found, held, "{operand}");
    }
}

#[test]
fn a_string_of_a_deferred_type_is_converted_to_the_operators() {
    // The contract's `+` is of strings: a value TypeScript reads as a string
    // whose lowered type is none (a deferred `Uppercase<T>`, a key of a type
    // parameter's object) is converted by ToString, which gives it itself.
    let converted = |parameter: &str, value: &str| {
        let source = format!(
            "function f<T extends string, O>(x: {parameter}, n: number): string {{ return {value}; }}\n"
        );
        let typed_ast = lowered(&source);
        expressions(&typed_ast)
            .into_iter()
            .filter(|expr| {
                matches!(
                    expr.kind,
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        ..
                    }
                )
            })
            .count()
    };
    for (parameter, value, count) in [
        ("Uppercase<T>", "x + \"a\"", 1),
        ("Uppercase<T>", "`${x}`", 1),
        ("Uppercase<T>", "`${x}${n}`", 2),
        ("Uppercase<T>", "x + n", 2),
        ("Uppercase<T>", "x", 0),
        ("Extract<keyof O, string>", "\"a\" + x", 1),
        ("T", "x + \"a\"", 0),
        ("T", "`${x}`", 0),
        ("string", "x + n", 1),
        ("`a${string}`", "x + \"a\"", 0),
    ] {
        assert_eq!(converted(parameter, value), count, "{parameter}: {value}");
    }
}

#[test]
fn an_update_that_adds_converts_the_read_it_steps() {
    // `++` of a number adds one to its ToNumeric, `+x`; `--` converts by its
    // own operator. A postfix update of a member gives that number too, which
    // the read may not be: a stale one, itself or stored.
    let program = |update: &str| {
        format!(
            "type Box = {{ n: number | string; k: number; i: bigint | string }};\nfunction f(b: Box, x: number): void {{\n  if (typeof b.n === \"number\" && typeof b.i === \"bigint\") {{\n    {update};\n  }}\n}}\n"
        )
    };
    for (update, converted, held) in [
        ("++x", 1, 0),
        ("--x", 0, 0),
        ("++b.k", 1, 0),
        ("--b.k", 0, 0),
        ("++b.n", 1, 0),
        ("b.k++", 1, 0),
        ("b.k--", 1, 0),
        ("b.n++", 1, 0),
        ("b.n--", 1, 0),
        ("++b.i", 0, 1),
        ("b.i++", 0, 1),
        ("b.i--", 0, 1),
        ("--b.i", 0, 0),
    ] {
        let typed_ast = lowered(&program(update));
        let found = expressions(&typed_ast)
            .iter()
            .filter(|expr| matches!(expr.kind, TypedExprKind::Unary { op: UnOp::Pos, .. }))
            .count();
        assert_eq!(found, converted, "{update}");
        assert_eq!(
            held_operands(&typed_ast),
            vec![Type::BigInt; held],
            "{update}"
        );
    }
}

#[test]
fn a_substitution_that_may_be_no_string_is_converted() {
    // A template joins its parts as strings: a substitution that may be
    // stale is converted, and any other of a string is held to that, but
    // where it is one whatever its operands hold.
    for (template, converted, held) in [
        ("`${s}`", 0, 1),
        ("`${s}-${s}`", 0, 2),
        ("`${s}${s}`", 0, 2),
        ("`${`a`}${s}`", 0, 1),
        ("`${typeof s}`", 0, 0),
        ("`${s}${n}`", 1, 1),
        ("`${b.v}`", 1, 0),
        ("`a${b.v}b`", 1, 0),
        ("`${b.v!}`", 1, 0),
        ("`${b.v as string}`", 1, 0),
        ("`${b.v satisfies string}`", 1, 0),
        ("`${b.w}`", 0, 1),
        // (A member of an object that may be another.)
        ("`${b.o.k}`", 1, 0),
        ("`${n}`", 1, 0),
    ] {
        let source = format!(
            "type Box = {{ v: string | null; w: string; o: {{ k: string }} | null }};\nfunction f(b: Box, s: string, n: number): string {{\n  if (b.v === null || b.o === null) {{\n    return s;\n  }}\n  return {template};\n}}\n"
        );
        let typed_ast = lowered(&source);
        let found = expressions(&typed_ast)
            .iter()
            .filter(|expr| {
                matches!(
                    expr.kind,
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(found, converted, "{template}");
        assert_eq!(held_operands(&typed_ast).len(), held, "{template}");
    }
}

#[test]
fn an_element_a_fallback_reads_is_read_with_no_narrowing_where_the_operator_takes_it() {
    // `q[0] ?? "z"` past the test of `q[0]`: the element may be gone since,
    // and the operator takes its right operand of none. A place that always
    // holds a value, or whose other members are no value of the operator,
    // is the narrowed read.
    for (ty, test, expression, narrowed) in [
        ("string[]", "q[0] === \"x\"", "q[0] ?? \"z\"", false),
        ("(string | null)[]", "q[0] !== null", "q[0] ?? \"z\"", false),
        (
            "(string | null)[]",
            "q[0] !== null",
            "(q[0]) ?? \"z\"",
            false,
        ),
        ("(string | null)[]", "q[0] !== null", "q[0] || \"z\"", false),
        ("(string | null)[]", "q[0] !== null", "q[0]", true),
        ("(string | null)[]", "q[0] !== null", "q[0] && \"z\"", true),
        (
            "(string | number)[]",
            "typeof q[0] === \"string\"",
            "q[0] ?? \"z\"",
            true,
        ),
        ("[string | null]", "q[0] !== null", "q[0] ?? \"z\"", true),
        ("{ v: string | null }", "q.v !== null", "q.v ?? \"z\"", true),
    ] {
        let source = format!(
            "function f(q: {ty}): unknown {{\n  if ({test}) {{\n    return {expression};\n  }}\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            !narrowed_reads(&typed_ast).is_empty(),
            narrowed,
            "{ty}: {expression}"
        );
    }
}

/// How the tree holds the right operand of an operator TypeScript leaves
/// it out of.
#[derive(Debug, PartialEq)]
enum RightOperand {
    /// As it is.
    Plain,
    /// Seen as an `unknown`.
    Unknown,
    /// Checked at the operator's type.
    Checked,
    Never,
}

#[test]
fn a_right_operand_left_out_beside_a_stale_read_is_seen_as_it_is() {
    use RightOperand::{Checked, Never, Plain, Unknown};
    let program = |test: &str, expression: &str| {
        format!(
            "type Box = {{ v: string | null; o: {{ a: number }} | null; n: number; f: (() => string) | null }};\nclass Late {{\n  late!: string;\n  early = \"a\";\n}}\nlet g: string | null = \"a\";\nfunction call(): string {{\n  g = null;\n  return \"a\";\n}}\nfunction f(b: Box, c: boolean, xs: string[], u: unknown, h: () => string, k: Late): number {{\n  let own: string | null = c ? \"a\" : null;\n  let set: string | null = c ? \"a\" : null;\n  let read: string | null = c ? \"a\" : null;\n  const clear = (): string | null => {{\n    set = null;\n    return read;\n  }};\n  if ({test}) {{\n    return 0;\n  }}\n  own;\n  clear();\n  const t = {expression};\n  return 1;\n}}\n"
        )
    };
    for (test, expression, held) in [
        // A path, a global, and a local a closure reads: read again, but a
        // local nothing assigns, or no closure reads.
        ("b.v === null", "b.v ?? 5", Unknown),
        ("b[\"v\"] === null", "b[\"v\"] ?? 5", Unknown),
        ("g === null", "g ?? 5", Unknown),
        ("set === null", "set ?? 5", Unknown),
        ("read === null", "read ?? 5", Checked),
        ("own === null", "own ?? 5", Checked),
        // A path nothing narrowed, and a call's value.
        ("c", "b.n ?? null", Checked),
        ("c", "call() ?? null", Checked),
        ("b.v === null", "b.v.trim() ?? null", Checked),
        // Beside a boolean TypeScript does not know of, whose operator is
        // typed with both operands' types.
        ("b.o === null", "!b.o && 5", Plain),
        // Through the operators whose value is an operand's, not `!`, whose
        // value is its own.
        ("b.v === null", "(b.v) ?? 5", Unknown),
        ("b.v === null", "(c ? \"x\" : b.v) ?? 5", Unknown),
        ("b.v === null", "(c ? b.v : \"x\") ?? 5", Unknown),
        ("own === null", "(c ? own : \"x\") ?? 5", Checked),
        ("b.v === null", "(call(), b.v) ?? 5", Unknown),
        ("b.v === null", "(b.v, call()) ?? 5", Checked),
        ("b.v === null", "(b.v ?? call()) ?? 5", Unknown),
        ("b.v === null", "(call() || b.v) ?? 5", Unknown),
        ("b.v === null", "(c && b.v) ?? 5", Unknown),
        // Of an `unknown`, and of a type of the operator's.
        ("b.v === null", "b.v ?? u", Plain),
        ("own === null", "own ?? u", Checked),
        ("b.v === null", "b.v ?? \"x\"", Plain),
        // A read that may find no value, by its value (row `missing-value`).
        ("c", "xs[0] ?? 5", Plain),
        // A field declared `x!: T`, which may be read before it is assigned
        // (row `definite-assignment-field`), and one that is not.
        ("c", "k.late ?? 5", Unknown),
        ("c", "k[\"late\"] ?? 5", Unknown),
        ("c", "k.early ?? 5", Checked),
        // A type whose test the back end cannot make, which nothing it is
        // left out for is of; beside a stale one, as any.
        ("c", "h ?? 5", Never),
        ("c", "b ?? 5", Never),
        ("b.f === null", "b.f ?? 5", Unknown),
        // Past a cast of a stale read, which gives a value of its type; an
        // assertion of the read's own type is the read.
        ("b.v === null", "(b.v as \"a\") ?? 5", Checked),
        ("b.v === null", "(c ? (b.v as \"a\") : \"b\") ?? 5", Checked),
        ("b.v === null", "(c ? (b.v as \"a\") : b.v) ?? 5", Unknown),
        ("b.v === null", "(b.v as string) ?? 5", Unknown),
    ] {
        let source = program(test, expression);
        let typed_ast = lowered(&source);
        let whole = last_span(&source, expression);
        // (The cast of the right operand is the operator's too.)
        let node = only(&typed_ast, |expr| {
            let cast = matches!(expr.kind, TypedExprKind::Cast { .. });
            (expr.span == whole && !cast).then_some(expr)
        });
        let (TypedExprKind::NullishCoalesce { rhs, .. }
        | TypedExprKind::Binary {
            op: BinOp::And | BinOp::Or,
            rhs,
            ..
        }) = &node.kind
        else {
            panic!("{expression}: {node:?}");
        };
        let rhs = typed_ast.try_expr(*rhs).unwrap();
        let found = match &rhs.kind {
            TypedExprKind::Cast {
                check: None,
                target_ty: Type::Unknown,
                ..
            } => Unknown,
            TypedExprKind::Cast {
                check: Some(check),
                target_ty,
                ..
            } if *target_ty == node.ty && **check == node.ty => Checked,
            TypedExprKind::Cast {
                check: Some(check),
                target_ty: Type::Never,
                ..
            } if **check == Type::Never => Never,
            _ => Plain,
        };
        assert_eq!(found, held, "{expression}: {rhs:?}");
    }
}

#[test]
fn an_operator_whose_left_operand_is_surely_its_value_is_that_operand() {
    // A value the operand makes, a declared function, and, for a
    // `??`, an `x!`, which is checked: the right operand is never taken.
    let kept = |expression: &str| {
        let source = format!(
            "class C {{ k: number = 1; }}\nfunction g(): number {{\n  return 1;\n}}\nfunction f(s: \"a\" | null): number {{\n  let l: unknown = s;\n  const t = {expression};\n  return 1;\n}}\n"
        );
        expressions(&lowered(&source))
            .iter()
            .any(|expr| expr.kind == TypedExprKind::Number(5.0))
    };
    for expression in [
        "typeof s || 5",
        "new C() ?? 5",
        "new C() || 5",
        "g || 5",
        "(g) ?? 5",
        "s! ?? 5",
        "(l = \"\") && 5",
        "(l = (l = typeof s)) || 5",
    ] {
        assert!(!kept(expression), "{expression}");
    }
    // (`s!` is checked to be no `null`; its value may still be stale.)
    for expression in [
        "s! || 5",
        "g() ?? 5",
        "(s as string) ?? 5",
        "(l = g()) ?? 5",
    ] {
        assert!(kept(expression), "{expression}");
    }
}

#[test]
fn an_operator_whose_left_operand_may_give_way_holds_both() {
    // A string may be empty, a `number | null` may be `null`.
    let source = "function f(s: string, n: number | null): number {\n  const a = s || 7;\n  const b = n ?? 7;\n  const c = s && 7;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let nodes: Vec<&str> = expressions(&typed_ast)
        .iter()
        .filter_map(|expr| match expr.kind {
            TypedExprKind::Binary { op: BinOp::Or, .. } => Some("||"),
            TypedExprKind::Binary { op: BinOp::And, .. } => Some("&&"),
            TypedExprKind::NullishCoalesce { .. } => Some("??"),
            _ => None,
        })
        .collect();
    assert_eq!(nodes, ["||", "??", "&&"]);
    // A call that is such a left operand keeps its authored arguments (it
    // packs a rest parameter's) under its own span.
    let source = "function f(p: \"a\" | \"b\"): string {\n  return p.concat(\"q\") ?? \"d\";\n}\n";
    let typed_ast = lowered(source);
    let call = last_span(source, "p.concat(\"q\")");
    let TypedExprKind::NullishCoalesce { lhs, .. } = &returned(&typed_ast).kind else {
        panic!("{:?}", returned(&typed_ast));
    };
    assert_eq!(typed_ast.try_expr(*lhs).unwrap().span, call);
    assert_eq!(
        typed_ast.authored_arguments.keys().collect::<Vec<_>>(),
        [&(call.file.0, call.start, call.end)]
    );
}

#[test]
fn a_conditional_a_coalescing_and_a_non_null_assertion_are_their_nodes() {
    let typed_ast = lowered(
        "function f(c: boolean, a: string, b: number): string | number {\n  return c ? a : b;\n}\n",
    );
    let value = returned(&typed_ast);
    let TypedExprKind::Ternary { cond, then_, else_ } = &value.kind else {
        panic!("{value:?}");
    };
    let ty = |id: &ExprId| typed_ast.try_expr(*id).unwrap().ty.clone();
    assert_eq!(
        (ty(cond), ty(then_), ty(else_)),
        (Type::Boolean, Type::String, Type::Number)
    );
    assert_eq!(value.ty, Type::union(vec![Type::String, Type::Number]));
    // Each of the three is lowered: a construct refused in one hides none
    // in another.
    let source = "function f(c: boolean): number {\n  return (({ get v() { return c; } }).v) ? (({ get v() { return 1; } }).v) : (({ get v() { return 2; } }).v);\n}\n";
    assert_eq!(
        messages(source),
        vec![not_lowered_message("a `GetAccessor`"); 3]
    );
    let typed_ast = lowered(
        "function f(a: number | null | undefined, b: number): number {\n  return a ?? b;\n}\n",
    );
    let value = returned(&typed_ast);
    let TypedExprKind::NullishCoalesce { lhs, rhs } = &value.kind else {
        panic!("{value:?}");
    };
    let ty = |id: &ExprId| typed_ast.try_expr(*id).unwrap().ty.clone();
    assert_eq!(
        ty(lhs),
        Type::union(vec![Type::Number, Type::Null, Type::Undefined])
    );
    assert_eq!(ty(rhs), Type::Number);
    assert_eq!(value.ty, Type::Number);
    // The node's type is its own, not its right operand's.
    let typed_ast =
        lowered("function f(s: string | null): string | number {\n  return s ?? 5;\n}\n");
    assert_eq!(
        returned(&typed_ast).ty,
        Type::union(vec![Type::String, Type::NumberLiteral(LiteralF64(5.0))])
    );
    // A left operand that may be `undefined` and not `null`, or `null` and
    // not `undefined`, takes its right operand too.
    for absent in ["undefined", "null"] {
        let typed_ast = lowered(&format!(
            "function f(a: number | {absent}, b: number): number {{\n  return a ?? b;\n}}\n"
        ));
        assert!(
            matches!(
                returned(&typed_ast).kind,
                TypedExprKind::NullishCoalesce { .. }
            ),
            "{absent}"
        );
    }
    let source = "function f(a: number | null): number {\n  return (({ get v() { return a; } }).v) ?? (({ get v() { return 2; } }).v);\n}\n";
    assert_eq!(
        messages(source),
        vec![not_lowered_message("a `GetAccessor`"); 2]
    );
    // `x!`: the value, checked at run time (row `non-null`, O-42), of
    // the type without `null` and `undefined`.
    let typed_ast = lowered("function f(a: string | null): string {\n  return a!;\n}\n");
    let value = returned(&typed_ast);
    let TypedExprKind::NonNullAssert { value: asserted } = &value.kind else {
        panic!("{value:?}");
    };
    assert_eq!(
        typed_ast.try_expr(*asserted).unwrap().ty,
        nullable(Type::String)
    );
    assert_eq!(value.ty, Type::String);
}

#[test]
fn typeof_beside_a_tag_is_a_test_of_the_operand() {
    for (tag, kind) in [
        ("undefined", TypeofTagKind::Undefined),
        ("bigint", TypeofTagKind::BigInt),
        ("number", TypeofTagKind::Number),
        ("string", TypeofTagKind::String),
        ("boolean", TypeofTagKind::Boolean),
        ("object", TypeofTagKind::Object),
        ("function", TypeofTagKind::Function),
    ] {
        // Either side first, in parentheses or not, the tag a string of
        // either quote.
        for comparison in [
            format!("typeof x === \"{tag}\""),
            format!("\"{tag}\" === typeof x"),
            format!("(typeof x) === (`{tag}`)"),
        ] {
            let source =
                format!("function f(x: unknown): boolean {{\n  return {comparison};\n}}\n");
            let typed_ast = lowered(&source);
            let value = returned(&typed_ast);
            let TypedExprKind::TypeofTag {
                value: operand,
                tag: found,
            } = &value.kind
            else {
                panic!("{comparison}: {value:?}");
            };
            assert_eq!(*found, kind, "{comparison}");
            assert_eq!(value.ty, Type::Boolean, "{comparison}");
            assert_eq!(value.span, last_span(&source, &comparison), "{comparison}");
            let operand = typed_ast.try_expr(*operand).unwrap();
            assert!(matches!(operand.kind, TypedExprKind::LocalRef { .. }));
            assert_eq!(operand.ty, Type::Unknown);
        }
        // `!==` is the test under a `!`.
        let comparison = format!("typeof x !== \"{tag}\"");
        let source = format!("function f(x: unknown): boolean {{\n  return {comparison};\n}}\n");
        let typed_ast = lowered(&source);
        let value = returned(&typed_ast);
        let TypedExprKind::Unary {
            op: UnOp::Not,
            operand,
        } = &value.kind
        else {
            panic!("{comparison}: {value:?}");
        };
        assert_eq!(value.ty, Type::Boolean);
        let test = typed_ast.try_expr(*operand).unwrap();
        assert!(
            matches!(&test.kind, TypedExprKind::TypeofTag { tag: found, .. } if *found == kind),
            "{comparison}"
        );
        assert_eq!(test.ty, Type::Boolean);
        assert_eq!(test.span, value.span);
    }
}

#[test]
fn a_tag_no_value_has_is_false_after_the_operand() {
    // TypeScript admits `"symbol"`; the runtime has no symbol.
    let source = "function f(x: unknown): boolean {\n  return typeof x === \"symbol\";\n}\n";
    let typed_ast = lowered(source);
    let value = returned(&typed_ast);
    let TypedExprKind::EffectThen { effect, result } = &value.kind else {
        panic!("{value:?}");
    };
    assert_eq!(value.ty, Type::Boolean);
    assert!(matches!(
        typed_ast.try_expr(*effect).unwrap().kind,
        TypedExprKind::LocalRef { .. }
    ));
    let result = typed_ast.try_expr(*result).unwrap();
    assert!(matches!(result.kind, TypedExprKind::Boolean(false)));
    assert_eq!(result.ty, Type::BooleanLiteral(false));
    // `!==`: its negation.
    let source = "function f(x: unknown): boolean {\n  return typeof x !== \"symbol\";\n}\n";
    let typed_ast = lowered(source);
    let value = returned(&typed_ast);
    let TypedExprKind::Unary {
        op: UnOp::Not,
        operand,
    } = &value.kind
    else {
        panic!("{value:?}");
    };
    assert!(matches!(
        typed_ast.try_expr(*operand).unwrap().kind,
        TypedExprKind::EffectThen { .. }
    ));
}

#[test]
fn comparisons_of_typeof_with_a_tag_held_by_no_literal_are_refused() {
    // A tag that is no literal, refused for its value (a comparison
    // of `typeof x` as a value with a string lowers, INT-020).
    let source = "function f(x: unknown): string {\n  const t = ({ get v() { return \"string\"; } }).v;\n  return typeof x === t ? \"a\" : \"b\";\n}\n";
    assert_eq!(
        messages(source).first(),
        Some(&not_lowered_message("a `GetAccessor`"))
    );
    // `==` and `!=` with a literal tag are `TypeofTag`s as `===` and `!==`
    // are (row `loose-eq-as-strict`, PRF-003).
    for (comparison, negated) in [
        ("typeof x == \"string\"", false),
        ("\"number\" != typeof x", true),
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: unknown): boolean {{\n  return {comparison};\n}}\n"
        ));
        let value = returned(&typed_ast);
        // (`!==` is the test under a `!`.)
        let found = match &value.kind {
            TypedExprKind::TypeofTag { .. } => Some(false),
            TypedExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => match &typed_ast.try_expr(*operand).unwrap().kind {
                TypedExprKind::TypeofTag { .. } => Some(true),
                _ => None,
            },
            _ => None,
        };
        assert_eq!(found, Some(negated), "{comparison}: {:?}", value.kind);
    }
    // `typeof x` as a value lowers since INT-020 (`lowering_operators.rs`),
    // and so does its comparison with a tag held by a name, one of two
    // values, or with another operator.
    for body in [
        "return typeof x;",
        "return typeof x < \"string\" ? \"a\" : \"b\";",
    ] {
        lowered(&format!(
            "function f(x: unknown): string {{\n  {body}\n}}\n"
        ));
    }
    lowered(
        "function f(x: unknown, t: \"string\" | \"number\"): boolean {\n  return typeof x === t;\n}\n",
    );
}

#[test]
fn a_compound_assignment_and_a_call_read_their_narrowed_target_and_callee() {
    // `x %= 3`: the target's read is narrowed, the write is to the
    // declared type.
    let source = "function f(x: number | null): number {\n  if (x !== null) {\n    x %= 3;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let reads = narrowed_reads(&typed_ast);
    let [read] = reads.as_slice() else {
        panic!("{reads:#?}");
    };
    assert_eq!(read.node.ty, Type::Number);
    let target = (0..typed_ast.stmts_len())
        .find_map(|index| {
            let id = submilli_front_end::StmtId(u32::try_from(index).unwrap());
            match &typed_ast.try_stmt(id).unwrap().kind {
                TypedStmtKind::AssignLocal {
                    target_ty,
                    narrowed_shadow_ty,
                    value,
                    ..
                } => Some((target_ty.clone(), narrowed_shadow_ty.clone(), *value)),
                _ => None,
            }
        })
        .unwrap();
    assert_eq!(target.0, nullable(Type::Number));
    assert_eq!(target.1, None);
    let TypedExprKind::Binary {
        op: BinOp::Rem,
        lhs,
        ..
    } = &typed_ast.try_expr(target.2).unwrap().kind
    else {
        panic!();
    };
    assert!(matches!(
        typed_ast.try_expr(*lhs).unwrap().kind,
        TypedExprKind::Narrowed { .. }
    ));
    // A function value that is narrowed is called through its narrowed
    // read.
    let source = "function f(g: (() => number) | null): number {\n  if (g !== null) {\n    return g();\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let callee = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::CallClosure {
            callee,
            receiver: None,
            args,
            type_args,
        } => {
            assert!(args.is_empty() && type_args.is_empty());
            Some(typed_ast.try_expr(*callee).unwrap())
        }
        _ => None,
    });
    assert!(matches!(callee.kind, TypedExprKind::Narrowed { .. }));
    assert!(matches!(callee.ty, Type::Function { .. }));
    assert_eq!(callee.span, last_span(source, "g();").with_len(1));
}

trait WithLen {
    fn with_len(self, len: u32) -> Self;
}

impl WithLen for Span {
    fn with_len(self, len: u32) -> Self {
        Span::new(self.file, self.start, self.start + len).unwrap()
    }
}

const TOO_TALL: &str = "lowered expression nesting exceeds the compiler limit of 1024 levels";

#[test]
fn a_level_is_left_after_the_node_that_entered_it() {
    // More narrowed reads, operands TypeScript leaves out and negated
    // `typeof` tests in a row than the tree may be tall: each level a
    // node enters is left after it, so a function of them lowers.
    for (params, before, statement) in [
        (
            "x: number | null",
            "  if (x === null) {\n    return 0;\n  }\n",
            "n = n + x;",
        ),
        ("x: number", "", "n = n + (x ?? 1);"),
        ("u: unknown", "", "n = typeof u !== \"string\" ? n : 0;"),
    ] {
        let source = format!(
            "function f({params}): number {{\n  let n = 0;\n{before}{}  return n;\n}}\n",
            format!("  {statement}\n").repeat(1100)
        );
        assert!(messages(&source).is_empty(), "{statement}");
    }
}

#[test]
fn a_chain_of_400_000_operators_ends_at_the_trees_height() {
    // The checker checks a chain of operators by a loop, and the typed
    // facts follow it with a frame an operator: the chain is as long as
    // its author made it, and the lowering then meets the tree's height.
    // (The base gives the same limit.)
    let source = format!(
        "function f(): number {{\n  return 1{};\n}}\n",
        " + 1".repeat(400_000)
    );
    assert_eq!(limit_of(&source), TOO_TALL);
}

/// The limit `source` fails with.
fn limit_of(source: &str) -> String {
    let failure = typecheck_checked(source, FILE).unwrap_err();
    match failure.fatal {
        Some(CompilerFailure::Limit { message, .. }) => message,
        other => panic!("{other:?} {:?}", failure.diagnostics),
    }
}

/// `0 + (0 + (… inner))` with `levels` additions in a function's last
/// `return`, after `before`: `inner` is at level `levels + 3` of the typed
/// tree.
fn nested(header: &str, before: &str, levels: usize, inner: &str) -> String {
    format!(
        "{header} {{\n  {before}\n  return {}{inner}{};\n}}\n",
        "0 + (".repeat(levels),
        ")".repeat(levels)
    )
}

#[test]
fn each_level_a_narrowing_or_a_condition_adds_counts_to_the_trees_height() {
    // A plain read is at its node's level.
    let plain = "function f(x: number): number";
    lowered(&nested(plain, "", 1021, "x"));
    assert_eq!(limit_of(&nested(plain, "", 1022, "x")), TOO_TALL);
    // A narrowed read's source and binding are a level below it.
    let narrowed = "function f(x: number | null): number";
    let check = "if (x === null) {\n    return 0;\n  }";
    lowered(&nested(narrowed, check, 1020, "x"));
    assert_eq!(limit_of(&nested(narrowed, check, 1021, "x")), TOO_TALL);
    // An operand of `? :`, of `??` and of `!` (the postfix one) is a
    // level below its node.
    let flags = "function f(c: boolean, n: number | null): number";
    for inner in ["(c ? 1 : 2)", "(n ?? 1)", "n!"] {
        lowered(&nested(flags, "", 1020, inner));
        assert_eq!(
            limit_of(&nested(flags, "", 1021, inner)),
            TOO_TALL,
            "{inner}"
        );
    }
    // A `typeof` test's operand is a level below it, the test a level
    // below its negation, and the `false` of a tag no value has a level
    // below its node.
    let unknown = "function f(x: unknown): number";
    for (levels, test) in [
        (1019, "typeof x === \"string\""),
        (1018, "typeof x !== \"string\""),
        (1019, "typeof x === \"symbol\""),
        (1018, "typeof x !== \"symbol\""),
    ] {
        let inner = format!("({test} ? 1 : 2)");
        lowered(&nested(unknown, "", levels, &inner));
        assert_eq!(
            limit_of(&nested(unknown, "", levels + 1, &inner)),
            TOO_TALL,
            "{test}"
        );
    }
}

#[test]
fn a_closures_parameter_is_a_local_of_the_closures_own_scope() {
    // The function's parameters are of scope 1 and its body's block of
    // scope 2; the closure's parameters open a scope of their own, at
    // the top level too.
    let source = "function f(s: string | null): number {\n  const t = (x: number | string): number => (typeof x === \"string\" ? x.length : x);\n  return s === null ? t(1) : s.length;\n}\nconst u = (y: number | string): number => (typeof y === \"string\" ? y.length : y);\n";
    let typed_ast = lowered(source);
    let mut scopes: Vec<(String, u32)> = narrowed_reads(&typed_ast)
        .iter()
        .map(|read| match &read.path.root {
            BindingId::Local { name, decl_scope } => (name.clone(), decl_scope.0),
            other => panic!("{other:?}"),
        })
        .collect();
    scopes.sort();
    scopes.dedup();
    assert_eq!(
        scopes,
        [
            ("s".to_string(), 2),
            ("x".to_string(), 4),
            ("y".to_string(), 1)
        ]
    );
}

#[test]
fn an_element_read_keyed_by_a_narrowed_binding_is_narrowed_by_it() {
    // I-680 (D-784): TypeScript names `leaves[key]` by the binding `key`
    // (`string | null`, tested), so the element read is narrowed: the key,
    // a `Narrowed` read of a module-level binding or a local's narrowed
    // read, is the binding's read, as its plain read is.
    for key in [
        "const key: string | null = \"k\";\n",
        "let key: string | null = \"k\";\n",
    ] {
        let source = format!(
            "class Leaf {{\n  z: number | null = 3;\n}}\n{key}function main(): number {{\n  const leaves: Record<string, Leaf> = {{ k: new Leaf() }};\n  if (key !== null && leaves[key] !== undefined && leaves[key].z !== null) {{\n    const n: number = leaves[key].z;\n    return n;\n  }}\n  return 0;\n}}\n"
        );
        lowered(&source);
    }
    lowered(
        "class Leaf {\n  z: number | null = 3;\n}\nfunction main(): number {\n  const key: string | null = \"k\";\n  const leaves: Record<string, Leaf> = { k: new Leaf() };\n  if (key !== null && leaves[key] !== undefined && leaves[key].z !== null) {\n    const n: number = leaves[key].z;\n    return n;\n  }\n  return 0;\n}\n",
    );
}

#[test]
fn the_truth_of_many_object_types_is_checked_in_linear_time() {
    // Row `object-type-truthiness` asks, once per object type, whether a
    // primitive is assignable to it: `n` interfaces, half of which a
    // `number` is (only `valueOf`), each tested by `!` and `||` in its own
    // function, and a union of all of them tested once.
    let program = |n: usize| {
        let mut source = String::new();
        for i in 0..n {
            let member = if i % 2 == 0 {
                String::new()
            } else {
                format!(" m{i}: number;")
            };
            write!(
                source,
                "interface I{i} {{ valueOf(): number;{member} }}\nfunction f{i}(x: I{i}, d: I{i}): boolean {{\n  return !(x || d);\n}}\n"
            )
            .unwrap();
        }
        let union: Vec<String> = (0..n).map(|i| format!("I{i}")).collect();
        write!(
            source,
            "function all(u: {}): boolean {{\n  return !u;\n}}\n",
            union.join(" | ")
        )
        .unwrap();
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let started = std::time::Instant::now();
        lowered(&source);
        started.elapsed()
    };
    let small = time(500);
    let large = time(4_000);
    // 8x the program: a relation asked per pair of types would take 64x.
    assert!(
        large < small * 14 + std::time::Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

/// Statements past a closure that may set `found`, an operator of each, and
/// what the lowering makes its type, with the cast of its value.
const UNKNOWN_BOOLEANS: [(&str, &str, &str); 126] = [
    // Only its truth is used.
    ("if (!found && n) {}", "!found && n", "unknown"),
    ("while (!found && n) {}", "!found && n", "unknown"),
    ("do {} while (!found && n);", "!found && n", "unknown"),
    ("for (; !found && n; ) {}", "!found && n", "unknown"),
    ("n = (!found && n) ? 1 : 2;", "!found && n", "unknown"),
    ("c = !(!found && n);", "!found && n", "unknown"),
    ("if (c || (!found && n)) {}", "!found && n", "unknown"),
    ("if (c ? !found && n : s) {}", "!found && n", "unknown"),
    (
        "if (c ? !found && n : s) {}",
        "c ? !found && n : s",
        "unknown",
    ),
    ("if ((!found && n) ?? c) {}", "!found && n", "unknown"),
    ("if ((h(), !found && n)) {}", "!found && n", "unknown"),
    (
        "if (c ? (h(), !found && n) : s) {}",
        "c ? (h(), !found && n) : s",
        "unknown",
    ),
    ("if (!found || n) {}", "!found || n", "unknown"),
    (
        "if ((c ? !found : null) || c) {}",
        "c ? !found : null",
        "unknown",
    ),
    // (With no such boolean, but an operand of no type of its own.)
    ("if (xs ?? n) {}", "xs ?? n", "unknown"),
    ("const t = xs ?? n;", "xs ?? n", "number[]"),
    // Nothing of it is.
    ("!found && h();", "!found && h()", "unknown"),
    ("!found || h();", "!found || h()", "unknown"),
    ("c ? h() : !found && h();", "!found && h()", "unknown"),
    ("void (!found && h());", "!found && h()", "unknown"),
    ("(!found && h(), h());", "!found && h()", "unknown"),
    ("for (!found && h(); c; ) {}", "!found && h()", "unknown"),
    ("for (; c; !found && h()) {}", "!found && h()", "unknown"),
    (
        "!found || (o.a ??= xs[5]);",
        "!found || (o.a ??= xs[5])",
        "unknown",
    ),
    // Its value is.
    (
        "const t = !found && n;",
        "!found && n",
        "boolean|number as number",
    ),
    (
        "const t = !found || n;",
        "!found || n",
        "boolean|number as true, a boolean",
    ),
    (
        "const t = c ? !found : null;",
        "c ? !found : null",
        "boolean|null as null|true",
    ),
    (
        "const t = s ?? !found;",
        "s ?? !found",
        "boolean|string as string|true",
    ),
    ("const t = !found && h;", "!found && h", "() => string"),
    (
        "const t = !found || u;",
        "!found || u",
        "unknown as true, a boolean",
    ),
    // (From the start of a local, a member, a call, and a read that may
    // find no value.)
    (
        "const none = !found; const t = none && n;",
        "none && n",
        "boolean|number as number",
    ),
    (
        "const t = !p.h || n;",
        "!p.h || n",
        "boolean|number as number",
    ),
    (
        "const t = !p.h && n;",
        "!p.h && n",
        "boolean|number as false, a boolean",
    ),
    (
        "const t = !xs[0].toFixed && n;",
        "!xs[0].toFixed && n",
        "boolean|number as false, a boolean",
    ),
    (
        "const t = !pick() && n;",
        "!pick() && n",
        "boolean|number as false, a boolean",
    ),
    (
        "const got = ps[0]; const t = !got && n;",
        "!got && n",
        "boolean|number as false, a boolean",
    ),
    // (An operand that is such an operator, of a stale read as well.)
    (
        "const t = ((xs || found) && !found) || s;",
        "((xs || found) && !found) || s",
        "boolean|null|string as true, a boolean",
    ),
    (
        "const t = ((found || !found) ?? null) && s;",
        "((found || !found) ?? null) && s",
        "boolean|null|string as null|string",
    ),
    // Any boolean is of its type.
    ("const t = !found && c;", "!found && c", "boolean"),
    ("const t = !found && u;", "!found && u", "unknown"),
    ("const t = c ? !found : c;", "c ? !found : c", "boolean"),
    // The value of a read that may find none is followed by the back end.
    (
        "const t = !found && xs[0];",
        "!found && xs[0]",
        "number|undefined",
    ),
    (
        "const t = !found && (xs[0] ?? null);",
        "!found && (xs[0] ?? null)",
        "number",
    ),
    (
        "const hit = xs[0] ?? null; const t = !found && hit;",
        "!found && hit",
        "number",
    ),
    ("const t = xs[0] ?? !found;", "xs[0] ?? !found", "number"),
    (
        "const t = ((ps[0] ?? null) && !found) || n;",
        "((ps[0] ?? null) && !found) || n",
        "true",
    ),
    // (Where TypeScript leaves it out, too.)
    (
        "const t = !found || xs[0];",
        "!found || xs[0]",
        "true|undefined",
    ),
    // What a constant says holds, and a read that may be stale is followed
    // by the back end.
    ("const t = true && n;", "true && n", "number"),
    ("const on = true; const t = on && n;", "on && n", "number"),
    ("let on = true; const t = on && n;", "on && n", "number"),
    (
        "const off = false; const t = off && u;",
        "off && u",
        "false",
    ),
    (
        "const off = false; const t = !off && u;",
        "!off && u",
        "unknown",
    ),
    ("const on = true; const t = on || u;", "on || u", "true"),
    // (A parameter or a member may have been given another.)
    (
        "const t = !xs && n;",
        "!xs && n",
        "boolean|number as false, a boolean",
    ),
    (
        "const t = q.ok && n;",
        "q.ok && n",
        "boolean|number as number",
    ),
    ("const t = found || n;", "found || n", "number"),
    // Brought to the operator any other way.
    (
        "let m = false; m = !found; if (m && n) {}",
        "m && n",
        "unknown",
    ),
    (
        "let m = false; m = !found; const t = m && n;",
        "m && n",
        "boolean|number as number",
    ),
    (
        "let m = false; const t = (m = !found) && n;",
        "(m = !found) && n",
        "boolean|number as number",
    ),
    (
        "let m = true; m &&= !found; const t = m && n;",
        "m && n",
        "boolean|number as number",
    ),
    (
        "let m = false; m = found; const t = !m && n;",
        "!m && n",
        "boolean|number as number",
    ),
    (
        "let m = !found; const t = m && n;",
        "m && n",
        "boolean|number as number",
    ),
    (
        "const t = id(!found) && n;",
        "id(!found) && n",
        "boolean|number as number",
    ),
    (
        "const m = { a: !found } as const; const t = m.a && n;",
        "m.a && n",
        "boolean|number as number",
    ),
    (
        "const [m] = [!found] as const; const t = m && n;",
        "m && n",
        "number",
    ),
    (
        "const t = (!found as true) && n;",
        "(!found as true) && n",
        "boolean|number as number",
    ),
    ("const t = y && n;", "y && n", "boolean|number as number"),
    (
        "const t = !y && n;",
        "!y && n",
        "boolean|number as false, a boolean",
    ),
    // (One that may find no value is followed by the back end.)
    ("const t = ys[0] && n;", "ys[0] && n", "number|undefined"),
    ("const t = ys[0] || s;", "ys[0] || s", "true"),
    (
        "const t = rs[\"a\"] && n;",
        "rs[\"a\"] && n",
        "number|undefined",
    ),
    ("if (rs[\"a\"] || n) {}", "rs[\"a\"] || n", "true|undefined"),
    (
        "const t = rs[\"a\"] || (c ? \"maybe\" : rs[\"b\"]);",
        "rs[\"a\"] || (c ? \"maybe\" : rs[\"b\"])",
        "true|undefined",
    ),
    (
        "const m = (ps[0] ?? null) && !found; const t = m || n;",
        "m || n",
        "true",
    ),
    (
        "const m = (ps[0] ?? null) && !found; if (m || n) {}",
        "m || n",
        "unknown",
    ),
    // (Beside one, a boolean the operator's type holds is held, or that of
    // an operand it takes; one TypeScript leaves out is not.)
    (
        "const m = !found; const t = m && ys[0];",
        "m && ys[0]",
        "boolean|undefined",
    ),
    (
        "const t = `${n}`[0] || (h(), q.ok);",
        "`${n}`[0] || (h(), q.ok)",
        "string|true",
    ),
    (
        "if (typeof s === \"string\" && s !== \"\") { const t = `a${n}` as \"b\" || xs[0] || (h(), q.ok); }",
        "`a${n}` as \"b\" || xs[0] || (h(), q.ok)",
        "\"b\"|boolean as \"b\"",
    ),
    // (The negation of a missing value is a `true` as any other.)
    (
        "const got = ps[0]; const t = c ? n : !got;",
        "c ? n : !got",
        "boolean|number as false|number",
    ),
    // A template TypeScript types `never` is a string: of no type of the
    // operator's, but where that is `never` too, or takes a string.
    (
        "const t = k || (c && `u ${k}`);",
        "c && `u ${k}`",
        "false|string as false, a boolean",
    ),
    (
        "const t = k || (c ? n : `u ${k}`);",
        "c ? n : `u ${k}`",
        "number|string as number",
    ),
    (
        "const t = k || (c ? s : `u ${k}`);",
        "c ? s : `u ${k}`",
        "null|string as \"a\"|\"b\"",
    ),
    (
        "const t = k || (c ? u : `u ${k}`);",
        "c ? u : `u ${k}`",
        "unknown as \"a\"|\"b\"",
    ),
    (
        "const t = k || (y && `u ${k}`);",
        "y && `u ${k}`",
        "boolean|string",
    ),
    (
        "const t = k || (c ? `u ${k}` : `v ${k}`);",
        "c ? `u ${k}` : `v ${k}`",
        "string",
    ),
    ("if (k || (c && `u ${k}`)) {}", "c && `u ${k}`", "unknown"),
    (
        "const t = k || (ys[0] && `u ${k}`);",
        "ys[0] && `u ${k}`",
        "string|undefined",
    ),
    // A tested one typed `false` has room for a `true`, beside the
    // `undefined` a missing value is taken as.
    (
        "const got = ps[0]; if (!got && !got) {}",
        "!got && !got",
        "boolean|undefined",
    ),
    (
        "const got = ps[0]; c = !(!got && !got);",
        "!got && !got",
        "boolean|undefined",
    ),
    ("if (!q && !q) {}", "!q && !q", "false"),
    (
        "const got = ps[0]; const t = !got && !got;",
        "!got && !got",
        "false",
    ),
    // (Of a function or a class, which nothing else is.)
    ("const t = !pick && n;", "!pick && n", "false"),
    // (Of an element as well, whose missing value is not followed.)
    (
        "const t = k || (c ? xs[0] : `u ${k}`);",
        "c ? xs[0] : `u ${k}`",
        "number|string as number",
    ),
    // An operator whose right operand is cast to its type gives no missing
    // value: one that takes it is of what the two may be.
    (
        "const t = q.ok || c || (s && c && `${n}`[0]);",
        "q.ok || c || (s && c && `${n}`[0])",
        "\"\"|boolean|null as true, a boolean",
    ),
    (
        "const t = !(y || c) && ((s && c) && xs[0]);",
        "!(y || c) && ((s && c) && xs[0])",
        "\"\"|boolean|null as false, a boolean",
    ),
    (
        "const m = q.ok || c || (s && c && `${n}`[0]); const t = m || \"e\";",
        "m || \"e\"",
        "\"e\"|boolean as true, a boolean",
    ),
    // (Of a type no cast tests as well.)
    (
        "const t = y || (p ?? xs[0]);",
        "y || (p ?? xs[0])",
        "boolean|{ h: () => string } as true, a boolean",
    ),
    (
        "const m = h || `${n}`[0]; const t = !y && m;",
        "!y && m",
        "() => string|boolean as false, a boolean",
    ),
    // (Beside a left one that may be stale, what is followed is that.)
    (
        "const t = q.ok || c || (found ?? xs[0]);",
        "q.ok || c || (found ?? xs[0])",
        "true",
    ),
    // (But a left one that is itself cast is not followed.)
    (
        "if (o.a === 1) { h(); const m = o.a || xs[0]; const t = y && m; }",
        "y && m",
        "1",
    ),
    (
        "if (o.a === 1) { h(); const m = (o.a || !found) || xs[0]; const t = y && m; }",
        "y && m",
        "1|boolean as 1",
    ),
    // (So of a local of a function that is lowered before it: whether its
    // value will be cast is known from its initializer. The right operand of
    // the `??`, tested at `k`'s type, and that of an element's, which is not;)
    (
        "function g(): void { const t = y || (c && m); } const m = (k ?? xs[0]) ?? n;",
        "y || (c && m)",
        "\"a\"|\"b\"|boolean as true, a boolean",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = (xs[0] ?? null) ?? n;",
        "y || (c && m)",
        "true",
    ),
    // (beside a stale one, which is followed;)
    (
        "if (o.a === 1) { h(); g(); function g(): void { const w = m || xs[0]; const t = y && w; } const m = o.a ?? xs[1]; }",
        "y && w",
        "1|undefined",
    ),
    (
        "if (o.a === 1) { h(); const m = o.a ?? xs[1]; const g = () => { const w = m || xs[0]; const t = y && w; }; g(); }",
        "y && w",
        "1|undefined",
    ),
    // (the operator itself, and one whose type has room for any boolean;)
    (
        "if (o.a === 1) { h(); g(); function g(): void { const w = m || xs[0]; const t = y && w; } const m = o.a || !found; }",
        "y && w",
        "1|boolean as 1",
    ),
    (
        "if (o.a) { h(); g(); function g(): void { const w = m || xs[0]; const t = y && w; } const m = o.a || !found; }",
        "y && w",
        "number|true|undefined",
    ),
    (
        "if (o.a === 1) { h(); g(); function g(): void { const w = m || xs[0]; const t = y && w; } const m = o.a || (!found && !found); }",
        "y && w",
        "1|boolean as 1",
    ),
    // (one that holds a boolean beside an element is followed;)
    (
        "function g(): void { const t = y || (c && m); } const m = (!y && xs[0]) && n;",
        "y || (c && m)",
        "true",
    ),
    // (an assertion, and one to the value's own type.)
    (
        "function g(): void { const t = y || (c && m); } const m = (xs[0] ?? null) as number | undefined;",
        "y || (c && m)",
        "boolean|number|undefined as true, a boolean",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = (xs[0] ?? null) as number;",
        "y || (c && m)",
        "true",
    ),
    // (an assertion of a missing element at the element's own type, which is
    // the element, and one at another's, which is a cast;)
    (
        "function g(): void { const t = y || (c && m); } const m = (xs[0] as number) ?? k;",
        "y || (c && m)",
        "true",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = (ps[0] as { h: () => string }) ?? k;",
        "y || (c && m)",
        "boolean|{ h: () => string } as true, a boolean",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = (ps[0] as { h: () => string } | null) || k;",
        "y || (c && m)",
        "\"a\"|\"b\"|boolean|{ h: () => string } as true, a boolean",
    ),
    // (a conditional cast to its type, one whose type has room for any
    // boolean, and one of an element.)
    (
        "function g(): void { const t = y || (c && m); } const m = c ? !found : n;",
        "y || (c && m)",
        "boolean|number as true, a boolean",
    ),
    (
        "const m = c ? !found : n; const t = y || (c && m);",
        "y || (c && m)",
        "boolean|number as true, a boolean",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = c ? !found : xs[0];",
        "y || (c && m)",
        "true",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = c ? !found : c;",
        "y || (c && m)",
        "true",
    ),
    (
        "function g(): void { const t = y || (c && m); } const m = c ? xs[0] : k;",
        "y || (c && m)",
        "true",
    ),
    // One typed `true` or `false` that gives an element's missing value is
    // of any boolean and `undefined`, where an operand is held to a boolean;
    // so is a local's read of it, in turn.
    (
        "const m = (ps[0] as { h: () => string }) && !y; if (m) {}",
        "(ps[0] as { h: () => string }) && !y",
        "boolean|undefined",
    ),
    (
        "const m = ps[0] && !y; if (m) {}",
        "ps[0] && !y",
        "boolean|undefined",
    ),
    (
        "const m = (ps[0] as { h: () => string }) && !y; const w = c && m; if (w) {}",
        "c && m",
        "boolean|undefined",
    ),
    (
        "const m = (ps[0] as { h: () => string }) && false; if (m) {}",
        "(ps[0] as { h: () => string }) && false",
        "false|undefined",
    ),
    // Nor does an assertion that is a cast; one to the value's own type is
    // the value.
    (
        "const t = q.ok || c || (xs[0] as number | undefined);",
        "q.ok || c || (xs[0] as number | undefined)",
        "boolean|number|undefined as true, a boolean",
    ),
    (
        "const t = q.ok || c || ((xs[0] ?? null) as number | undefined);",
        "q.ok || c || ((xs[0] ?? null) as number | undefined)",
        "boolean|number|undefined as true, a boolean",
    ),
    (
        "const t = q.ok || c || (xs[0] as number);",
        "q.ok || c || (xs[0] as number)",
        "true|undefined",
    ),
];

/// Statements as those of [`UNKNOWN_BOOLEANS`], an operand of an operator
/// whose type holds a function, and what it is tested as by itself.
const TESTED_APART: [(&str, &str, Option<&str>); 14] = [
    ("const t = !found && h;", "!found", Some("true")),
    ("const t = !found && p;", "!found", Some("true")),
    ("const t = !found && ps;", "!found", Some("true")),
    ("const t = c ? !found : h;", "!found", Some("true")),
    ("const t = c ? p : !s;", "!s", None),
    ("const t = !y || p;", "!y", Some("false")),
    ("const t = y && p;", "y", Some("true")),
    // One the operator's type has no room for is of no type it takes.
    ("const t = p ?? !found;", "!found", Some("never")),
    (
        "const t = k || (c ? h : `u ${k}`);",
        "`u ${k}`",
        Some("never"),
    ),
    (
        "const t = k || (c ? (c ? c : h) : `u ${k}`);",
        "`u ${k}`",
        Some("never"),
    ),
    // Where any boolean is of the operator's type, or only its truth is
    // used, it is not tested; nor beside a type with no function, where the
    // operator is.
    ("const t = c ? !found : s ? n > 2 : h;", "!found", None),
    ("if (!found && p) {}", "!found", None),
    ("const t = !found && n;", "!found", None),
    (
        "const t = c ? n : `u ${k as never}`;",
        "`u ${k as never}`",
        None,
    ),
];

/// A program with `statement`, of [`UNKNOWN_BOOLEANS`] or [`TESTED_APART`],
/// in a function whose `found` a closure sets.
fn unknown_booleans_source(statement: &str) -> String {
    format!(
        "type P = {{ h: () => string }};\nfunction pick(): P {{\n  return {{ h: () => \"\" }};\n}}\nfunction id<T>(x: T): T {{\n  return x;\n}}\nfunction f(xs: number[], n: number, c: boolean, s: string | null, u: unknown, h: () => string, p: P, ps: P[], o: {{ a?: number }}, q: {{ ok: true }}, y: true, ys: true[], rs: Record<string, true>, k: \"a\" | \"b\"): void {{\n  let found = false;\n  xs.forEach(() => {{ found = true; }});\n  {statement}\n}}\n"
    )
}

/// A type as text, a union's members in order.
fn shown(ty: &Type) -> String {
    match ty {
        Type::Union(members) => {
            let mut shown: Vec<String> = members.iter().map(ToString::to_string).collect();
            shown.sort();
            shown.join("|")
        }
        ty => ty.to_string(),
    }
}

/// The type of the operator `expression` of `source`, and the cast that
/// tests it, if one does.
fn operator_as_tested(typed_ast: &TypedAst, source: &str, expression: &str) -> String {
    let whole = last_span(source, expression);
    let operator = only(typed_ast, |expr| {
        let operator = matches!(
            expr.kind,
            TypedExprKind::Ternary { .. }
                | TypedExprKind::NullishCoalesce { .. }
                | TypedExprKind::Binary {
                    op: BinOp::And | BinOp::Or,
                    ..
                }
        );
        (expr.span == whole && operator).then_some(expr)
    });
    let cast = expressions(typed_ast)
        .into_iter()
        .find_map(|expr| match &expr.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } if std::ptr::eq(typed_ast.try_expr(*value).unwrap(), operator) => {
                let tested = match check.as_deref() {
                    None => ", untested".to_string(),
                    Some(Type::Boolean) => ", a boolean".to_string(),
                    Some(check) if check == target_ty => String::new(),
                    Some(check) => format!(", a {}", shown(check)),
                };
                Some(format!(" as {}{tested}", shown(target_ty)))
            }
            _ => None,
        });
    format!("{}{}", shown(&operator.ty), cast.unwrap_or_default())
}

#[test]
fn a_boolean_typescript_does_not_know_of_is_an_operators_value() {
    // `let found = false`, which a closure sets: TypeScript types `!found`
    // `true`. An operator that gives it is of a type with it: `unknown`,
    // where only its truth is used, else a cast tested at TypeScript's type,
    // but where that takes any boolean (`stale_reads`' `operator_value`).
    let mut wrong = Vec::new();
    for (statement, expression, held) in UNKNOWN_BOOLEANS {
        let source = unknown_booleans_source(statement);
        let typed_ast = lowered(&source);
        let found = operator_as_tested(&typed_ast, &source, expression);
        if found != held {
            wrong.push(format!("{statement} {expression}: {found}, not {held}"));
        }
        // A function hoisted above the local it reads has the operator of a
        // closure after that.
        if let Some(rest) = statement.strip_prefix("function g(): void ")
            && let Some((body, local)) = rest.split_once("} ")
        {
            let after = format!("{local} const g = () => {body}}};");
            let source = unknown_booleans_source(&after);
            let typed_ast = lowered(&source);
            let after = operator_as_tested(&typed_ast, &source, expression);
            if found != after {
                wrong.push(format!(
                    "{statement} {expression}: {found}, after it {after}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Uses of a `last` TypeScript types `false` past `if (last)`, as an
/// assertion hides that `ps[1]` may be missing, and its values with them; an
/// operator of each, its type, and what tests it.
const RULED_OUT: [(&str, &str, &str); 26] = [
    // Tested at the type its place takes, as nothing else tests a `never`.
    (
        "const t: number = last || n;",
        "last || n",
        "unknown as number",
    ),
    ("take(last ?? n);", "last ?? n", "unknown as number"),
    (
        "take(c ? last : last);",
        "c ? last : last",
        "unknown as number",
    ),
    ("take(last && last);", "last && last", "unknown as number"),
    ("take(last && n);", "last && n", "unknown as number"),
    ("hook(last || last);", "last || last", "unknown as never"),
    // A place that takes any value, or none that gives a type.
    ("any(last || last);", "last || last", "unknown"),
    ("const t = last || last;", "last || last", "unknown"),
    ("any(c ? last : n);", "c ? last : n", "unknown"),
    ("any((c ? last : n) || 9);", "c ? last : n", "unknown"),
    (
        "any((c ? last : n) || 9);",
        "(c ? last : n) || 9",
        "unknown",
    ),
    (
        "any((c ? last : p) ?? 9);",
        "(c ? last : p) ?? 9",
        "unknown",
    ),
    ("any((last || n)!);", "last || n", "unknown"),
    ("const t = (last || last)!;", "last || last", "unknown"),
    // At a place that takes no such value.
    (
        "let t; t = last || last;",
        "last || last",
        "unknown as never",
    ),
    ("xs[last || n] = 1;", "last || n", "unknown as never"),
    ("throw last || n;", "last || n", "unknown as never"),
    ("n += last || n;", "last || n", "unknown as never"),
    // An operator around it is tested itself.
    ("take((last || last) ?? last);", "last || last", "unknown"),
    (
        "take((last || last) ?? last);",
        "(last || last) ?? last",
        "unknown as number",
    ),
    ("take((last || last) ? n : 2);", "last || last", "unknown"),
    // Only its truth is used.
    ("if (last || last) {}", "last || last", "unknown"),
    // An assertion of it is checked.
    (
        "any((last || last) as string);",
        "last || last",
        "unknown as string",
    ),
    // An arithmetic or a relational operator takes no such value.
    (
        "any((last || last) * 2);",
        "last || last",
        "unknown as never",
    ),
    (
        "any((last || last) < 2);",
        "last || last",
        "unknown as never",
    ),
    (
        "any(2 - (last && last));",
        "last && last",
        "unknown as never",
    ),
];

/// Statements as those of [`RULED_OUT`], an operand or a value TypeScript rules
/// out in each, and what it is tested as by itself.
const RULED_OUT_APART: [(&str, &str, Option<&str>); 33] = [
    // In an operator of another type, tested at none of its own, so that the
    // other operand's missing value is followed.
    ("take(c ? last : n);", "last", Some("never")),
    ("const t = c ? last : n;", "last", Some("never")),
    ("const t = c ? last : p;", "last", Some("never")),
    ("const t = c ? last : () => 1;", "last", Some("never")),
    ("const t = n && last;", "last", Some("never")),
    (
        "const t = c ? (last || n) : n;",
        "(last || n)",
        Some("never"),
    ),
    // As a boolean, where the operator's type has one.
    ("const t = on || last;", "last", Some("boolean")),
    (
        "const t = c ? last : n > 2 ? on : n;",
        "last",
        Some("boolean"),
    ),
    // Where the place takes any value, or reads the value itself, it is not.
    ("any(c ? last : n);", "last", None),
    ("any(c ? last : () => 1);", "last", None),
    ("any(`${c ? last : n}`);", "last", None),
    ("any(typeof (c ? last : n));", "last", None),
    ("any(\"a\" + (c ? last : p));", "last", None),
    ("text += c ? last : p;", "last", None),
    ("any((c ? last : n) === n);", "last", None),
    // (An `undefined` is of one value to the back end.)
    ("any((c ? last : undefined) === n);", "last", Some("never")),
    ("if (c ? last : n) {}", "last", None),
    // A local by itself: a `throw`'s, and an optional parameter's.
    ("throw last;", "last", Some("never")),
    // (A `throw` of any value typed so; no other test of this one.)
    (
        "if (plain) { throw plain || 9; }",
        "plain || 9",
        Some("never"),
    ),
    // Under an assertion, but to a type of its own; one no cast tests.
    ("any(last as string);", "last as string", Some("string")),
    (
        "any(last as string | boolean);",
        "last as string | boolean",
        None,
    ),
    ("any(last as unknown);", "last as unknown", None),
    ("any(last as () => number);", "last", Some("never")),
    (
        "any(last as (() => number) | undefined);",
        "last",
        Some("undefined"),
    ),
    // (A missing element past a test of it is no boolean.)
    ("if (!first) { any(first as () => number); }", "first", None),
    // (A `satisfies` gives no place.)
    (
        "const t = (c ? last : n) satisfies unknown;",
        "last",
        Some("never"),
    ),
    ("\"abc\".slice(last);", "last", Some("number|undefined")),
    (
        "\"abc\".slice(last as never);",
        "last as never",
        Some("number|undefined"),
    ),
    ("\"abc\".slice(last!);", "last!", Some("number|undefined")),
    ("perhaps(last);", "last", Some("never")),
    ("take(last);", "last", None),
    ("any(last);", "last", None),
    ("any(first ?? \"abc\".slice(n));", "n", None),
];

/// Operators beside those of [`RULED_OUT`], in the same function, that are
/// TypeScript's: of a value that is no boolean, and of a local with no
/// assertion, which the back end follows.
const NOT_RULED_OUT: [(&str, &str, &str); 2] = [
    ("if (!first) { any(first || 5); }", "first || 5", "never"),
    ("if (plain) { any(plain && 5); }", "plain && 5", "never"),
];

#[test]
fn a_boolean_typescript_rules_out_is_taken_by_its_value() {
    let source = |statement: &str| {
        format!(
            "type P = {{ id: string }};\nfunction any(x: unknown): void {{}}\nfunction take(x: number): void {{}}\nfunction hook(x: () => string): void {{}}\nfunction perhaps(x?: () => string): void {{}}\nfunction f(ps: P[], p: P, n: number, c: boolean, on: boolean, xs: number[], text: string): void {{\n  const first = ps[0];\n  const plain = ps[0] && !ps[1];\n  const last = (ps[0] as {{ id: string }}) && !ps[1];\n  if (last) {{\n    {statement}\n  }}\n}}\n"
        )
    };
    let mut wrong = Vec::new();
    for (statement, expression, tested) in RULED_OUT.into_iter().chain(NOT_RULED_OUT) {
        let source = source(statement);
        let typed_ast = lowered(&source);
        let found = operator_as_tested(&typed_ast, &source, expression);
        if found != tested {
            wrong.push(format!("{statement} {expression}: {found}, not {tested}"));
        }
    }
    for (statement, operand, tested) in RULED_OUT_APART {
        let source = source(statement);
        let typed_ast = lowered(&source);
        let whole = last_span(&source, operand);
        let casts: Vec<String> = expressions(&typed_ast)
            .into_iter()
            .filter(|expr| expr.span == whole)
            .filter_map(|expr| match &expr.kind {
                TypedExprKind::Cast {
                    check: Some(check), ..
                } => Some(shown(check)),
                _ => None,
            })
            .collect();
        if casts != tested.into_iter().collect::<Vec<_>>() {
            wrong.push(format!("{statement} {operand}: {casts:?}, not {tested:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_local_a_closure_reads_has_one_tree_wherever_the_closure_is_written() {
    // A closure written before the local is lowered first, and asks what the
    // local's value may be before its initializer is lowered: the operands
    // tested by themselves are foreseen, and no answer from before them is kept.
    let initializers = [
        "(c ? \"yes\" : (ps[1] && last)) || 5",
        "(c ? \"yes\" : (last && ps[0])) || 5",
        "(c ? false : (ps[1] && last)) && 5",
        "(c ? !ps[1] : (ps[1] && last)) || 5",
        "(c ? !ps[1] : (ps[1] && last)) ?? 5",
        "(c ? !ps[1] : (last && ps[1] && p)) && 5",
        "(c ? on : (last || 5))",
        "(c ? () => 1 : !found)",
        "c || (ps[1] && last) || 5",
        // With no assertion, and of a local of another local.
        "c ? !found : ps[1]",
        "ps[0] && !ps[1]",
        "c && plain",
        "plain ? plain : ps[1]",
        "ps[1] ?? plain",
    ];
    let mut wrong = Vec::new();
    for initializer in initializers {
        for closure in [
            "const g = () => typeof (v || 1);",
            "function g(): string { return typeof (v || 1); }",
            "const g = () => typeof (v ?? 1);",
        ] {
            let local = format!("const v = {initializer};");
            let [before, after] = [[closure, &local], [&local, closure]].map(|statements| {
                let source = format!(
                    "type P = {{ id: string }};\nfunction f(ps: P[], p: P, c: boolean, on: boolean): string {{\n  let found = false;\n  ps.forEach(() => {{ found = true; }});\n  const last = (ps[0] as {{ id: string }}) && !ps[1];\n  const plain = ps[0] && !ps[1];\n  if (last) {{\n    {}\n    {}\n    return g();\n  }}\n  return \"\";\n}}\n",
                    statements[0], statements[1]
                );
                let typed_ast = lowered(&source);
                let starts = [last_span(&source, &local), last_span(&source, closure)];
                let mut trees = [Vec::new(), Vec::new()];
                for expr in expressions(&typed_ast) {
                    for (tree, whole) in trees.iter_mut().zip(starts) {
                        if whole.start <= expr.span.start && expr.span.end <= whole.end {
                            let form = format!("{:?}", expr.kind);
                            let form = form.split([' ', '(']).next().unwrap().to_string();
                            let start = expr.span.start - whole.start;
                            tree.push(format!("{start} {form} {}", shown(&expr.ty)));
                        }
                    }
                }
                for tree in &mut trees {
                    tree.sort();
                }
                trees
            });
            if before != after {
                wrong.push(format!(
                    "{closure} {initializer}: {before:#?}, not {after:#?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_boolean_kept_in_place_of_a_function_is_tested_by_itself() {
    // The back end tests no function type, so a cast of the operator to
    // one would take a `false` for it, which is then always truthy.
    for (statement, operand, tested) in TESTED_APART {
        let source = unknown_booleans_source(statement);
        let typed_ast = lowered(&source);
        let whole = last_span(&source, operand);
        let casts: Vec<String> = expressions(&typed_ast)
            .into_iter()
            .filter(|expr| expr.span == whole)
            .filter_map(|expr| match &expr.kind {
                TypedExprKind::Cast {
                    target_ty,
                    check: Some(check),
                    ..
                } => {
                    assert_eq!(check.as_ref(), target_ty, "{statement}");
                    Some(target_ty.to_string())
                }
                _ => None,
            })
            .collect();
        let tested: Vec<&str> = tested.into_iter().collect();
        assert_eq!(casts, tested, "{statement}");
        // (The operator takes what is tested.)
        let taken = expressions(&typed_ast)
            .into_iter()
            .filter_map(|expr| match &expr.kind {
                TypedExprKind::Ternary {
                    then_: a, else_: b, ..
                }
                | TypedExprKind::NullishCoalesce { lhs: a, rhs: b }
                | TypedExprKind::Binary {
                    op: BinOp::And | BinOp::Or,
                    lhs: a,
                    rhs: b,
                } => Some([*a, *b]),
                _ => None,
            })
            .flatten()
            .map(|operand| typed_ast.try_expr(operand).unwrap())
            .filter(|operand| operand.span == whole)
            .any(|operand| matches!(operand.kind, TypedExprKind::Cast { check: Some(_), .. }));
        assert_eq!(taken, !tested.is_empty(), "{statement}");
    }
}

#[test]
fn an_error_beside_a_boolean_typescript_does_not_know_of_is_reported_alone() {
    // The placeholder of an operand with an error is of no type, so the
    // operator that takes it is of none: no cast of it is written.
    let diagnostics = typecheck_checked(
        "function f(s: string, xs: number[]): void {\n  let found = false;\n  const on = true;\n  xs.forEach(() => { found = true; });\n  const m = !found && (s === on);\n}\n",
        FileId(0),
    )
    .unwrap();
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
}
