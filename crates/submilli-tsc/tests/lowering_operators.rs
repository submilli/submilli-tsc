//! Operators and literal forms, through the API (INT-020, D-274):
//! templates and `+` with strings (a concatenation whose operands that are
//! no strings are converted by `IntrinsicCall(ToString)`), the compound
//! assignments of a local or a global, prefix and postfix updates of one
//! (`PostfixUnary`, `postfix_operand_types`), an assignment to one as a
//! value (`Sequence`), the comma and `void` (`EffectThen`), `typeof x` as a
//! value, bigint and regular-expression literals, the operators on
//! bigints and `BigInt.fromString`. The parity crate runs such trees
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/303_*.ts` and on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    Intrinsic, PostfixTarget, TypedExpr, TypedExprKind, TypedStmtKind, TypeofTagKind,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{BinOp, ExprId, FileId, PostfixOp, StmtId, Type, TypedAst, UnOp};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

fn statements(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect()
}

/// The arguments of the `ToString` conversions of the tree, each its
/// kind's name.
fn converted(typed_ast: &TypedAst) -> Vec<Type> {
    expressions(typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::ToString,
                args,
            } => {
                assert_eq!(e.ty, Type::String);
                Some(expr(typed_ast, args[0]).ty.clone())
            }
            _ => None,
        })
        .collect()
}

/// The union of the primitives.
fn primitives() -> Type {
    Type::union(vec![
        Type::String,
        Type::Number,
        Type::Boolean,
        Type::BigInt,
        Type::Null,
        Type::Undefined,
    ])
}

/// The binaries of `op` in the tree, with their types.
fn binaries(typed_ast: &TypedAst, op: BinOp) -> Vec<Type> {
    expressions(typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Binary { op: found, .. } if *found == op => Some(e.ty.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_template_concatenates_its_parts_and_converts_what_is_no_string() {
    let typed_ast = lowered(
        "function f(n: number, s: string, b: boolean): string { return `a${n}b${s}${b}`; }",
    );
    assert_eq!(converted(&typed_ast), vec![Type::Number, Type::Boolean]);
    let adds = binaries(&typed_ast, BinOp::Add);
    assert!(
        !adds.is_empty() && adds.iter().all(|ty| *ty == Type::String),
        "{adds:?}"
    );
    let texts: Vec<String> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::String(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn a_template_of_one_substitution_is_a_string() {
    let typed_ast = lowered("function f(s: string): string { return `${s}`; }");
    // `"" + s`: the template's value is a string whatever its part.
    assert_eq!(binaries(&typed_ast, BinOp::Add), vec![Type::String]);
    assert!(converted(&typed_ast).is_empty());
}

#[test]
fn a_template_without_substitutions_is_its_text() {
    let typed_ast = lowered("function f(): string { return `x\\ty`; }");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| e.kind == TypedExprKind::String("x\ty".to_string()))
    );
}

#[test]
fn plus_with_a_string_converts_the_other_operand() {
    let typed_ast = lowered(
        "function f(n: number, s: string, u: string | undefined): string { return n + s + u; }",
    );
    // (Each held to the primitives first: JavaScript's `+` converts an
    // object by its `valueOf`, `stale_reads`.)
    assert_eq!(converted(&typed_ast), vec![primitives(), primitives()]);
    // An operand that is a primitive whatever its operands hold is not.
    let typed_ast = lowered(
        "function f(n: number, s: string): string { return s + 1 + -n + n * 2 + (n < 1) + null; }",
    );
    assert_eq!(
        converted(&typed_ast),
        vec![
            Type::NumberLiteral(LiteralF64(1.0)),
            Type::Number,
            Type::Number,
            Type::Boolean,
            Type::Null
        ]
    );
    // One that may find no value is held to its own type (row
    // `missing-value`), and what a template joins is a string already.
    let typed_ast = lowered("function f(xs: number[]): string { return \"a\" + xs[0]; }");
    assert_eq!(converted(&typed_ast), vec![Type::Number]);
    let typed_ast = lowered("function f(n: number, s: string): string { return `${n + s}`; }");
    assert_eq!(converted(&typed_ast), vec![primitives()]);
    assert_eq!(
        binaries(&typed_ast, BinOp::Add),
        vec![Type::String, Type::String]
    );
}

#[test]
fn plus_leaves_an_operand_that_may_hold_an_object_to_the_addition() {
    // JavaScript converts it by ToPrimitive, which runs an own `valueOf`
    // (D-275): no ToString in the tree, for an object, an array,
    // `unknown`, an unconstrained type parameter and `+=`; a template
    // converts by ToString.
    let typed_ast = lowered(
        "interface V { valueOf(): number; }\nfunction f<T>(v: V, xs: number[], u: unknown, t: T): string { let s = \"a\"; s += v; return s + xs + u + t + `${v}`; }",
    );
    assert_eq!(
        converted(&typed_ast),
        [Type::InterfaceRef {
            mangled: submilli_front_end::mangle::package_symbol("main", "V"),
            package: submilli_front_end::Package("main".to_string()),
            name: "V".to_string(),
            args: Vec::new(),
        }]
    );
    // A type parameter whose constraint is a primitive is converted.
    let typed_ast = lowered("function f<T extends number>(t: T): string { return \"a\" + t; }");
    assert_eq!(converted(&typed_ast), [primitives()]);
}

#[test]
fn plus_leaves_a_void_operand_to_the_addition() {
    // A function that returns an object is a value of `() => void`, so a
    // `void` value may be an object (review round 2): no ToString.
    let typed_ast = lowered(
        "function f(g: () => void): string { let s = \"a\"; s += g(); return \"b\" + g() + s; }",
    );
    assert!(converted(&typed_ast).is_empty());
}

#[test]
fn a_members_logical_assignment_whose_value_typescript_leaves_out_is_kept() {
    // `o.a &&= …` of an `o.a` never truthy by its type, `o.b ??= …` of one
    // never nullish: JavaScript's test and write, as a statement and as a
    // value, for a value whose narrowing no longer holds (D-1021).
    let typed_ast = lowered(
        "function f(): number { const o: { a: false; b: number } = { a: false, b: 1 }; o.a &&= false; o.b ??= 2; const v = (o.a &&= false); const w = (o.b ??= 3); return w + (v ? 1 : 0); }",
    );
    let written = |field: &str| {
        statements(&typed_ast)
            .iter()
            .filter(|s| matches!(s, TypedStmtKind::AssignField { name, .. } if name.name == field))
            .count()
    };
    assert_eq!((written("a"), written("b")), (2, 2));
}

#[test]
fn plus_of_two_strings_converts_nothing() {
    let typed_ast = lowered("function f(s: string, t: \"a\"): string { return s + t; }");
    assert!(converted(&typed_ast).is_empty());
}

#[test]
fn a_compound_assignment_of_a_local_reads_and_writes_it() {
    let typed_ast = lowered(
        "function f(): number { let x = 1; x += 2; x -= 1; x *= 3; x /= 2; x **= 2; \
         x <<= 1; x >>= 1; x >>>= 0; x &= 7; x |= 8; x ^= 1; return x; }",
    );
    let assigned = statements(&typed_ast)
        .iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignLocal { .. }))
        .count();
    assert_eq!(assigned, 11);
    for op in [BinOp::Add, BinOp::Pow, BinOp::UnsignedShr, BinOp::BitXor] {
        assert_eq!(binaries(&typed_ast, op), vec![Type::Number], "{op:?}");
    }
}

#[test]
fn a_compound_assignment_of_a_global_string_converts_its_value() {
    let typed_ast = lowered("let s = \"a\"; function f(n: number): void { s += n; }");
    assert_eq!(converted(&typed_ast), vec![primitives()]);
    assert!(
        statements(&typed_ast)
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignGlobal { .. }))
    );
}

#[test]
fn a_logical_assignment_is_its_operator_on_the_read() {
    let typed_ast = lowered(
        "function f(a: number | undefined, b: string, c: boolean): void { \
         a ??= 1; b ||= \"x\"; c &&= false; }",
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NullishCoalesce { .. }))
    );
    assert_eq!(binaries(&typed_ast, BinOp::Or).len(), 1);
    assert_eq!(binaries(&typed_ast, BinOp::And).len(), 1);
}

#[test]
fn a_postfix_update_of_a_local_is_postfix_unary() {
    let typed_ast =
        lowered("function f(): number { let x = 1; x++; const y = x--; return x + y; }");
    let updates: Vec<PostfixOp> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::PostfixUnary {
                op,
                target: PostfixTarget::Local { target_ty, .. },
            } => {
                assert_eq!(*target_ty, Type::Number);
                assert_eq!(e.ty, Type::Number);
                Some(*op)
            }
            _ => None,
        })
        .collect();
    assert_eq!(updates, vec![PostfixOp::Inc, PostfixOp::Dec]);
    assert_eq!(typed_ast.postfix_operand_types.len(), 2);
}

#[test]
fn a_postfix_update_of_a_global_is_postfix_unary() {
    let typed_ast = lowered("let n = 0; function f(): number { return n++; }");
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        e.kind,
        TypedExprKind::PostfixUnary {
            op: PostfixOp::Inc,
            target: PostfixTarget::Global { .. }
        }
    )));
}

#[test]
fn a_prefix_update_is_an_assignment() {
    let typed_ast = lowered("function f(): number { let x = 1; ++x; const y = --x; return y; }");
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::PostfixUnary { .. }))
    );
    assert_eq!(binaries(&typed_ast, BinOp::Add), vec![Type::Number]);
    assert_eq!(binaries(&typed_ast, BinOp::Sub), vec![Type::Number]);
    // The value of `--x` is held, written and read back.
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Sequence { .. }))
    );
}

#[test]
fn an_update_of_a_bigint_adds_a_bigint_one() {
    let typed_ast = lowered("function f(): bigint { let x = 1n; ++x; x++; return x; }");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| e.kind == TypedExprKind::BigInt("1".to_string()))
    );
}

#[test]
fn an_assignment_as_a_value_holds_the_value() {
    let typed_ast = lowered(
        "let g = 0; function f(): number { let x = 1; const y = (x = 3); return y + (g = 4); }",
    );
    let sequences: Vec<&TypedExpr> = expressions(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::Sequence { .. }))
        .collect();
    assert_eq!(sequences.len(), 2);
    for sequence in sequences {
        let TypedExprKind::Sequence { stmts, result } = &sequence.kind else {
            unreachable!()
        };
        assert_eq!(stmts.len(), 2);
        assert!(matches!(
            expr(&typed_ast, *result).kind,
            TypedExprKind::LocalRef { .. }
        ));
    }
}

#[test]
fn the_comma_evaluates_its_left_operand_for_its_effect() {
    let typed_ast =
        lowered("function g(): number { return 1; } function f(): number { return (g(), 2); }");
    let effect = expressions(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::EffectThen { .. }))
        .expect("an effect");
    assert_eq!(
        effect.ty,
        Type::NumberLiteral(submilli_front_end::types::LiteralF64(2.0))
    );
}

#[test]
fn void_is_undefined_after_its_operand() {
    let typed_ast =
        lowered("function g(): number { return 1; } function f(): undefined { return void g(); }");
    let effect = expressions(&typed_ast)
        .into_iter()
        .find(|e| matches!(e.kind, TypedExprKind::EffectThen { .. }))
        .expect("an effect");
    assert_eq!(effect.ty, Type::Undefined);
}

#[test]
fn typeof_as_a_value_tests_the_held_operand() {
    let typed_ast = lowered("function f(x: number | string): string { return typeof x; }");
    let tags: Vec<TypeofTagKind> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::TypeofTag { tag, .. } => Some(*tag),
            _ => None,
        })
        .collect();
    assert_eq!(tags.len(), 6, "{tags:?}");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Sequence { .. }))
    );
}

#[test]
fn a_bigint_literal_is_its_decimal_digits() {
    let typed_ast = lowered(
        "function f(): bigint { const a = 0x10n; const b = -3n; return a * b + 12345678901234567890n; }",
    );
    let digits: Vec<String> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::BigInt(digits) => Some(digits.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(digits, vec!["16", "3", "12345678901234567890"]);
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Unary { op: UnOp::Neg, .. }))
    );
    assert_eq!(binaries(&typed_ast, BinOp::Mul), vec![Type::BigInt]);
}

#[test]
fn bigints_compare() {
    let typed_ast = lowered("function f(a: bigint, b: bigint): boolean { return a < b; }");
    assert_eq!(binaries(&typed_ast, BinOp::Lt), vec![Type::Boolean]);
}

#[test]
fn a_regular_expression_literal_is_its_source_and_flags() {
    let typed_ast = lowered("function f(s: string): boolean { return /a+\\/b/gi.test(s); }");
    assert!(expressions(&typed_ast).iter().any(|e| e.kind
        == TypedExprKind::Regex {
            source: "a+\\/b".to_string(),
            flags: "gi".to_string(),
        }));
}

#[test]
fn big_int_from_string_is_the_intrinsic() {
    let typed_ast = lowered("function f(): bigint { return BigInt.fromString(\"12\"); }");
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::BigIntFromString,
            args,
        } if args.len() == 1
    )));
}

#[test]
fn unary_plus_converts_a_number_or_a_string() {
    // (`+` of another value, `+b` of a boolean, is row `unary-numeric`'s
    // error since PRF-003.)
    let typed_ast = lowered("function f(s: string, n: number): number { return +s + +n; }");
    let pluses = expressions(&typed_ast)
        .iter()
        .filter(|e| matches!(e.kind, TypedExprKind::Unary { op: UnOp::Pos, .. }))
        .count();
    assert_eq!(pluses, 2);
}

// (A member's writes and an update of a `number | bigint` lower since
// INT-034: `lowering_member_writes.rs`.)

#[test]
fn a_logical_assignment_whose_value_typescript_leaves_out_is_kept() {
    // An object is never falsy to TypeScript; the variable's value may be
    // one whose narrowing no longer held (D-1021): `o ||= …` is
    // JavaScript's.
    let typed_ast = lowered(
        "function f(): number { let o = { k: 1 }; o ||= { k: 2 }; const p = (o ||= { k: 3 }); return o.k + p.k; }",
    );
    let written = statements(&typed_ast)
        .iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignLocal { .. }))
        .count();
    assert_eq!(written, 2);
    assert_eq!(binaries(&typed_ast, BinOp::Or).len(), 2);
}

#[test]
fn a_bigint_zero_is_its_digit() {
    // The checker keeps `0n`'s value as no digits; the contract's is `0`.
    let typed_ast = lowered("function f(): bigint { return 0n + 0x0n + 0b0n; }");
    let digits: Vec<&TypedExprKind> = expressions(&typed_ast)
        .iter()
        .map(|e| &e.kind)
        .filter(|kind| matches!(kind, TypedExprKind::BigInt(_)))
        .collect();
    assert_eq!(digits, vec![&TypedExprKind::BigInt("0".to_string()); 3]);
}

/// Lowers `source` within the time bound of a large input (a debug build
/// runs about thirty times slower, I-166).
fn lowered_in_time(source: &str) -> TypedAst {
    let start = std::time::Instant::now();
    let typed_ast = lowered(source);
    let elapsed = start.elapsed();
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(
        elapsed < std::time::Duration::from_secs(bound),
        "{elapsed:?}"
    );
    typed_ast
}

#[test]
fn a_template_of_many_parts_is_linear_and_shallow() {
    // 20,000 substitutions: one conversion each, concatenated in a
    // balanced tree, far below the tree's height limit.
    let parts = "${n}-".repeat(20_000);
    let typed_ast = lowered_in_time(&format!(
        "function f(n: number): string {{ return `{parts}`; }}"
    ));
    assert_eq!(converted(&typed_ast).len(), 20_000);
}

#[test]
fn many_writes_of_names_are_linear() {
    // 20,000 compound assignments, updates and assignments used as values,
    // in 4,000 functions (one function that large is past the pin's own
    // limit of its flow analysis, TS2563).
    let mut functions = String::new();
    for i in 0..4_000 {
        let _ = writeln!(
            functions,
            "function f{i}(): number {{ let x = 0; let y = 0; let s = \"\"; \
             x += 1; x++; ++x; y = (x = 2); s += x; return x + y + s.length; }}"
        );
    }
    lowered_in_time(&functions);
}

#[test]
fn plus_beside_a_read_of_never_is_its_operator() {
    // The differential fuzz's program (operators profile, seed 0x309):
    // inside the unfinished analysis of the inner loop the pin reads `y!`
    // as its silent `never`, and types `y! + ">"` `never`
    // (`checkBinaryLikeExpression`), so no concatenation's `string`. In
    // `submilli` mode the read has the finished analysis's type (row
    // `loop-incomplete-narrowing`, O-130, PRF-026), `never` too, as no
    // value reaches the loops (every turn that reaches `if (y)` holds
    // `true` and continues), but not the silent one: TypeScript types `+`
    // of it and a string as a `string`, and the operator is the
    // concatenation, of the checker's type.
    let typed_ast = lowered(
        "enum E {\n  A = 1,\n  B,\n}\nfunction keep<T>(v: T): T {\n  return v;\n}\nfunction f(a: boolean | null, b: number, c: 0 | 1): string {\n  let acc = \"\";\n  let x: number | boolean = 1;\n  let y: number | boolean = true;\n  let i0 = 0;\n  while (i0 < 2) {\n    i0++;\n    y ||= y;\n    if (y) {\n      if (y) {\n        continue;\n      }\n      acc = acc.concat(String((x = keep(x))), \",\");\n      if (typeof y === \"number\") {\n        acc = acc.concat(String(y + 1), \",\");\n      }\n    } else {\n      if ((y ?? false)) {\n        y = y;\n      }\n      if (typeof x === \"number\") {\n        acc = acc.concat(String(x + 1), \",\");\n      }\n      let i1 = 0;\n      while (i1 < 2) {\n        i1 = i1 + 1;\n        x = keep((x || true));\n        acc = acc.concat(String(((b === 0 ? x : x) || (y ? y : a))), \",\");\n        if (b !== 5) {\n          x = (x ? y : false);\n        }\n      }\n    }\n    let i2 = 0;\n    while (i2 < 2) {\n      i2++;\n      let i3 = 0;\n      while (i3 < 2) {\n        i3 = i3 + 1;\n        x ||= x;\n        acc = acc.concat(String((y! + \">\")), \",\");\n      }\n    }\n  }\n  acc = acc.concat(String(y), \",\");\n  if (!(!c)) {\n    x &&= (y ?? 1);\n  }\n  return acc;\n}\nfunction main(): string {\n  return f(false, 0, 0).concat(\"|\", f(true, -3, 1), \"|\", f(false, 5, 1));\n}\n",
    );
    let adds = binaries(&typed_ast, BinOp::Add);
    assert!(adds.contains(&Type::String), "{adds:?}");
    assert!(!adds.contains(&Type::Never), "{adds:?}");
}

#[test]
fn a_compound_assignment_to_a_target_of_never_is_an_error() {
    // The same program with `y += ">"` where it read `y! + ">"`: the pin
    // reads the target as its silent `never` there and types the compound
    // assignment `never`, which writes the operator's value as `+` does.
    // In `submilli` mode the target has the finished analysis's type (row
    // `loop-incomplete-narrowing`, O-130, PRF-026), the plain `never`: no
    // value reaches the loops, and a compound assignment leaves its target
    // the type it had (`getTypeAtFlowAssignment`), so the loops' turns add
    // nothing. The `string` the assignment writes to a target of `never`
    // is TS2322, at a place no value reaches, as TypeScript reports it
    // with no loop (`let y: number | boolean | string = true; if (!y) {
    // y += ">"; }`), like the TS2339 and TS2349 that D-234 accepts at such
    // places.
    let source = "enum E {\n  A = 1,\n  B,\n}\nfunction keep<T>(v: T): T {\n  return v;\n}\nfunction f(a: boolean | null, b: number, c: 0 | 1): string {\n  let acc = \"\";\n  let x: number | boolean = 1;\n  let y: number | boolean | string = true;\n  let i0 = 0;\n  while (i0 < 2) {\n    i0++;\n    y ||= y;\n    if (y) {\n      if (y) {\n        continue;\n      }\n      acc = acc.concat(String((x = keep(x))), \",\");\n      if (typeof y === \"number\") {\n        acc = acc.concat(String(y + 1), \",\");\n      }\n    } else {\n      if ((y ?? false)) {\n        y = y;\n      }\n      if (typeof x === \"number\") {\n        acc = acc.concat(String(x + 1), \",\");\n      }\n      let i1 = 0;\n      while (i1 < 2) {\n        i1 = i1 + 1;\n        x = keep((x || true));\n        acc = acc.concat(String(((b === 0 ? x : x) || (y ? y : a))), \",\");\n        if (b !== 5) {\n          x = (x ? y : false);\n        }\n      }\n    }\n    let i2 = 0;\n    while (i2 < 2) {\n      i2++;\n      let i3 = 0;\n      while (i3 < 2) {\n        i3 = i3 + 1;\n        x ||= x;\n        y += \">\";\n        acc = acc.concat(String(y), \",\");\n      }\n    }\n  }\n  acc = acc.concat(String(y), \",\");\n  if (!(!c)) {\n    x &&= (y ?? 1);\n  }\n  return acc;\n}\nfunction main(): string {\n  return f(false, 0, 0).concat(\"|\", f(true, -3, 1), \"|\", f(false, 5, 1));\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "Type 'string' is not assignable to type 'never'."
    );
    let target = u32::try_from(source.find("y += \">\"").unwrap()).unwrap();
    assert_eq!(
        (diagnostics[0].span.start, diagnostics[0].span.end),
        (target, target + 1)
    );
}
