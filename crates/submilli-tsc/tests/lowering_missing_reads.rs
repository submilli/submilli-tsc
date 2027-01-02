//! Row `missing-value` (INT-010, D-098, D-126): an element or a key read
//! that may find no value, typed `T`, is retyped `T | undefined` where it
//! reaches a check or a place whose type names `undefined`
//! (`widened_missing_reads`, with its written type); an unannotated
//! function-local `let` or `const` no closure captures holds such a read
//! (`maybe_missing_locals`, `widened_bindings`, its storage `T | undefined`);
//! a generic read whose base constraint holds `undefined` reads `undefined`
//! for a missing key (`missing_reads_undefined`); any other such read is
//! left to throw. The parity crate runs these forms through upstream's back
//! end (`tests/lowering/945_*.ts` to `959_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::time_limits::time_limit;
use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Span, StmtId, Type, TypedAst};

const FILE: FileId = FileId(3);

fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The message's end of row `generic-limits`' error at a tuple's key that
/// is no numeric literal (STC0077, PRF-021, D-935).
const TUPLE_KEY: &str = "this language profile reads a tuple's element only by a numeric literal.";

/// The typed AST of `source`, which indexes a tuple by a key that is no
/// numeric literal at each of `keys` (row `generic-limits`' error,
/// STC0077, PRF-021, D-935) and must lower with no other diagnostic
/// (D-235).
fn lowered_indexing_tuples(source: &str, keys: &[&str]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let (tuple_keys, others): (Vec<_>, Vec<_>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(TUPLE_KEY));
    let at: Vec<String> = tuple_keys
        .iter()
        .map(|diagnostic| text(source, diagnostic.span))
        .collect();
    assert_eq!(at, keys, "{source}");
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

fn text(source: &str, span: Span) -> String {
    let (start, end) = (
        usize::try_from(span.start).unwrap(),
        usize::try_from(span.end).unwrap(),
    );
    source[start..end].to_string()
}

/// The widened reads: each one's text, its written type and its type.
fn widened(typed_ast: &TypedAst, source: &str) -> Vec<(String, String, String)> {
    typed_ast
        .widened_missing_reads
        .iter()
        .map(|(id, written)| {
            let expr = typed_ast.try_expr(*id).unwrap();
            (
                text(source, expr.span),
                written.to_string(),
                expr.ty.to_string(),
            )
        })
        .collect()
}

/// The texts of the widened reads.
fn widened_texts(source: &str) -> Vec<String> {
    let typed_ast = lowered(source);
    let mut texts: Vec<String> = widened(&typed_ast, source)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect();
    texts.dedup();
    texts
}

/// The locals that hold a read: each one's name, message and flag.
fn held(typed_ast: &TypedAst, source: &str) -> Vec<(String, String, bool)> {
    typed_ast
        .maybe_missing_locals
        .iter()
        .map(|(span, local)| {
            (
                text(source, *span),
                local.message.clone(),
                local.has_present_flag,
            )
        })
        .collect()
}

fn held_names(source: &str) -> Vec<String> {
    held(&lowered(source), source)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect()
}

/// The texts of the generic reads that read `undefined` for a missing key.
fn undefined_reads(source: &str) -> Vec<String> {
    let typed_ast = lowered(source);
    typed_ast
        .missing_reads_undefined
        .iter()
        .map(|id| text(source, typed_ast.try_expr(*id).unwrap().span))
        .collect()
}

/// Every expression of the tree: its text and its kind's name.
fn kinds(typed_ast: &TypedAst, source: &str) -> Vec<(String, String)> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            let expr = typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap();
            let kind = format!("{:?}", expr.kind);
            let name = kind
                .split(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or_default()
                .to_string();
            (text(source, expr.span), name)
        })
        .collect()
}

/// The declared types of the `let`s and `const`s named `name`.
fn declared(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Let { name: n, ty, .. }
                | TypedStmtKind::Const { name: n, ty, .. }
                    if n.name == name =>
                {
                    Some(ty.to_string())
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_read_at_a_check_is_widened_with_its_written_type() {
    let source = "function f(xs: number[]): number { return xs[5] ?? 3; }";
    let typed_ast = lowered(source);
    assert_eq!(
        widened(&typed_ast, source),
        [(
            "xs[5]".to_string(),
            "number".to_string(),
            "number | undefined".to_string()
        )]
    );
}

#[test]
fn each_check_widens_its_read_and_a_value_elsewhere_does_not() {
    for (source, expected) in [
        (
            "function f(r: Record<string, number>, k: string): boolean { return r[k] === undefined; }",
            vec!["r[k]"],
        ),
        (
            "function f(r: Record<string, number>, k: string): boolean { return undefined !== r[k]; }",
            vec!["r[k]"],
        ),
        (
            "function f(xs: string[]): string { return xs[1] || \"d\"; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): boolean { return !xs[1]; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): boolean { return typeof xs[1] === \"string\"; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): number { if (xs[1]) { return 1; } return 2; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): number { while (xs[1]) { return 1; } return 2; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): number { do { return 1; } while (xs[1]); }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): number { for (; xs[1]; ) { return 1; } return 2; }",
            vec!["xs[1]"],
        ),
        (
            "function f(xs: string[]): number { return xs[1] ? 1 : 2; }",
            vec!["xs[1]"],
        ),
        // `&&` and `||` inside a test.
        (
            "function f(xs: string[]): number { return xs[1] && xs[2] ? 1 : 2; }",
            vec!["xs[1]", "xs[2]", "xs[1] && xs[2]"],
        ),
        // A read that is no check's: left to throw.
        ("function f(xs: number[]): number { return xs[5]; }", vec![]),
        (
            "function f(xs: number[]): number { return xs[5] + 1; }",
            vec![],
        ),
        (
            "function f(xs: string[]): string { return xs[1] && xs[2]; }",
            vec![],
        ),
        // A read TypeScript resolves to a declared member is none.
        (
            "function f(o: { a: number }): number { return o.a ?? 3; }",
            vec![],
        ),
        (
            "function f(t: [number, string]): number { return t[0] ?? 3; }",
            vec![],
        ),
        // A `Uint8Array`'s element by a key TypeScript reads through its
        // index signature, a string's, a match group's (a tuple's after the
        // loop).
        (
            "function f(b: Uint8Array, i: number): boolean { return b[i] === undefined; }",
            vec!["b[i]"],
        ),
        (
            "function f(s: string, i: number): boolean { return s[i] === undefined; }",
            vec!["s[i]"],
        ),
        (
            "function f(m: RegExpExecArray): boolean { return m[1] === undefined; }",
            vec!["m[1]"],
        ),
        (
            "function f(m: RegExpExecArray): boolean { return m[0] === undefined; }",
            vec![],
        ),
    ] {
        let mut found = widened_texts(source);
        let mut expected: Vec<String> = expected.into_iter().map(String::from).collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "{source}");
    }
    // A tuple's element by a key TypeScript reads through its index
    // signature. (PRF-021, D-935: the key `i` is no numeric literal, row
    // `generic-limits`' error; the read is widened as before.)
    let source =
        "function f(t: [number, number], i: number): boolean { return t[i] === undefined; }";
    let typed_ast = lowered_indexing_tuples(source, &["i"]);
    let found: Vec<String> = widened(&typed_ast, source)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect();
    assert_eq!(found, ["t[i]"], "{source}");
}

#[test]
fn a_switch_widens_its_discriminant_unless_it_is_exhaustive() {
    let open =
        "function f(xs: string[]): number { switch (xs[1]) { case \"a\": return 1; } return 2; }";
    assert_eq!(widened_texts(open), ["xs[1]"]);
    let exhaustive = "type K = \"a\" | \"b\";\n\
        function f(xs: K[]): number { switch (xs[1]) { case \"a\": return 1; case \"b\": return 2; } }";
    assert_eq!(widened_texts(exhaustive), Vec::<String>::new());
}

#[test]
fn a_local_that_may_be_the_other_boolean_is_one_with_undefined() {
    // `!on` is `true` or `false`, whatever TypeScript narrowed `on` to; a
    // written `false` is itself. The `switch` states the local's own type.
    let program = |operand: &str, cases: &str| {
        format!(
            "function f(ps: {{ id: string }}[], j: {{ on: boolean }}): number {{\n  if (!j.on) {{\n    return 0;\n  }}\n  const v = ps[0] && {operand};\n  switch (v) {{ {cases} }}\n  return 3;\n}}"
        )
    };
    for (operand, cases, local, unmatched) in [
        (
            "!j.on",
            "case false: return 1; default: ",
            "boolean | undefined",
            None,
        ),
        (
            "false",
            "case false: return 1; default: ",
            "false | undefined",
            None,
        ),
        (
            "!j.on",
            "case undefined: return 1;",
            "boolean | undefined",
            Some("boolean"),
        ),
        (
            "false",
            "case undefined: return 1;",
            "false | undefined",
            Some("false"),
        ),
    ] {
        let source = program(operand, cases);
        let typed_ast = lowered(&source);
        assert_eq!(declared(&typed_ast, "v"), [local], "{source}");
        let switches: Vec<(String, Option<String>)> = (0..typed_ast.stmts_len())
            .map(|index| StmtId(u32::try_from(index).unwrap()))
            .filter_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
                TypedStmtKind::Switch {
                    discriminant_ty,
                    unmatched,
                    ..
                } => Some((
                    discriminant_ty.to_string(),
                    unmatched
                        .as_ref()
                        .map(|cases| cases.discriminant_ty.to_string()),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            switches,
            [(local.to_string(), unmatched.map(str::to_string))],
            "{source}"
        );
    }
}

#[test]
fn an_assignments_held_value_that_may_be_the_other_boolean_is_a_boolean() {
    // The value held for the store and the result is one local of the type
    // `boolean | undefined`, whose reads are each of `boolean`; as a check
    // of its truth, with `undefined`. A written `false` stays `false`.
    let program = |statement: &str| {
        format!(
            "function f(ps: {{ id: string }}[], j: {{ on: boolean }}, k: {{ idle: boolean }}): unknown {{\n  let last = false;\n  if (!j.on) {{\n    return last;\n  }}\n  {statement}\n}}"
        )
    };
    let boolean = "boolean";
    for (statement, reads) in [
        ("return (k.idle = ps[0] && !j.on);", vec![boolean; 2]),
        ("return (k.idle = ps[0] && !ps[1]);", vec![boolean; 2]),
        ("return (k.idle = ps[0] && false);", vec!["false"; 2]),
        (
            "if ((last = ps[0] && !j.on)) { return 1; } return last;",
            vec![boolean, "boolean | undefined"],
        ),
        (
            "ps.forEach((_, i) => (k.idle = ps[i] && !j.on)); return last;",
            vec![boolean; 2],
        ),
    ] {
        let source = program(statement);
        let typed_ast = lowered(&source);
        let mut found: Vec<String> = (0..typed_ast.exprs_len())
            .map(|index| ExprId(u32::try_from(index).unwrap()))
            .filter_map(|id| {
                let expr = typed_ast.try_expr(id).unwrap();
                match &expr.kind {
                    TypedExprKind::LocalRef { ident, .. }
                        if ident.name.starts_with("#assigned") =>
                    {
                        Some(expr.ty.to_string())
                    }
                    _ => None,
                }
            })
            .collect();
        found.sort();
        assert_eq!(found, reads, "{source}");
    }
}

#[test]
fn a_dispatched_calls_held_argument_that_may_be_the_other_boolean_is_a_boolean() {
    // Held once for the call of each member, `row && !p` is a `false` to
    // TypeScript, whose `row` may be missing: each member's argument reads a
    // `boolean`, not the storage's `boolean | undefined`.
    for (argument, ty) in [("rows[0] && !p", "boolean"), ("rows[0] && false", "false")] {
        let source = format!(
            "type N = {{ n: string }};\nclass A {{\n  k: \"a\" = \"a\";\n  m(x: boolean): string {{\n    return this.k + String(x);\n  }}\n}}\ninterface O {{\n  m(x: unknown): string;\n}}\nfunction f(c: boolean, p: N, rows: N[]): string {{\n  const o: O | A = c ? {{ m: (x: unknown): string => String(x) }} : new A();\n  return o.m({argument});\n}}"
        );
        let typed_ast = lowered(&source);
        let mut found: Vec<String> = (0..typed_ast.exprs_len())
            .map(|index| ExprId(u32::try_from(index).unwrap()))
            .filter_map(|id| {
                let expr = typed_ast.try_expr(id).unwrap();
                match &expr.kind {
                    TypedExprKind::LocalRef { ident, .. }
                        if ident.name.starts_with("#argument") =>
                    {
                        Some(expr.ty.to_string())
                    }
                    _ => None,
                }
            })
            .collect();
        found.dedup();
        assert_eq!(found, [ty], "{source}");
    }
}

#[test]
fn an_operator_that_may_be_the_other_boolean_is_of_what_it_gives_and_undefined() {
    // `!ps[1] && (row && ready)` is of `false` to TypeScript: it is of what each
    // operand gives, with the `undefined` of a missing `row`, for the back end to
    // test its truth, and no cast of it tests it (`ruled_out`).
    for (initializer, ty) in [
        (
            "!ps[1] && (row && ready)",
            "string | false | null | undefined",
        ),
        ("!ps[1] && row", "false | { id: string } | null | undefined"),
    ] {
        let source = format!(
            "function f(ps: {{ id: string }}[], ready: string): number {{\n  const row = ps[0] as {{ id: string }} | null;\n  const last = {initializer};\n  return last ? 1 : 2;\n}}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(declared(&typed_ast, "last"), [ty], "{source}");
        let is_tested = (0..typed_ast.exprs_len())
            .map(|index| ExprId(u32::try_from(index).unwrap()))
            .any(|id| {
                let expr = typed_ast.try_expr(id).unwrap();
                matches!(expr.kind, TypedExprKind::Cast { check: Some(_), .. })
            });
        assert!(!is_tested, "{source}");
    }
}

#[test]
fn an_unannotated_local_holds_a_read_and_an_annotated_or_captured_one_does_not() {
    let source = "function f(xs: number[]): number {\n  const v = xs[5];\n  return v ?? 3;\n}";
    let typed_ast = lowered(source);
    assert_eq!(
        held(&typed_ast, source),
        [(
            "v".to_string(),
            "`v` is missing: `xs[5]` on line 2 found no value".to_string(),
            false
        )]
    );
    assert_eq!(declared(&typed_ast, "v"), ["number | undefined"]);
    let bindings: Vec<String> = typed_ast
        .widened_bindings
        .iter()
        .map(|span| text(source, *span))
        .collect();
    assert_eq!(bindings, ["v"]);
    // The use at the check is widened too.
    assert!(
        widened(&typed_ast, source)
            .iter()
            .any(|(text, written, _)| text == "v" && written == "number")
    );

    // A local of a type parameter keeps a present flag.
    let generic = "function f<T>(xs: T[]): T { const v = xs[0]; return v; }";
    assert!(held(&lowered(generic), generic)[0].2);

    for source in [
        // Annotated: the read is the place's.
        "function f(xs: number[]): number { const v: number = xs[5]; return v; }",
        // Captured by a closure: the read throws at its initialization.
        "function f(xs: number[]): number { const v = xs[5]; const g = (): number => v; return g(); }",
        // A top-level local is no function's own.
        "const xs: number[] = [];\nconst v = xs[5];\nfunction f(): number { return v; }",
        // A read TypeScript resolves to a member.
        "function f(o: { a: number }): number { const v = o.a; return v; }",
    ] {
        assert_eq!(held_names(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn the_messages_of_a_held_read_name_where_it_came_from() {
    for (source, message) in [
        (
            "function f(xs: number[]): number {\n  const [a, b] = xs;\n  return b;\n}",
            "`b` is missing: its destructured element on line 2 found no value",
        ),
        (
            "function f(xs: number[]): number {\n  let w = 0 as number | undefined;\n  let v = xs[0];\n  v = xs[9];\n  return v;\n}",
            // A reassigned local's message names no one read (upstream's).
            "`v` is missing: a read assigned to it found no value",
        ),
        (
            // A conditional whose branches may each miss is named whole;
            // one whose one branch may, by that branch's read.
            "function f(xs: number[], ys: number[], c: boolean): number {\n  const v = c ? xs[0] : ys[0];\n  return v;\n}",
            "`v` is missing: `c ? xs[0] : ys[0]` on line 2 found no value",
        ),
        (
            "function f(xs: number[], c: boolean): number {\n  const v = c ? xs[0] : 1;\n  return v;\n}",
            "`v` is missing: `xs[0]` on line 2 found no value",
        ),
        (
            "function f(xs: number[], c: boolean): number {\n  const v = c ? xs[0] : xs[0];\n  return v;\n}",
            "`v` is missing: `c ? xs[0] : xs[0]` on line 2 found no value",
        ),
        (
            // Branches missing by the one read a local holds: that read.
            "function f(xs: number[], c: boolean): number {\n  const v = xs[0];\n  const w = c ? v : v;\n  return w;\n}",
            "`w` is missing: `xs[0]` on line 2 found no value",
        ),
        (
            // A chain whose missing value and later step may each miss:
            // the chain, not the tested value that was found.
            "function f(ns: number[][]): number {\n  const d = ns[1]?.[2];\n  return d;\n}",
            "`d` is missing: `ns[1]?.[2]` on line 2 found no value",
        ),
    ] {
        let typed_ast = lowered(source);
        let found = held(&typed_ast, source);
        assert!(
            found.iter().any(|(_, found, _)| found == message),
            "{source}\n{found:?}"
        );
    }
    // A read whose text is longer than 64 characters is named by its line.
    let long = format!(
        "function f(r: Record<string, number>): number {{\n  const v = r[\"{}\"];\n  return v;\n}}",
        "k".repeat(70)
    );
    assert_eq!(
        held(&lowered(&long), &long)[0].1,
        "`v` is missing: the read on line 2 found no value"
    );
}

#[test]
fn a_place_whose_type_names_undefined_takes_the_read() {
    for (source, expected) in [
        (
            "function g(x: number | undefined): number { return 0; }\nfunction f(xs: number[]): number { return g(xs[5]); }",
            vec!["xs[5]"],
        ),
        (
            "function g(x?: number): number { return 0; }\nfunction f(xs: number[]): number { return g(xs[5]); }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): number | undefined { return xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "const f = (xs: number[]): number | undefined => xs[5];",
            vec!["xs[5]"],
        ),
        // A member TypeScript does not narrow by the store (D-768).
        (
            "function id<T>(v: T): T { return v; }\nfunction f(xs: number[], o: { a: number | undefined }): void { id(o).a = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[], a: (number | undefined)[]): void { a[a.length - 1] = xs[5]; }",
            vec!["xs[5]"],
        ),
        // A static field's initializer.
        (
            "const XS: number[] = [];\nclass C { static s: number | undefined = XS[4]; }",
            vec!["XS[4]"],
        ),
        // The annotated local holds the read: its use into the result is
        // widened too.
        (
            "function f(xs: number[]): number | undefined { const v: number | undefined = xs[5]; return v; }",
            vec!["v", "xs[5]"],
        ),
        (
            "function f(xs: number[]): number | undefined { return xs[5] as number | undefined; }",
            vec!["xs[5] as number | undefined"],
        ),
        (
            "function f(xs: number[]): { a: number | undefined } { return { a: xs[5] }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): (number | undefined)[] { return [xs[5]]; }",
            vec!["xs[5]"],
        ),
        // A place whose type has no room for `undefined` takes nothing.
        (
            "function g(x: number): number { return x; }\nfunction f(xs: number[]): number { return g(xs[5]); }",
            vec![],
        ),
        (
            "function f(xs: number[], o: { a: number }): void { o.a = xs[5]; }",
            vec![],
        ),
        (
            "function f(xs: number[]): unknown { return xs[5]; }",
            vec![],
        ),
    ] {
        let mut found = widened_texts(source);
        let mut expected: Vec<String> = expected.into_iter().map(String::from).collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "{source}");
    }
}

#[test]
fn a_cast_to_the_reads_widened_type_is_dissolved() {
    let source =
        "function f(xs: number[]): number | undefined { return xs[5] as number | undefined; }";
    let typed_ast = lowered(source);
    let found = kinds(&typed_ast, source);
    assert!(!found.iter().any(|(_, kind)| kind == "Cast"), "{found:?}");
    assert!(
        found
            .iter()
            .any(|(text, kind)| text == "xs[5] as number | undefined" && kind == "IndexAccess")
    );
}

#[test]
fn a_narrowed_use_of_a_holding_local_is_its_plain_read() {
    let source = "function f(xs: number[]): number { const v = xs[5]; if (v !== undefined) { return v; } return 0; }";
    let typed_ast = lowered(source);
    let found = kinds(&typed_ast, source);
    assert!(
        !found.iter().any(|(_, kind)| kind == "Narrowed"),
        "{found:?}"
    );
    // Without a holding local the narrowing stays.
    let plain = "function f(v: number | undefined): number { if (v !== undefined) { return v; } return 0; }";
    let typed_ast = lowered(plain);
    assert!(
        kinds(&typed_ast, plain)
            .iter()
            .any(|(_, kind)| kind == "Narrowed")
    );
}

#[test]
fn typeof_of_a_read_as_a_value_holds_it_as_undefined() {
    let source = "function f(xs: number[]): string { return typeof xs[5]; }";
    let typed_ast = lowered(source);
    assert_eq!(widened_texts(source), ["xs[5]"]);
    let temporaries: Vec<String> = (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, ty, .. } if name.name.starts_with("#typeof_") => {
                    Some(ty.to_string())
                }
                _ => None,
            }
        })
        .collect();
    assert_eq!(temporaries, ["number | undefined"]);
}

#[test]
fn a_generic_read_reads_undefined_where_its_constraint_holds_it() {
    for (source, expected) in [
        // Unbounded: no constraint.
        (
            "function f<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }",
            vec!["o[k]"],
        ),
        // A `Partial<T>`'s member holds `undefined`.
        (
            "function f<T>(o: Partial<T>, k: keyof T): unknown { const v = o[k]; return v; }",
            vec!["o[k]"],
        ),
        // An optional member by a type parameter's key of one name (I-511).
        (
            "function f<Q extends \"a\">(o: { a?: number }, k: Q): number { return o[k] ?? 3; }",
            vec!["o[k]"],
        ),
        // A constraint without `undefined`: the read is decided as any.
        (
            "function f<R extends Record<string, number>>(r: R, k: string): number { return r[k] ?? -1; }",
            vec![],
        ),
    ] {
        assert_eq!(undefined_reads(source), expected, "{source}");
    }
    let decided = "function f<R extends Record<string, number>>(r: R, k: string): number { return r[k] ?? -1; }";
    assert_eq!(widened_texts(decided), ["r[k]"]);
}

#[test]
fn a_unions_read_that_a_member_reads_by_index_keeps_its_check() {
    for source in [
        "function f(u: string | Record<string, number>): number { return u.length ?? -1; }",
        "interface A { x: number }\nfunction f(u: A | Record<string, number>): number { return u.x ?? -1; }",
    ] {
        let typed_ast = lowered(source);
        assert!(
            kinds(&typed_ast, source)
                .iter()
                .any(|(_, kind)| kind == "NullishCoalesce"),
            "{source}"
        );
        assert!(!typed_ast.widened_missing_reads.is_empty(), "{source}");
    }
    // A union whose every member declares the name keeps the right operand
    // too (D-1021), and no read of it may miss.
    let declared = "interface A { x: number }\ninterface B { x: number }\n\
        function f(u: A | B): number { return u.x ?? -1; }";
    let typed_ast = lowered(declared);
    assert!(
        kinds(&typed_ast, declared)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    );
    assert!(typed_ast.widened_missing_reads.is_empty());
}

#[test]
fn a_local_typed_with_undefined_keeps_the_check() {
    let assigned = "function f(opts: { name?: string }, parts: string[]): string {\n\
        let name: string | undefined = opts.name;\n\
        if (name === undefined) name = parts[1];\n\
        return name ?? \"anon\";\n}";
    let typed_ast = lowered(assigned);
    assert!(
        kinds(&typed_ast, assigned)
            .iter()
            .any(|(text, kind)| text == "name ?? \"anon\"" && kind == "NullishCoalesce")
    );
    let plain = "function f(opts: { name?: string }): string {\n\
        let name: string | undefined = opts.name;\n\
        if (name === undefined) name = \"x\";\n\
        return name ?? \"anon\";\n}";
    // With no read that may miss assigned to it, too (D-1021).
    let typed_ast = lowered(plain);
    assert!(
        kinds(&typed_ast, plain)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    );
    assert!(typed_ast.maybe_missing_locals.is_empty());
}

#[test]
fn a_contextual_literal_member_is_retyped_with_its_read() {
    let source = "function f(xs: number[]): { a: number | undefined } { return { a: xs[5] }; }";
    let typed_ast = lowered(source);
    let literal = (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .find(|expr| matches!(expr.kind, TypedExprKind::ObjectLiteral { .. }))
        .expect("the literal");
    assert_eq!(literal.ty.to_string(), "{ a: number | undefined }");
}

/// A file of `functions` functions, each with `per` holding locals
/// written by `body` of the index.
fn many(functions: usize, per: usize, body: impl Fn(usize) -> String) -> String {
    let mut source = String::new();
    for function in 0..functions {
        write!(source,
            "function f{function}(xs: string[], r: Record<string, string>): string {{\n  let out = \"\";\n"
        ).unwrap();
        for index in 0..per {
            source.push_str(&body(index));
        }
        source.push_str("  return out;\n}\n");
    }
    source
}

/// Lowers the program `build` writes at a size and at four times it,
/// each checked by `check`: the larger in well under sixteen times the
/// smaller's time, so work that grows with the square of the input fails.
/// What a slower machine is given is a fixed time, not a higher growth.
fn grows_linearly(build: impl Fn(usize) -> String, check: impl Fn(&TypedAst, usize), small: usize) {
    let time = |size: usize| {
        let source = build(size);
        let start = Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = start.elapsed();
        check(&typed_ast, size);
        elapsed
    };
    let small_time = time(small);
    let large_time = time(small.saturating_mul(4));
    let least = Duration::from_millis(500);
    let slower = time_limit(least).saturating_sub(least);
    assert!(
        large_time
            < small_time
                .saturating_mul(8)
                .max(least)
                .saturating_add(slower),
        "{small_time:?} -> {large_time:?}"
    );
}

/// Each holding local's message counts its read's line in a table of the
/// file's line starts built once, not from the file's start.
#[test]
fn many_reads_and_locals_are_decided_in_linear_time() {
    grows_linearly(
        |functions| {
            many(functions, 20, |index| {
                format!(
                    "  const v{index} = xs[{index}];\n  out += v{index} ?? r[\"k{index}\"] ?? \"\";\n"
                )
            })
        },
        |typed_ast, functions| {
            assert_eq!(typed_ast.maybe_missing_locals.len(), functions * 20);
        },
        250,
    );
}

/// A file's assignments are collected once, and a local assigned many
/// values used by many `??`s is decided once.
#[test]
fn many_assignments_in_a_file_are_walked_once() {
    grows_linearly(
        |functions| {
            many(functions, 20, |index| {
                format!(
                    "  let n{index}: string | undefined;\n  n{index} = xs[{index}];\n  out += n{index} ?? \"\";\n"
                )
            })
        },
        |typed_ast, functions| {
            let kept = (0..typed_ast.exprs_len())
                .filter(|index| {
                    matches!(
                        typed_ast
                            .try_expr(ExprId(u32::try_from(*index).unwrap()))
                            .unwrap()
                            .kind,
                        TypedExprKind::NullishCoalesce { .. }
                    )
                })
                .count();
            assert_eq!(kept, functions * 20);
        },
        250,
    );
    grows_linearly(
        |count| {
            // (Closures of 200 assignments and 200 uses each, so that
            // TypeScript's flow analysis of each use stays short. Each
            // closure reads `v`, which the others assign: in `submilli`
            // mode the read has the declared type, which holds `undefined`,
            // and every `??` is kept, row `narrowing-across-calls`, O-127,
            // D-957.)
            let mut source =
                String::from("function f(): number {\n  let v: number | undefined = 1;\n");
            for closure in 0..count {
                writeln!(
                    source,
                    "  const a{closure} = (): number => {{\n    let s = 0;"
                )
                .unwrap();
                for index in 0..200 {
                    writeln!(source, "    v = {index};").unwrap();
                }
                for _ in 0..200 {
                    source.push_str("    s += v ?? 0;\n");
                }
                source.push_str("    return s;\n  };\n");
            }
            source.push_str("  return 0;\n}\n");
            source
        },
        |typed_ast, count| {
            let kept = (0..typed_ast.exprs_len())
                .filter(|index| {
                    matches!(
                        typed_ast
                            .try_expr(ExprId(u32::try_from(*index).unwrap()))
                            .unwrap()
                            .kind,
                        TypedExprKind::NullishCoalesce { .. }
                    )
                })
                .count();
            assert_eq!(kept, count * 200, "{count}");
        },
        10,
    );
}

/// A chain of locals each the value of the one before, used many times at
/// its end: each local is decided once. (The uses are one array literal's
/// elements: a call per use would be a flow node per use, which the pin's
/// checker walks back through at each reference, a cost of its own, I-687.)
#[test]
fn a_chain_of_locals_is_decided_once_for_all_its_uses() {
    grows_linearly(
        |count| {
            let mut source = String::from(
                "function g(s: string[]): void {}\nfunction f(xs: string[]): void {\n  const v0 = xs[0];\n",
            );
            for index in 1..count {
                writeln!(source, "  const v{index} = v{};", index - 1).unwrap();
            }
            let last = count - 1;
            source.push_str("  g([\n");
            for _ in 0..count {
                writeln!(source, "    v{last} ?? \"\",").unwrap();
            }
            source.push_str("  ]);\n}\n");
            source
        },
        |typed_ast, count| assert_eq!(typed_ast.maybe_missing_locals.len(), count),
        2_000,
    );
}

/// Locals that are each other's values (a cycle through assignments)
/// take one answer: a read assigned to one reaches every `??` on them.
#[test]
fn locals_that_are_each_others_values_take_one_answer() {
    let source = "function f(xs: string[], c: boolean): string {\n  let a: string | undefined = \"\";\n  let b: string | undefined = a;\n  a = b;\n  b = c ? xs[5] : a;\n  return (a ?? \"x\") + (b ?? \"y\");\n}\n";
    let typed_ast = lowered(source);
    let kept = kinds(&typed_ast, source)
        .iter()
        .filter(|(_, kind)| kind == "NullishCoalesce")
        .count();
    assert_eq!(kept, 2);
    assert!(!typed_ast.maybe_missing_locals.is_empty());
    // Without the read, neither may hold a missing value; each keeps its
    // fallback (D-1021).
    let source = source.replace("c ? xs[5] : a", "a");
    let typed_ast = lowered(&source);
    let kept = kinds(&typed_ast, &source)
        .iter()
        .filter(|(_, kind)| kind == "NullishCoalesce")
        .count();
    assert_eq!(kept, 2);
    assert!(typed_ast.maybe_missing_locals.is_empty());
}

/// The types the pass writes keep to the contract's limits on a type's
/// size and depth: past them, the program fails with the limit at the
/// write, as for every type the lowering builds.
#[test]
fn a_written_type_past_the_contracts_limits_is_a_limit_failure() {
    let wide = |count: usize| {
        let mut members = String::new();
        for index in 0..count {
            write!(members, "p{index}?: number; ").unwrap();
        }
        let values: Vec<String> = (0..count)
            .map(|index| format!("p{index}: xs[{index}]"))
            .collect();
        format!(
            "interface I {{ {members}}}\nfunction f(xs: number[]): I {{\n  const o: I = {{ {} }};\n  return o;\n}}\n",
            values.join(", ")
        )
    };
    match typecheck_checked(&wide(30_000), FILE).map_err(|error| error.fatal) {
        Err(Some(CompilerFailure::Limit { .. })) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(lowered(&wide(5_000)).widened_missing_reads.len(), 5_000);
    let deep = |depth: usize| {
        let field = format!("number{}", "[]".repeat(depth));
        let xs = format!("number{}", "[]".repeat(depth + 1));
        format!(
            "interface I {{ a?: {field} }}\nfunction f(xs: {xs}): I {{\n  const o: I = {{ a: xs[0] }};\n  return o;\n}}\n"
        )
    };
    match typecheck_checked(&deep(510), FILE).map_err(|error| error.fatal) {
        Err(Some(CompilerFailure::Limit { .. })) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(lowered(&deep(400)).widened_missing_reads.len(), 1);
}

#[test]
fn a_patterns_element_holds_its_read_and_names_it_as_destructured() {
    let source = "function f(xs: number[], r: Record<string, number>, k: string): number {\n  const [a, b] = xs;\n  const { [k]: c, q } = r;\n  return a + b + c + q;\n}";
    let typed_ast = lowered(source);
    let found = held(&typed_ast, source);
    let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "q"]);
    for (name, message, _) in &found {
        let line = if name == "a" || name == "b" { 2 } else { 3 };
        assert_eq!(
            *message,
            format!("`{name}` is missing: its destructured element on line {line} found no value")
        );
    }
}

#[test]
fn a_patterns_element_of_a_generic_value_is_decided_by_its_constraint() {
    // Through a constraint without `undefined`: held, as a missing read.
    let bound = "function f<T extends Record<string, number>>(t: T, k: string): number { const { [k]: b } = t; return 0; }";
    assert_eq!(held_names(bound), ["b"]);
    assert_eq!(undefined_reads(bound), Vec::<String>::new());
    // A `Partial<T>`'s member holds `undefined`: the read gives it.
    let partial = "function f<T>(t: Partial<T>, k: keyof T): number { const { [k]: b } = t; return b === undefined ? 1 : 2; }";
    assert_eq!(undefined_reads(partial), ["[k]: b"]);
    assert_eq!(held_names(partial), Vec::<String>::new());
}

#[test]
fn a_call_of_many_reads_into_undefined_places_is_decided_in_linear_time() {
    let count = 20_000;
    let parameters = (0..count)
        .map(|index| format!("p{index}?: number"))
        .collect::<Vec<_>>()
        .join(", ");
    let arguments = (0..count)
        .map(|index| format!("xs[{index}]"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "function g({parameters}): number {{ return 0; }}\nfunction f(xs: number[]): number {{ return g({arguments}); }}"
    );
    let start = Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = start.elapsed();
    assert_eq!(typed_ast.widened_missing_reads.len(), count);
    assert!(elapsed < Duration::from_secs(60), "{elapsed:?}");
}

#[test]
fn an_assignments_value_goes_into_its_target_and_its_result_holds_it() {
    // Into a target whose type names `undefined`: the store's use of the
    // held value is widened, the held value held.
    let into_optional = "function f(xs: number[]): number { const o: { a?: number } = {}; const w = (o.a = xs[5]); return w ?? 1; }";
    let typed_ast = lowered(into_optional);
    assert!(
        held(&typed_ast, into_optional)
            .iter()
            .any(|(name, message, _)| name == "o.a = xs[5]"
                && message == "`xs[5]` on line 1 found no value")
    );
    assert!(
        held(&typed_ast, into_optional)
            .iter()
            .any(|(name, _, _)| name == "w")
    );
    assert!(
        kinds(&typed_ast, into_optional)
            .iter()
            .any(|(text, kind)| text == "w ?? 1" && kind == "NullishCoalesce")
    );
    // A logical assignment as a statement: its discarded result is
    // widened, and the store takes the read.
    let statement =
        "function f(xs: number[]): void { const o: { a?: number } = {}; o.a ??= xs[5]; }";
    let typed_ast = lowered(statement);
    assert!(
        widened(&typed_ast, statement)
            .iter()
            .any(|(text, _, ty)| text == "o.a ??= xs[5]" && ty == "number | undefined")
    );
    // A read as a statement stays a read that throws.
    assert_eq!(
        widened_texts("function f(xs: number[]): void { xs[5]; }"),
        Vec::<String>::new()
    );
    assert_eq!(
        widened_texts("function f(a: number, xs: number[]): void { a || xs[5]; }"),
        Vec::<String>::new()
    );
}

#[test]
fn a_computed_or_shorthand_member_takes_the_read_as_its_place() {
    for (source, expected) in [
        (
            "function f(xs: number[], k: string): Record<string, number | undefined> { return { [k]: xs[5] }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): { v?: number } { const v = xs[5]; return { v }; }",
            vec!["v", "xs[5]"],
        ),
        (
            "function f(xs: number[], k: string): Record<string, number> { return { [k]: xs[5] }; }",
            vec![],
        ),
    ] {
        let mut found = widened_texts(source);
        found.sort();
        assert_eq!(found, expected, "{source}");
    }
}

#[test]
fn a_check_keeps_its_right_operand_through_a_comma_a_cast_and_an_assignment() {
    for source in [
        "function e(): number { return 0; }\nfunction f(xs: number[]): number { return (e(), xs[5]) ?? 7; }",
        "function f(xs: number[]): number { return (xs[5] as number) ?? 1; }",
        "function f(xs: number[]): number { return (xs[5] satisfies number) ?? 1; }",
        "function f(xs: number[]): number { let v = 0; return (v = xs[5]) ?? 1; }",
        "function f(xs: number[]): number { const w = { a: 0 }; return (w.a ||= xs[5]) || 1; }",
    ] {
        let typed_ast = lowered(source);
        assert!(
            kinds(&typed_ast, source)
                .iter()
                .any(|(_, kind)| kind == "NullishCoalesce" || kind == "Binary"),
            "{source}"
        );
        assert!(!typed_ast.widened_missing_reads.is_empty(), "{source}");
    }
    // `!` asserts the value present (row `non-null`): no check.
    let asserted = "function f(xs: number[]): number { return xs[5]! ?? 1; }";
    assert!(
        !kinds(&lowered(asserted), asserted)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    );
}

/// A place TypeScript narrows to `T` by the store takes a missing value as
/// `undefined` where its declared type names it (row
/// `missing-read-storage`, INT-141, superseding D-768's throw): the rule
/// (STC0041) decides the later reads the store reaches.
#[test]
fn a_place_typescript_narrows_by_the_store_takes_the_read_as_undefined() {
    for (source, expected) in [
        // A member, an element by a literal key or a name, `this`'s.
        (
            "function f(xs: number[], o: { a: number | undefined }): void { o.a = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[], a: (number | undefined)[]): void { a[0] = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[], a: (number | undefined)[], i: number): void { a[i] = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "class B { a: number | undefined = 0; }\nclass D extends B { put(xs: number[]): void { this.a = xs[5]; } }",
            vec!["xs[5]"],
        ),
        // A global, its initializer, a parameter, its written default
        // (whose prologue's conditional is typed with `undefined` too).
        (
            "let G: number | undefined;\nfunction f(xs: number[]): void { G = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "const XS: number[] = [];\nconst G: number | undefined = XS[5];",
            vec!["XS[5]"],
        ),
        (
            "function f(xs: number[], p: number | undefined): void { p = xs[5]; }",
            vec!["xs[5]"],
        ),
        (
            "const DEF: number[] = [];\nfunction f(p: number | undefined = DEF[0]): number { return 0; }",
            vec!["DEF[0]", "p"],
        ),
        // A local a closure captures.
        (
            "function f(xs: number[]): void { let n: number | undefined = xs[5]; const g = (): number | undefined => n; }",
            vec!["n", "xs[5]"],
        ),
        (
            "function f(xs: number[]): void { let n: number | undefined; const g = (): number | undefined => n; n = xs[5]; }",
            vec!["xs[5]"],
        ),
        // Not where the place's type has no room for `undefined`: the read
        // throws there (row `missing-value`).
        (
            "let G: number = 0;\nfunction f(xs: number[]): void { G = xs[5]; }",
            vec![],
        ),
        (
            "function f(xs: number[], o: { a: number }): void { o.a = xs[5]; }",
            vec![],
        ),
        (
            "function f(xs: number[], p: number = xs[5]): number { return p; }",
            vec![],
        ),
    ] {
        let mut found = widened_texts(source);
        found.sort();
        assert_eq!(found, expected, "{source}");
    }
}

/// A logical assignment of a local that holds a read takes the missing
/// value as its store (D-767), where the target's type names `undefined`
/// or the local holds a read; so does a global's whose type names it (row
/// `missing-read-storage`). The operator is listed as its parts are
/// (D-2189).
#[test]
fn a_logical_assignment_of_a_local_takes_the_read_as_its_store() {
    for (source, expected) in [
        (
            "function f(xs: number[]): number { let n: number | undefined = 0; n ||= xs[5]; return n === undefined ? 1 : 2; }",
            vec!["n", "n ||= xs[5]", "xs[5]"],
        ),
        (
            "function f(xs: number[]): number { let n: number | undefined = undefined; n ??= xs[5]; return n ?? 9; }",
            vec!["n", "n ??= xs[5]", "xs[5]"],
        ),
        (
            "function f(xs: number[]): number { let v = xs[0]; v ||= xs[5]; return v === undefined ? 1 : 2; }",
            vec!["v", "v", "v ||= xs[5]", "xs[0]", "xs[5]"],
        ),
        // Of `&&=` the left operand gives the value too, so the operator is
        // listed for it alone; not where neither may be missing.
        (
            "function f(xs: number[]): number { let v = xs[0]; v &&= 5; return v === undefined ? 1 : 2; }",
            vec!["v", "v", "v &&= 5", "xs[0]"],
        ),
        (
            "function f(): number { let n: number | undefined = 0; n &&= 5; return n === undefined ? 1 : 2; }",
            vec![],
        ),
        // A `??` that is the stored value, not the assignment's operator:
        // its right operand is stored as a plain `n = xs[5]` is (INT-140;
        // JavaScript gives `1` where both are absent).
        (
            "function f(xs: number[], a: number | undefined): number { let n: number | undefined = 0; n = a ?? xs[5]; return n === undefined ? 1 : 2; }",
            vec!["a ?? xs[5]", "n", "xs[5]"],
        ),
        // Not where the local's type has no room for `undefined` and it
        // holds nothing.
        (
            "function f(xs: number[]): number { let n: number = 0; n ||= xs[5]; return n; }",
            vec![],
        ),
        (
            "let G: number | undefined = 0;\nfunction f(xs: number[]): void { G ||= xs[5]; }",
            vec!["G ||= xs[5]", "xs[5]"],
        ),
    ] {
        let mut found = widened_texts(source);
        found.sort();
        assert_eq!(found, expected, "{source}");
    }
}

/// The reads the lowering builds of a call's spread arguments
/// (`call_spread_index_reads`, an absent slot read as `undefined`) are no
/// reads of the program's: the pass decides none of them, though they go
/// into optional parameters.
#[test]
fn a_spreads_slots_are_not_decided() {
    for source in [
        "function g(a?: number, b?: number): number { return (a ?? 1) + (b ?? 2); }\nfunction f(xs: number[]): number { return g(...xs); }",
        "function g(a?: number, b?: number): number { return (a ?? 1) + (b ?? 2); }\nfunction f(t: [number?, number?]): number { return g(...t); }",
    ] {
        let typed_ast = lowered(source);
        let slots: Vec<ExprId> = typed_ast.call_spread_index_reads.iter().copied().collect();
        assert_eq!(slots.len(), 2, "{source}");
        for id in slots {
            assert!(
                !typed_ast.widened_missing_reads.contains_key(&id),
                "{source}"
            );
            assert!(!typed_ast.missing_reads_undefined.contains(&id), "{source}");
        }
    }
}

/// A literal's member takes a missing read only where the literal's value
/// is held at the type the member's contextual type comes from (D-769):
/// not under `satisfies`, a spread or a conditional, nor as a
/// destructuring assignment's value, nor in a local of a union TypeScript
/// narrows by the literal.
#[test]
fn a_literals_member_takes_a_read_only_where_the_literal_is_held_at_its_contextual_type() {
    for (source, expected) in [
        (
            "function f(xs: number[]): void { const o: { a?: number } = { a: xs[5] }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): void { const o: { p: { a?: number } } = { p: { a: xs[5] } }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): void { const o = { a: xs[5] } as { a?: number }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): void { const o: { a?: number } | undefined = { a: xs[5] }; }",
            vec!["xs[5]"],
        ),
        (
            "function f(xs: number[]): void { const o = { a: xs[5] } satisfies { a?: number }; }",
            vec![],
        ),
        (
            "function f(xs: number[]): void { const o = [xs[5]] satisfies (number | undefined)[]; }",
            vec![],
        ),
        (
            "function f(xs: number[]): void { const o: { a?: number } = { ...{ a: xs[5] } }; }",
            vec![],
        ),
        (
            "function f(xs: number[], c: boolean): void { const o: { a?: number } = c ? { a: xs[5] } : {}; }",
            vec![],
        ),
        (
            "function f(xs: number[]): void { let a: number | undefined; let b: number; [a, b] = [xs[5], 1]; }",
            vec![],
        ),
        (
            "function f(xs: number[]): void { const u: { a: number } | { a?: number; b: 1 } = { a: xs[5] }; }",
            vec![],
        ),
        // A pattern's names are typed by the literal; a union anywhere on
        // the literal's way is decided by the literal's own type.
        (
            "function f(xs: number[]): number | undefined { const { a }: { a?: number } = { a: xs[5] }; return a; }",
            vec![],
        ),
        (
            "function f(xs: number[]): number | undefined { const [a]: (number | undefined)[] = [xs[5]]; return a; }",
            vec![],
        ),
        (
            "type U = { a: number } | { a?: number; b: 1 }; function g(o: U): void {} function f(xs: number[]): void { g({ a: xs[5] }); }",
            vec![],
        ),
        (
            "type U = { a: number } | { a?: number; b: 1 }; function f(xs: number[]): U { return { a: xs[5] }; }",
            vec![],
        ),
        (
            "type U = { a: number } | { a?: number; b: 1 }; function f(xs: number[]): U { return { a: xs[5] } as U; }",
            vec![],
        ),
        (
            "type U = { a: number } | { a?: number; b: 1 }; function f(xs: number[]): void { const o: { p: U } = { p: { a: xs[5] } }; }",
            vec![],
        ),
        (
            "type U = { a: number } | { a?: number; b: 1 }; class C { static xs: number[] = []; p: U = { a: C.xs[5] }; }",
            vec![],
        ),
        (
            "function g(o: { a?: number } | null): void {} function f(xs: number[]): void { g({ a: xs[5] }); }",
            vec!["xs[5]"],
        ),
    ] {
        assert_eq!(widened_texts(source), expected, "{source}");
    }
}

/// A literal under a comma or a conditional is no holder (D-769): its
/// member takes no read, so no carrier around it (a `Sequence`, an
/// `EffectThen`, a `Ternary`) needs a type the pass changed, and every
/// such program lowers to a tree the validator accepts.
#[test]
fn a_literal_under_a_comma_or_a_conditional_keeps_its_carriers_type() {
    let prefix = "interface P { a?: number } function g(): number { return 1; } \
                  function h(p: P): number { return 0; } \
                  function ha(p: (number | undefined)[]): number { return 0; } \
                  function ht(p: [number | undefined, number]): number { return 0; } ";
    for body in [
        "function f(xs: number[]): P { return (g(), { a: xs[0] }); }",
        "function f(xs: number[]): P { const o: P = (g(), { a: xs[0] }); return o; }",
        "function f(xs: number[]): number { return h((g(), { a: xs[0] })); }",
        "function f(xs: number[]): number { return ha((g(), [xs[0]])); }",
        "function f(xs: number[]): number { return ht((g(), [xs[0], 1])); }",
        "function f(xs: number[], c: boolean): number { return h(c ? (g(), { a: xs[0] }) : {}); }",
        "function f(xs: number[]): number { const o: { p: P } = { p: (g(), { a: xs[0] }) }; return 0; }",
        "function f(xs: number[]): number { const o: P[] = [(g(), { a: xs[0] })]; return 0; }",
        "function f(xs: number[], c: boolean): number { const o: P = c ? (g(), { a: xs[0] }) : (g(), {}); return 0; }",
        "class C { p: P = (g(), { a: [1][0] }); }",
        "function f(xs: number[]): number { let o: P = {}; o = (g(), { a: xs[0] }); return 0; }",
        "function f(xs: number[]): number { const v = (g(), { a: xs[0] }) as P; return 0; }",
        "function f(xs: number[]): () => P { return () => (g(), { a: xs[0] }); }",
        "function f(xs: number[], p: P | undefined): P { return p ?? (g(), { a: xs[0] }); }",
    ] {
        let source = format!("{prefix}{body}");
        assert_eq!(widened_texts(&source), Vec::<String>::new(), "{body}");
    }
}

/// A held local's message quotes its read only when the read is short:
/// the quote is bounded before its characters are counted, so a chain of
/// locals holding one long read costs no more than one with a short one.
#[test]
fn a_chain_of_locals_holding_a_long_read_is_decided_in_linear_time() {
    grows_linearly(
        |count| {
            let key = "a".repeat(count.saturating_mul(50));
            let mut source = format!(
                "function g(s: string): void {{}}\nfunction f(r: Record<string, string>): void {{\n  const v0 = r[\"{key}\"];\n"
            );
            for index in 1..count {
                writeln!(source, "  const v{index} = v{};", index - 1).unwrap();
            }
            writeln!(source, "  g(v{} ?? \"\");", count - 1).unwrap();
            source.push_str("}\n");
            source
        },
        |typed_ast, count| {
            assert_eq!(typed_ast.maybe_missing_locals.len(), count);
            for local in typed_ast.maybe_missing_locals.values() {
                assert!(local.message.len() < 200, "{}", local.message.len());
            }
        },
        2_000,
    );
}

/// Each test (`!`, `||`, `&&`) decides its operand once: a long chain of
/// `!`s costs what as many short chains of the same total size cost.
#[test]
fn a_long_chain_of_tests_is_decided_once() {
    let program = |chain: usize, functions: usize| {
        many(functions, 1, |index| {
            format!("  if ({}xs[{index}]) {{ out += 1; }}\n", "!".repeat(chain))
        })
    };
    let time = |source: String| {
        let start = Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = start.elapsed();
        assert!(!typed_ast.widened_missing_reads.is_empty());
        elapsed
    };
    let short = time(program(25, 8_000));
    let long = time(program(1_000, 200));
    assert!(
        long < short.saturating_mul(2).max(Duration::from_millis(500)),
        "{short:?} -> {long:?}"
    );
}

/// A `switch` on a read cast to its widened type keeps the cast's type
/// for its unmatched cases: the read takes the cast's place (`Cast`
/// dissolved), already typed with `undefined`.
#[test]
fn a_switch_on_a_read_cast_to_its_widened_type_keeps_the_casts_type() {
    for source in [
        "function f(xs: number[]): number { switch (xs[0] as number | undefined) { case 1: return 1; } return 0; }",
        "function f(xs: number[]): number { switch (<number | undefined>xs[3]) { case undefined: return 1; } return 0; }",
        "function f(w: { [k: string]: number }): number { switch (w.a as number | undefined) { case 1: return 1; } return 0; }",
    ] {
        let typed_ast = lowered(source);
        assert_eq!(widened(&typed_ast, source).len(), 1, "{source}");
    }
}

/// A local, or an assignment's own value, that takes a value which TypeScript narrowed
/// to `never` and which may be missing holds that (I-920), as `(o.a = v) ?? 6` tests it.
#[test]
fn a_missing_never_is_held() {
    for (source, also) in [
        (
            "function f(xs: number[], o: { a?: number }): void { const v = xs[6]; if (v === undefined) { console.log(o.a = v); } }",
            "o.a = v",
        ),
        (
            "function f(gs: number[], o: { a?: number }): number | undefined { let v: number | undefined = gs[6]; return v ?? (o.a = v); }",
            "o.a = v",
        ),
        (
            "function f(xs: number[], o: { a?: number }): number | undefined { const v = xs[6]; if (v === undefined) { return (o.a = v); } return 0; }",
            "o.a = v",
        ),
        (
            "function f(xs: number[]): number | undefined { let w: number | undefined; const v = xs[6]; return v ?? (w = v); }",
            "w = v",
        ),
    ] {
        let typed_ast = lowered(source);
        let names = held(&typed_ast, source)
            .into_iter()
            .map(|(name, _, _)| name)
            .collect::<Vec<_>>();
        assert!(names.contains(&"v".to_string()), "{source}");
        assert!(names.contains(&also.to_string()), "{source}: {names:?}");
    }
}

/// A `?.` of a local TypeScript types `never` past a check of the read it holds
/// gives the missing value (I-920): the operator past it is of its right operand's
/// type, and a local of it holds it. One of a value that is there gives none, and
/// neither does the check's other side.
#[test]
fn a_chain_of_a_missing_never_gives_the_missing_value() {
    let program = |body: &str| {
        format!("function f(xs: number[][], k: number): unknown {{ const v = xs[5]; {body} }}")
    };
    let types = |source: &str, text: &str| -> Vec<Type> {
        let typed_ast = lowered(source);
        let place = |at: u32| usize::try_from(at).unwrap();
        (0..typed_ast.exprs_len())
            .map(|index| ExprId(u32::try_from(index).unwrap()))
            .map(|id| typed_ast.try_expr(id).unwrap())
            .filter(|expr| {
                source.get(place(expr.span.start)..place(expr.span.end)) == Some(text)
                    && matches!(expr.kind, TypedExprKind::NullishCoalesce { .. })
            })
            .map(|expr| expr.ty.clone())
            .collect()
    };
    for (body, operator) in [
        (
            "if (v === undefined) { return v?.[0] ?? 6; } return 1;",
            "v?.[0] ?? 6",
        ),
        (
            "if (v === undefined) { return v?.[k] ?? 6; } return 1;",
            "v?.[k] ?? 6",
        ),
        (
            "if (v === undefined) { const w = v; return w ?? 6; } return 1;",
            "w ?? 6",
        ),
        (
            "if (v === undefined) { const w = v?.[0]; return w ?? 6; } return 1;",
            "w ?? 6",
        ),
    ] {
        let source = program(body);
        let found = types(&source, operator);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found.iter().all(|ty| *ty != Type::Never),
            "{source}: {found:?}"
        );
    }
    for (body, local) in [
        (
            "if (v === undefined) { const w = v?.[0]; return w ?? 6; } return 1;",
            "w",
        ),
        (
            "if (v === undefined) { const w = v; return w ?? 6; } return 1;",
            "w",
        ),
    ] {
        assert!(
            held_names(&program(body)).contains(&local.to_string()),
            "{body}"
        );
    }
    // (The held value of the chain, and none where the value is there.)
    let held_values = |body: &str| temporaries(&lowered(&program(body)), "#missing").len();
    assert_eq!(
        held_values("if (v === undefined) { return v?.[0] ?? 6; } return 1;"),
        1
    );
    assert_eq!(
        held_values(
            "const o = { a: 1 }; if (o === undefined) { return o?.[\"a\"] ?? 6; } return 1;"
        ),
        0
    );
}

// ----- A `?.` of a read that may find no value (INT-140, D-775) -----

/// The temporaries of `typed_ast` whose names start with `prefix`, each
/// with its declared type.
fn temporaries(typed_ast: &TypedAst, prefix: &str) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, ty, .. } if name.name.starts_with(prefix) => {
                    Some(ty.to_string())
                }
                _ => None,
            }
        })
        .collect()
}

/// Whether the chain whose text is `chain` was widened at a check or a
/// place, with its written type `number` (a cast to its widened type
/// dissolved: its node in the cast's place).
fn chain_widened(source: &str, chain: &str) -> bool {
    chain_widened_of(source, chain, "number")
}

/// [`chain_widened`] of a chain of the written type `of`.
fn chain_widened_of(source: &str, chain: &str, of: &str) -> bool {
    widened(&lowered(source), source)
        .iter()
        .any(|(text, written, ty)| {
            text.starts_with(chain) && written == of && *ty == format!("{of} | undefined")
        })
}

const P: &str = "interface P { x: number; z?: number }\n";

#[test]
fn a_chains_read_that_may_miss_is_held_with_undefined_and_its_missing_value_at_its_type() {
    // `xs[i]?.x` returned as a `number`: the `?.` tests the element, held
    // as `P | undefined` (the read widened into it), and gives the missing
    // value `#missing_n`, held as a read and read at `number`, which throws
    // the read's `MissingValueError` here.
    let source = format!("{P}function f(xs: P[], i: number): number {{ return xs[i]?.x; }}");
    let typed_ast = lowered(&source);
    assert_eq!(temporaries(&typed_ast, "#chain_"), ["P | undefined"]);
    assert_eq!(temporaries(&typed_ast, "#missing_"), ["number | undefined"]);
    assert_eq!(
        held(&typed_ast, &source),
        [(
            "?.".to_string(),
            "`xs[i]` on line 2 found no value".to_string(),
            false
        )]
    );
    assert_eq!(typed_ast.widened_bindings.len(), 1);
    // The element, held, and the `undefined` of its missing value (CD-047);
    // the chain is not widened.
    let mut reads = widened(&typed_ast, &source);
    reads.sort();
    assert_eq!(
        reads,
        [("P", "P | undefined"), ("undefined", "undefined")].map(|(written, ty)| (
            "xs[i]".to_string(),
            written.to_string(),
            ty.to_string()
        ))
    );
    let chain = kinds(&typed_ast, &source)
        .into_iter()
        .filter(|(text, _)| text == "xs[i]?.x")
        .map(|(_, kind)| kind)
        .collect::<Vec<_>>();
    // (The held form, and the rest's field read of the held value.)
    assert_eq!(chain, ["FieldAccess", "Sequence"]);
}

#[test]
fn a_chain_whose_read_may_miss_is_widened_at_each_check_and_place_and_nowhere_else() {
    let chain = "xs[i]?.x";
    for (body, expected) in [
        ("return xs[i]?.x === undefined;", true),
        ("return undefined !== xs[i]?.x;", true),
        ("return (xs[i]?.x ?? 0) > 1;", true),
        ("return (xs[i]?.x || 0) > 1;", true),
        ("return !xs[i]?.x;", true),
        ("return typeof xs[i]?.x === \"number\";", true),
        ("if (xs[i]?.x) { return true; } return false;", true),
        ("while (xs[i]?.x) { return true; } return false;", true),
        ("for (; xs[i]?.x; ) { return true; } return false;", true),
        ("return xs[i]?.x ? true : false;", true),
        ("return xs[i]?.x && xs[0].x ? true : false;", true),
        (
            "switch (xs[i]?.x) { case 1: return true; } return false;",
            true,
        ),
        ("return g(xs[i]?.x);", true),
        (
            "const o: { v?: number } = { v: xs[i]?.x }; return o.v === 1;",
            true,
        ),
        (
            "const v: number | undefined = xs[i]?.x; return v === 1;",
            true,
        ),
        (
            "let v: number | undefined = 0; v = xs[i]?.x; return v === 1;",
            true,
        ),
        ("return (xs[i]?.x as number | undefined) === 1;", true),
        // An `&&` whose value a check takes carries its left operand's
        // missing value there (INT-144, I-696).
        ("return (xs[i]?.x && 1) === 1;", true),
        // Elsewhere: a `number`, an operand, `&&` whose value is an
        // operand.
        ("const n: number = xs[i]?.x; return n > 1;", false),
        ("return xs[i]?.x + 1 > 2;", false),
        ("return h(xs[i]?.x);", false),
        ("return (xs[i]?.x && 1) + 1 > 2;", false),
    ] {
        let source = format!(
            "{P}function g(n?: number): boolean {{ return n === undefined; }}\n\
             function h(n: number): boolean {{ return n > 0; }}\n\
             function f(xs: P[], i: number): boolean {{ {body} }}"
        );
        assert_eq!(chain_widened(&source, chain), expected, "{body}");
    }
    // A written result naming `undefined`, and one that does not.
    let result =
        format!("{P}function f(xs: P[], i: number): number | undefined {{ return xs[i]?.x; }}");
    assert!(chain_widened(&result, chain));
    let plain = format!("{P}function f(xs: P[], i: number): number {{ return xs[i]?.x; }}");
    assert!(!chain_widened(&plain, chain));
}

#[test]
fn a_chain_of_a_type_parameters_type_is_widened_at_each_check_and_place_and_nowhere_else() {
    // INT-143 (I-684): as a chain of `number`, though an instance of its type
    // may hold a present `undefined`.
    for (parameter, element, chain, of) in [
        ("T", "{ v: T }", "vs[i]?.v", "T"),
        ("T extends number", "{ v: T }", "vs[i]?.v", "T"),
        ("T", "T[]", "vs[i]?.[0]", "T"),
        ("T", "() => T", "vs[i]?.()", "T"),
        ("T extends object", "T", "vs[i]?.[k]", "T[keyof T]"),
    ] {
        for (result, body, expected) in [
            ("boolean", "return CHAIN === undefined;", true),
            ("string", "return typeof CHAIN;", true),
            ("unknown", "return CHAIN ?? d;", true),
            ("boolean", "return !CHAIN;", true),
            ("boolean", "return g<OF>(CHAIN);", true),
            (
                "unknown",
                "const o: { q?: OF } = { q: CHAIN }; return o;",
                true,
            ),
            ("boolean", "const h = CHAIN; return h === undefined;", true),
            ("OF | undefined", "return CHAIN;", true),
            ("OF", "return CHAIN;", false),
            ("OF", "const n: OF = CHAIN; return n;", false),
        ] {
            let source = format!(
                "function g<U>(n?: U): boolean {{ return n === undefined; }}\n\
                 function f<{parameter}>(vs: ({element})[], i: number, d: OF, k: keyof T): {result} {{ {body} }}"
            )
            .replace("CHAIN", chain)
            .replace("OF", of);
            assert_eq!(chain_widened_of(&source, chain, of), expected, "{source}");
        }
    }
    // Its missing value keeps a present flag, which its listed `undefined`
    // clears (CD-047).
    let source = "function f<T>(vs: { v: T }[], i: number): T { return vs[i]?.v; }";
    let typed_ast = lowered(source);
    assert_eq!(
        held(&typed_ast, source),
        [(
            "?.".to_string(),
            "`vs[i]` on line 1 found no value".to_string(),
            true
        )]
    );
    assert!(widened(&typed_ast, source).contains(&(
        "vs[i]".to_string(),
        "undefined".to_string(),
        "undefined".to_string()
    )));
}

#[test]
fn the_last_step_of_a_chain_reads_undefined_for_a_missing_key_its_constraint_allows() {
    // `P[K]`, whose constraint holds the `undefined` of the optional `b`: the
    // element the chain ends in reads `undefined` for a missing key, as the
    // plain read does (INT-143).
    for (element, chain) in [("P", "vs[i]?.[k]"), ("{ q: P }", "vs[i]?.q[k]")] {
        let source = format!(
            "interface P {{ a: number; b?: string }}\n\
             function f<K extends keyof P>(vs: ({element})[], i: number, k: K): P[K] {{ return {chain}; }}"
        );
        assert_eq!(undefined_reads(&source), [chain], "{source}");
    }
    // No member optional: a missing key is the row's.
    let source = "interface P { a: number; b: string }\n\
         function f<K extends keyof P>(vs: P[], i: number, k: K): P[K] { return vs[i]?.[k]; }";
    assert!(undefined_reads(source).is_empty());
}

#[test]
fn a_local_holds_a_chain_whose_read_may_miss_unless_a_closure_captures_it() {
    let held_source = format!(
        "{P}function f(xs: P[], i: number): boolean {{ const t = xs[i]?.x; return t === undefined; }}"
    );
    let typed_ast = lowered(&held_source);
    let mut locals = held(&typed_ast, &held_source);
    locals.sort();
    assert_eq!(
        locals,
        [
            (
                "?.".to_string(),
                "`xs[i]` on line 2 found no value".to_string(),
                false
            ),
            (
                "t".to_string(),
                "`t` is missing: `xs[i]` on line 2 found no value".to_string(),
                false
            ),
        ]
    );
    assert_eq!(declared(&typed_ast, "t"), ["number | undefined"]);
    // A local a closure captures holds none: the chain is left at its type,
    // which throws at the store.
    let captured = format!(
        "{P}function f(xs: P[], i: number): () => number {{ const t = xs[i]?.x; return () => t; }}"
    );
    let typed_ast = lowered(&captured);
    assert_eq!(held_names(&captured), ["?."]);
    assert_eq!(declared(&typed_ast, "t"), ["number"]);
    assert!(!chain_widened(&captured, "xs[i]?.x"));
    // A held local as the base: the missing value names its read.
    let base = format!(
        "{P}function f(xs: P[], i: number): number {{ const v = xs[i];\n const n: number = v?.x; return n; }}"
    );
    let mut locals = held(&lowered(&base), &base);
    locals.sort();
    assert_eq!(
        locals,
        [
            (
                "?.".to_string(),
                "`xs[i]` on line 2 found no value".to_string(),
                false
            ),
            (
                "v".to_string(),
                "`v` is missing: `xs[i]` on line 2 found no value".to_string(),
                false
            ),
        ]
    );
    // A base that holds no read (a local a closure captures, whose store
    // throws): the missing value names the base, which the `?.` tests
    // though it is never missing there.
    let captured_base = format!(
        "{P}function f(xs: P[], i: number): number {{ const v = xs[i]; const g = (): P => v;\n const n: number = v?.x; return n + g().x; }}"
    );
    assert_eq!(
        held(&lowered(&captured_base), &captured_base),
        [(
            "?.".to_string(),
            "`v` on line 3 found no value".to_string(),
            false
        )]
    );
    // A base a pattern binds, which the lowering's walk takes as a read
    // that may miss and the pass holds none of: named by the base too.
    let pattern_base = format!(
        "{P}function f(o: {{ p: P }}): number {{\n  const {{ p }} = o;\n  const n: number = p?.x;\n  return n;\n}}"
    );
    assert_eq!(
        held(&lowered(&pattern_base), &pattern_base),
        [(
            "?.".to_string(),
            "`p` on line 4 found no value".to_string(),
            false
        )]
    );
}

#[test]
fn a_chain_whose_read_may_miss_with_an_error_in_it_is_covered_by_the_error() {
    // TS2339 at the member: the pin's error alone, no internal failure.
    let source = format!("{P}function f(xs: P[], i: number): number {{ return xs[i]?.nope; }}");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Property 'nope' does not exist on type 'P'."],
        "{source}"
    );
}

#[test]
fn a_chain_tests_a_read_only_where_it_may_miss_and_its_type_can_hold_the_missing_value() {
    // A `?.` of a value that is no read that may miss tests nothing: the
    // plain access.
    for source in [
        format!("{P}function f(o: {{ p: P }}): number | undefined {{ return o.p?.x; }}"),
        format!("{P}function f(p: P): number | undefined {{ return p?.x; }}"),
    ] {
        let typed_ast = lowered(&source);
        assert!(temporaries(&typed_ast, "#chain_").is_empty(), "{source}");
        assert!(temporaries(&typed_ast, "#missing_").is_empty(), "{source}");
    }
    // A chain TypeScript types `never` (it narrows `v` so in `&&`'s right
    // operand) at a check of its own tests `v` too, at `undefined` (I-669,
    // INT-141): its type holds `undefined`, so it gives `undefined` itself
    // and only the first chain holds a missing value.
    let never = format!(
        "{P}function f(xs: P[], i: number): number {{ const v = xs[i]; if (v?.x === undefined && (v?.x ?? 7) === 7) {{ return 1; }} return 0; }}"
    );
    let typed_ast = lowered(&never);
    assert_eq!(temporaries(&typed_ast, "#chain_").len(), 2, "{never}");
    assert_eq!(temporaries(&typed_ast, "#missing_").len(), 1, "{never}");
    // So at each check row `missing-read-storage`'s `is_at_check` names:
    // under `&&` to `===`, a non-null assertion (which throws there,
    // O-42), a cast to `unknown`.
    for check in [
        "(c && v?.x) === undefined",
        "v?.x! === 7",
        "(v?.x)! === 7",
        "(v?.x as unknown) === 7",
    ] {
        let source = format!(
            "{P}function f(xs: P[], i: number, c: boolean): boolean {{ const v = xs[i]; return v?.x === undefined && {check}; }}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(temporaries(&typed_ast, "#chain_").len(), 2, "{source}");
        assert_eq!(temporaries(&typed_ast, "#missing_").len(), 1, "{source}");
    }
    // A chain whose type holds `undefined` (an optional member, `unknown`,
    // `void`) gives `undefined` itself: no missing value is held.
    for source in [
        format!("{P}function f(xs: P[], i: number): number | undefined {{ return xs[i]?.z; }}"),
        "function f(xs: { u: unknown }[], i: number): unknown { return xs[i]?.u; }".to_string(),
        "function f(xs: { log(): void }[], i: number): void { xs[i]?.log(); }".to_string(),
    ] {
        let typed_ast = lowered(&source);
        assert_eq!(temporaries(&typed_ast, "#chain_").len(), 1, "{source}");
        assert!(temporaries(&typed_ast, "#missing_").is_empty(), "{source}");
    }
    // A `delete` gives `true`, an asserted chain's `!` throws `TypeError`.
    for source in [
        "function f(ds: { a?: number }[], i: number): boolean { return delete ds[i]?.a; }",
        "function f(fs: { g(n: number): number }[], i: number): number { return (fs[i]?.g!)(1); }",
    ] {
        let typed_ast = lowered(source);
        assert_eq!(temporaries(&typed_ast, "#chain_").len(), 1, "{source}");
        assert!(temporaries(&typed_ast, "#missing_").is_empty(), "{source}");
    }
}

#[test]
fn a_check_keeps_its_right_operand_on_a_chain_whose_read_may_miss() {
    let nullish = |body: &str| {
        let source = format!(
            "interface In {{ w: number }}\ninterface Q {{ ys: number[]; inner: In; g(n: number): In }}\n\
             function f(q: Q, i: number): number {{ {body} }}"
        );
        kinds(&lowered(&source), &source)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    };
    // Its base, an inner step, or a local holding one may miss.
    assert!(nullish("return q.ys[i]?.toFixed(0).length ?? 0;"));
    assert!(nullish("return q?.ys[i]?.toFixed(0).length ?? 0;"));
    assert!(nullish(
        "const v = q.ys[i]; return v?.toFixed(0).length ?? 0;"
    ));
    // So where no `?.` of it tests a read that may miss (an inner step of a
    // declared member, or a call): `q` may be stale (D-1021).
    assert!(nullish("return q?.inner?.w ?? 0;"));
    assert!(nullish("return q?.g(1)?.w ?? 0;"));
}

#[test]
fn many_chains_whose_reads_may_miss_are_decided_in_linear_time() {
    grows_linearly(
        |functions| {
            let mut source = String::from(P);
            for function in 0..functions {
                write!(
                    source,
                    "function f{function}(xs: P[], i: number): number {{\n  let n = 0;\n"
                )
                .unwrap();
                for index in 0..20 {
                    writeln!(source, "  const t{index} = xs[i + {index}]?.x;\n  n += t{index} ?? xs[{index}]?.x ?? 0;").unwrap();
                }
                source.push_str("  return n;\n}\n");
            }
            source
        },
        |typed_ast, functions| {
            // Each `t`, and each chain's missing value.
            assert_eq!(typed_ast.maybe_missing_locals.len(), functions * 20 * 3);
        },
        100,
    );
}

#[test]
fn a_narrowed_member_of_a_parenthesized_chain_is_read_through_its_held_value() {
    // Each read of the member holds the chain's value again: the narrowed
    // read's path goes through a `#chain_n` its own source declares
    // (INT-143's review). Of a type parameter's type, and of the type itself.
    for (parameters, of) in [("<T extends P>", "T"), ("", "P")] {
        for (vs, chain) in [
            ("{ t: OF }[]", "(vs[i]?.t)"),
            ("OF[][]", "(vs[i]?.[0])"),
            ("{ c: { t: OF } }[]", "(vs[i]?.c.t)"),
            ("{ t: OF }[]", "(vs[i]?.t)!"),
        ] {
            for body in [
                "return CHAIN.v !== null ? CHAIN.v : 0;",
                "if (CHAIN.on) { return CHAIN.on(); } return 0;",
                "CHAIN.v = 4; const n: number = CHAIN.v; return n;",
                "CHAIN.v ??= 4; return CHAIN.v;",
            ] {
                let source = format!(
                    "interface P {{ v: number | null; on?: () => number }}\n\
                     function f{parameters}(vs: {vs}, i: number): number {{ {body} }}"
                )
                .replace("CHAIN", chain)
                .replace("OF", of);
                let typed_ast = lowered(&source);
                assert!(temporaries(&typed_ast, "#chain_").len() >= 2, "{source}");
            }
        }
    }
}

#[test]
fn many_chains_of_a_type_parameters_type_are_decided_in_linear_time() {
    grows_linearly(
        |functions| {
            let mut source = String::new();
            for function in 0..functions {
                write!(
                    source,
                    "function f{function}<T>(xs: {{ x: T }}[], i: number, d: T): T {{\n  let n = d;\n"
                )
                .unwrap();
                for index in 0..20 {
                    writeln!(source, "  const t{index} = xs[i + {index}]?.x;\n  n = t{index} ?? xs[{index}]?.x ?? d;").unwrap();
                }
                source.push_str("  return n;\n}\n");
            }
            source
        },
        |typed_ast, functions| {
            // Each `t`, and each chain's missing value.
            assert_eq!(typed_ast.maybe_missing_locals.len(), functions * 20 * 3);
        },
        100,
    );
}

#[test]
fn a_long_chain_of_reads_that_may_miss_is_walked_once() {
    // The `??`'s question of its chain walks the chain's steps once.
    grows_linearly(
        |steps| {
            let mut chain = String::from("n");
            for _ in 0..steps {
                chain.push_str(".n[0]?");
            }
            format!(
                "interface N {{ n: N[]; v: number }}\nfunction f(n: N): number {{ return {chain}.v ?? 0; }}"
            )
        },
        |typed_ast, steps| {
            assert_eq!(typed_ast.maybe_missing_locals.len(), 1, "{steps}");
        },
        100,
    );
}

#[test]
fn a_chain_decides_once_and_each_step_by_its_own_read() {
    // A later step whose `?.` tests a read that may miss, of a chain of a
    // type parameter's type (INT-143): each value held, the one missing
    // value that of the last `?.`.
    let source = "function f<T>(vs: { w: { v: T }[] }[]): T { return vs[3]?.w[0]?.v; }";
    let typed_ast = lowered(source);
    assert_eq!(temporaries(&typed_ast, "#chain_").len(), 2, "{source}");
    assert_eq!(temporaries(&typed_ast, "#missing_"), ["T | undefined"]);
    // A later step that is a union's element an array's index signature
    // reads: tested, its missing value held, and a `??` on the chain keeps
    // its right operand though the chain's type is `string`.
    for (body, coalesces) in [
        ("return o?.u[0]?.toString();", false),
        ("return o?.u[0]?.toString() ?? \"-\";", true),
    ] {
        let source = format!(
            "class A {{ 0 = \"a0\"; x = 1; }}\nfunction f(o: {{ u: A | number[] }}): string {{ {body} }}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(temporaries(&typed_ast, "#missing_").len(), 1, "{source}");
        let messages: Vec<&str> = typed_ast
            .maybe_missing_locals
            .values()
            .map(|local| local.message.as_str())
            .collect();
        assert_eq!(messages, ["`o?.u[0]` on line 2 found no value"], "{source}");
        assert_eq!(
            kinds(&typed_ast, &source)
                .iter()
                .any(|(_, kind)| kind == "NullishCoalesce"),
            coalesces,
            "{source}"
        );
    }
    // A key whose names every value of the receiver declares finds a
    // value, though TypeScript resolves the read to no one property: the
    // plain access (a call by the key's names). Where an index signature
    // reads a name of it (a `Record`, a union's member), it may miss.
    for (source, tests) in [
        (
            "class A { m(): number { return 1; } n(): number { return 2; } }\n\
             class B { m(): number { return 3; } n(): number { return 4; } }\n\
             function f(u: A | B, k: \"m\" | \"n\"): number { return u[k]?.() ?? -1; }",
            false,
        ),
        (
            "class A { m(): number { return 1; } }\n\
             function f<K extends \"m\">(c: A, k: K): number { return c[k]?.() ?? 0; }",
            false,
        ),
        (
            "function f<K extends \"a\">(r: Record<string, { x: number }>, k: K): number { return r[k]?.x ?? 0; }",
            true,
        ),
        (
            "function f<K extends \"a\">(u: { a: { x: number } } | Record<string, { x: number }>, k: K): number { return u[k]?.x ?? 0; }",
            true,
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(
            !temporaries(&typed_ast, "#chain_").is_empty(),
            tests,
            "{source}"
        );
    }
    // A missing step inside an asserted member's chain gives the `!`'s
    // `TypeError`: tested, no missing value held.
    let source = "function f(hs: { h: string }[], i: number): number | undefined { return (hs[i]?.h.at!)?.(0)?.length; }";
    let typed_ast = lowered(source);
    assert!(!temporaries(&typed_ast, "#chain_").is_empty(), "{source}");
    assert!(temporaries(&typed_ast, "#missing_").is_empty(), "{source}");
}

#[test]
fn a_nullish_coalescings_right_operand_reaches_the_check_it_reaches() {
    // `a ?? b ?? 8` is `(a ?? b) ?? 8`: where `b` may miss, the outer `??`
    // keeps its right operand, and `b` is widened with the inner `??`.
    for (body, widened) in [
        (
            "return ys[i] ?? ys[i + 1] ?? 8;",
            vec!["ys[i]", "ys[i + 1]", "ys[i] ?? ys[i + 1]"],
        ),
        (
            "return xs[i]?.x ?? xs[i + 1]?.x ?? 8;",
            vec!["xs[i]?.x", "xs[i + 1]?.x", "xs[i]?.x ?? xs[i + 1]?.x"],
        ),
        // At `number`, the right operand is no check: it throws.
        (
            "const n: number = ys[i] ?? ys[i + 1]; return n;",
            vec!["ys[i]"],
        ),
    ] {
        let source = format!(
            "function f(xs: {{ x: number }}[], ys: number[], i: number): number {{ {body} }}"
        );
        let typed_ast = lowered(&source);
        let mut found: Vec<String> = widened_texts(&source)
            .into_iter()
            .filter(|text| widened.iter().any(|w| text.starts_with(w)) && !text.ends_with('8'))
            .collect();
        found.sort();
        found.dedup();
        let mut expected: Vec<String> = widened.iter().map(|w| (*w).to_string()).collect();
        expected.sort();
        assert_eq!(found, expected, "{source}");
        let coalescings = kinds(&typed_ast, &source)
            .iter()
            .filter(|(_, kind)| kind == "NullishCoalesce")
            .count();
        assert_eq!(coalescings, body.matches("??").count(), "{source}");
    }
}

#[test]
fn a_nullish_coalescing_into_a_place_whose_type_names_undefined_takes_its_right_operand() {
    // An optional parameter, a written result, a contextual literal's
    // member: the `??`'s right operand is `undefined` there, as a
    // conditional's branch is (D-777).
    for (body, read) in [
        ("g(a ?? ys[i]); return undefined;", "ys[i]"),
        ("return a ?? ys[i];", "ys[i]"),
        (
            "const o: { v?: number } = { v: a ?? ys[i] }; return o.v;",
            "ys[i]",
        ),
        ("g(a ?? xs[i]?.x); return undefined;", "xs[i]?.x"),
    ] {
        let source = format!(
            "function g(n?: number): void {{}}\nfunction f(xs: {{ x: number }}[], ys: number[], i: number, a: number | undefined): number | undefined {{ {body} }}"
        );
        let texts = widened_texts(&source);
        assert!(
            texts.iter().any(|text| text.starts_with(read)),
            "{source}\n{texts:?}"
        );
        assert!(
            texts.iter().any(|text| text.starts_with("a ?? ")),
            "{source}\n{texts:?}"
        );
    }
    // At `number`, no place: the right operand is not widened.
    let source = "function g(n: number): void {}\nfunction f(ys: number[], i: number, a: number | undefined): void { g(a ?? ys[i]); }";
    assert!(widened_texts(source).is_empty(), "{source}");
}

#[test]
fn a_chain_of_an_error_type_is_the_plain_access() {
    // The chain's type is the checker's error type (`Missing` is not
    // declared): the pin's TS2304 alone, no missing value written for it.
    let source = "function f(xs: { x: Missing }[], i: number): Missing { return xs[i]?.x; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let codes: Vec<String> = diagnostics.iter().map(|d| d.message.clone()).collect();
    assert_eq!(
        codes,
        ["Cannot find name 'Missing'.", "Cannot find name 'Missing'."],
        "{source}"
    );
    assert!(temporaries(&typed_ast, "#chain_").is_empty(), "{source}");
    assert!(temporaries(&typed_ast, "#missing_").is_empty(), "{source}");
}

#[test]
fn chains_nested_through_their_bases_walk_the_base_once() {
    // Each level's `?.` asks whether its base, the chain below it, may be
    // a read that may miss; the answer of a wide base is kept, not walked
    // again at each level.
    grows_linearly(
        |levels| {
            fn base(leaves: usize) -> String {
                if leaves <= 1 {
                    "p".to_string()
                } else {
                    let half = leaves / 2;
                    format!("(c ? {} : {})", base(half), base(leaves - half))
                }
            }
            let mut chain = base(levels * 100);
            for _ in 0..levels {
                chain = format!("({chain}?.p)");
            }
            format!(
                "interface P {{ p: P; x: number }}\nfunction f(c: boolean, p: P): number {{ return {chain}.x; }}"
            )
        },
        |typed_ast, levels| {
            assert!(typed_ast.maybe_missing_locals.is_empty(), "{levels}");
        },
        100,
    );
}

#[test]
fn chains_nested_past_the_depth_limit_are_a_limit_failure() {
    // Each level tests the chain below it, which may miss, and holds its
    // own missing value; past the lowering's depth the program is a limit
    // failure, never an internal one.
    let nested = |levels: usize| {
        let mut chain = String::from("xs[0]");
        for _ in 0..levels {
            chain = format!("({chain}?.p)");
        }
        format!(
            "interface P {{ p: P; x: number }}\nfunction f(xs: P[]): number {{ return {chain}.x; }}"
        )
    };
    assert_eq!(temporaries(&lowered(&nested(300)), "#missing_").len(), 300);
    match typecheck_checked(&nested(700), FILE).map_err(|error| error.fatal) {
        Err(Some(CompilerFailure::Limit { .. })) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_key_that_names_an_element_may_miss_though_a_member_is_declared() {
    // `k: 0 | "length"` of an array: `length` is declared, but `0` names
    // an element, which may be missing: the `?.` tests it and the `??`
    // keeps its right operand.
    for body in [
        "return xs[k]?.toString() ?? \"none\";",
        "return String(xs[k]?.toString() === undefined);",
    ] {
        let source = format!(
            "interface P {{ x: number }}\nfunction f(xs: P[], k: 0 | \"length\"): string {{ {body} }}"
        );
        let typed_ast = lowered(&source);
        assert!(!temporaries(&typed_ast, "#chain_").is_empty(), "{source}");
        assert_eq!(
            kinds(&typed_ast, &source)
                .iter()
                .any(|(_, kind)| kind == "NullishCoalesce"),
            body.contains("??"),
            "{source}"
        );
    }
}

#[test]
fn a_check_on_a_read_of_declared_members_is_kept_in_each_form() {
    // A read whose key names members every value declares finds a value,
    // whether it is the operand itself, cast, a conditional's branch or a
    // local's value; by a `Record`'s key it may miss. The `??` keeps its
    // right operand by both (D-1021).
    for receiver in ["A | B", "Record<string, number>"] {
        for body in [
            "return u[k] ?? -1;",
            "return (u[k] as number) ?? -1;",
            "return (c ? u[k] : 1) ?? -1;",
            "const v = u[k]; return v ?? -1;",
        ] {
            let source = format!(
                "class A {{ m = 1; n = 2; }}\nclass B {{ m = 3; n = 4; }}\n\
                 function f<K extends \"m\" | \"n\">(u: {receiver}, k: K, c: boolean): number {{ {body} }}"
            );
            let typed_ast = lowered(&source);
            assert!(
                kinds(&typed_ast, &source)
                    .iter()
                    .any(|(_, kind)| kind == "NullishCoalesce"),
                "{source}"
            );
        }
    }
}

#[test]
fn chains_nested_through_a_base_that_may_miss_walk_it_once() {
    // The read that may miss is the base's leaf the walk reaches last:
    // each level's answer is kept on the way to it, so the levels above
    // the first do not walk the base again.
    grows_linearly(
        |levels| {
            fn base(leaves: usize, first: bool) -> String {
                if leaves <= 1 {
                    if first { "xs[0]" } else { "p" }.to_string()
                } else {
                    let half = leaves / 2;
                    format!(
                        "(c ? {} : {})",
                        base(half, first),
                        base(leaves - half, false)
                    )
                }
            }
            let mut chain = base(levels * 100, true);
            for _ in 0..levels {
                chain = format!("({chain}?.p)");
            }
            format!(
                "interface P {{ p: P; x: number }}\nfunction f(c: boolean, p: P, xs: P[]): number {{ return {chain}.x; }}"
            )
        },
        |typed_ast, levels| {
            assert_eq!(
                temporaries(typed_ast, "#missing_").len(),
                levels,
                "{levels}"
            );
        },
        100,
    );
}

/// A local holds a read unless a closure reads it, by its symbol (I-699):
/// another function's closure reading a local of its name, or a library's
/// value of its name, leaves it holding; its own nested function's read
/// of it does not.
#[test]
fn a_local_holds_a_read_unless_a_closure_reads_it_by_its_symbol() {
    let a = "function a(xs: number[]): number { let v = xs[5]; return v ?? 1; }\n";
    assert_eq!(held_names(a), ["v"]);
    assert_eq!(
        held_names(&format!(
            "{a}function b(): number {{ let v = 0; const g = () => v; return g(); }}"
        )),
        ["v"]
    );
    assert_eq!(
        held_names(
            "function a(xs: number[]): number { let Math = xs[5]; return Math ?? 1; }\nfunction b(): number { const g = () => Math.abs(-2); return g(); }"
        ),
        ["Math"]
    );
    assert!(
        held_names(
            "function a(xs: number[]): number { let v = xs[5]; function inner(): number { return v ?? 3; } return inner(); }"
        )
        .is_empty()
    );
    // (A local a pattern binds, read by a nested function declaration:
    // the binding element's span is the closure's capture.)
    for pattern in ["let [v] = xs;", "let { k: v } = r;"] {
        let source = format!(
            "function a(xs: number[], r: Record<string, number>): number {{ {pattern} function inner(): number {{ return v ?? 3; }} return inner(); }}"
        );
        assert!(held_names(&source).is_empty(), "{source}");
    }
    assert!(
        held_names(
            "function a(xs: number[]): number { let v = xs[5]; const g = () => { const o = { v }; return o.v ?? 4; }; return g(); }"
        )
        .is_empty()
    );
}

/// A literal under a `satisfies` whose type is the one where its value
/// goes is held at it (I-703): its member takes the read; under one whose
/// type is not, or with no type where it goes, it does not.
#[test]
fn a_literal_under_satisfies_of_its_places_type_takes_the_read() {
    let wrap = |body: &str| format!("function f(xs: number[]): number {{ {body} }}");
    for body in [
        "const o: { v: number | undefined } = { v: xs[5] } satisfies { v: number | undefined }; return o.v ?? 4;",
        "const o = ({ v: xs[5] } satisfies { v: number | undefined }) as { v: number | undefined }; return o.v ?? 5;",
        "const o: { v: number | undefined } = { v: xs[5] } satisfies { v: number | undefined } satisfies { v: number | undefined }; return o.v ?? 9;",
    ] {
        assert_eq!(widened_texts(&wrap(body)), ["xs[5]"], "{body}");
    }
    for body in [
        "const o = { v: xs[5] } satisfies { v: number | undefined }; return o.v ?? 4;",
        "const o: { v: number } = { v: xs[5] } satisfies { v: number | undefined }; return o.v + 1;",
    ] {
        assert!(widened_texts(&wrap(body)).is_empty(), "{body}");
    }
}

/// The checks and carriers of the post-pass (I-692, I-695, I-696, I-701):
/// `instanceof`'s operand, a cast to `unknown`, an effect before a value,
/// `||`'s right and `&&`'s operands into a check; `!` of the program's
/// own read is no check (its `TypeError` is O-42's only for a stored
/// read, whose place holds `undefined`).
#[test]
fn checks_and_carriers_widen_the_read_they_take() {
    let wrap = |body: &str| {
        format!(
            "class K {{ v: number = 7; }}\nfunction effect(): number {{ return 1; }}\nfunction f(xs: number[], ks: K[], a: number | undefined, ok: true): number {{ {body} }}"
        )
    };
    for (body, read) in [
        ("return ks[5] instanceof K ? 1 : 2;", "ks[5]"),
        ("return (xs[3] as unknown) === undefined ? 5 : 6;", "xs[3]"),
        ("return (effect(), xs[5]) ?? 21;", "xs[5]"),
        ("return (a || xs[7]) ?? 3;", "xs[7]"),
        ("return (ok && xs[5]) ?? 19;", "xs[5]"),
    ] {
        assert!(
            widened_texts(&wrap(body)).contains(&read.to_string()),
            "{body}"
        );
    }
    // `!` of a stored read: its place's read, widened, which the `!`
    // tests at run time (O-42).
    assert!(widened_texts(
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G!; }"
    )
    .contains(&"G".to_string()));
    // A parameter's literal default where the parameter has no written
    // type: held at TypeScript's own type of it.
    assert!(
        widened_texts("function f(xs: number[], { a } = { a: xs[5] }): number { return a ?? 1; }")
            .is_empty()
    );
    for body in [
        "return xs[5]!;",
        "return (effect(), xs[5]) + 1;",
        "return (ok && xs[5]) + 1;",
        "return (xs[3] as number) + 1;",
    ] {
        assert!(widened_texts(&wrap(body)).is_empty(), "{body}");
    }
}

/// A `?.` read stored at a declared type of an alias of a union lowers:
/// its held missing value is read at the alias, the written type of its
/// storage the union (I-714).
#[test]
fn a_chains_missing_value_at_an_alias_of_a_union_lowers() {
    for annotation in ["Side", "string", "Side | undefined"] {
        let source = format!(
            "type Side = \"left\" | \"right\";\nfunction f(arr: {{ tag: Side }}[]): number {{ const tag: {annotation} = arr[1]?.tag; return tag === undefined ? 1 : 2; }}"
        );
        lowered(&source);
    }
}

/// An assignment pattern's default that reads what may be missing into a
/// local typed with `undefined` holds the local (I-705): the choice is of
/// TypeScript's assigned type, the present read or the default, which the
/// local is narrowed to; a default that cannot miss, or one whose type
/// holds `undefined` (no narrowing to a type without it), holds none.
#[test]
fn a_pattern_defaults_missing_read_into_a_local_with_undefined_holds_it() {
    let wrap = |declare: &str, assign: &str| {
        format!(
            "function f(o: {{ q?: number; k?: number }}, a: (number | undefined)[], xs: number[], m: number | undefined): number {{ {declare} {assign} return q ?? 4; }}"
        )
    };
    for declare in [
        "let q: number | undefined = 1;",
        "let q: number | undefined;",
    ] {
        for assign in [
            "({ q = xs[5] } = o);",
            "({ k: q = xs[5] } = o);",
            "[q = xs[5]] = a;",
        ] {
            assert_eq!(
                held_names(&wrap(declare, assign)),
                ["q"],
                "{declare} {assign}"
            );
        }
    }
    for assign in ["({ q = 3 } = o);", "({ q = m } = o);", "[q = 3] = a;"] {
        assert!(
            held_names(&wrap("let q: number | undefined = 1;", assign)).is_empty(),
            "{assign}"
        );
    }
    // A generic function's default is converted at the narrowed slot, as
    // at the plain one.
    for target in [
        "(x: number) => number",
        "((x: number) => number) | undefined",
    ] {
        lowered(&format!(
            "function f(o: {{ f?: (x: number) => number }}): number {{ const id = <T,>(x: T): T => x; let h: {target} = (x) => x; ({{ f: h = id }} = o); return h(2); }}"
        ));
    }
}

/// A `for…of` head's assignment pattern takes each value apart as `[q] =
/// …` does: a local it writes holds the element's read, and a `??` on it
/// keeps its right operand; a head over tuples with the element writes
/// no read that may miss.
#[test]
fn a_for_of_heads_pattern_holds_the_local_it_writes() {
    for (parameter, head) in [
        ("number[][]", "[q]"),
        ("Record<string, number>[]", "{ k: q }"),
    ] {
        let source = format!(
            "function f(vs: {parameter}): number {{ let s = 0; let q: number | undefined = 0; for ({head} of vs) {{ s += q ?? 4; }} return s; }}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            held(&typed_ast, &source)
                .into_iter()
                .map(|(name, _, _)| name)
                .collect::<Vec<_>>(),
            ["q"],
            "{head}"
        );
        assert!(
            kinds(&typed_ast, &source)
                .contains(&("q ?? 4".to_string(), "NullishCoalesce".to_string())),
            "{head}"
        );
    }
    let tuples = "function f(vs: [number][]): number { let s = 0; let q: number | undefined = 0; for ([q] of vs) { s += q; } return s; }";
    assert!(held_names(tuples).is_empty());
}

/// A destructuring store into a property or an element TypeScript narrows
/// nothing of takes a missing value as `undefined`, as a plain store does
/// (row `missing-value`): an element with no default, and a default (no
/// narrowing to a type without `undefined` there, unlike a function's own
/// local's).
#[test]
fn a_destructuring_store_into_an_unnarrowed_reference_takes_undefined() {
    let prefix = "class H { v: number | undefined = 0; }\nconst h = new H();\nfunction get(): H { return h; }\n";
    for (parameters, store) in [
        (
            "xs: number[], a: (number | undefined)[]",
            "let i = 1; i = 0; [a[i]] = xs;",
        ),
        ("r: Record<string, number>", "({ k: get().v } = r);"),
        (
            "o: { v?: number }, xs: number[]",
            "({ v: get().v = xs[5] } = o);",
        ),
        (
            "ys: (number | undefined)[], xs: number[], a: (number | undefined)[]",
            "let i = 1; i = 0; [a[i] = xs[5]] = ys;",
        ),
    ] {
        let source = format!("{prefix}function f({parameters}): number {{ {store} return 1; }}");
        assert!(!widened_texts(&source).is_empty(), "{store}");
    }
    // A property whose type has no `undefined` takes none: the store
    // throws (row `missing-value`).
    let source = format!(
        "{prefix}class N {{ v: number = 0; }}\nfunction f(xs: number[], n: N[]): number {{ let i = 1; i = 0; [n[i].v] = xs; return 1; }}"
    );
    assert!(widened_texts(&source).is_empty());
}

/// A discarded cast widens a stored read only (`discard_of`'s cast arm):
/// a program's own read or a value of no read under a discarded cast is
/// not widened, and a cast to a type that holds `undefined` (`unknown`)
/// takes the stored read as it is, with no entry of its own.
#[test]
fn a_discarded_cast_widens_a_stored_read_only() {
    assert!(
        widened_texts("function f(n: number): number { (n as number | string); return 1; }")
            .is_empty()
    );
    assert!(
        widened_texts("function f(xs: number[]): number { (xs[5] as number | string); return 1; }")
            .is_empty()
    );
    assert_eq!(
        widened_texts(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; (G as unknown); return 1; }"
        ),
        ["xs[5]", "G"]
    );
}

/// A carrier whose type holds `undefined` without naming it (`unknown`)
/// forwards a stored read only (`forward`'s `carries_stored_read`): a
/// program's own read under it is not widened (it throws, row
/// `missing-value`, as `return xs[5]` into `unknown` does).
#[test]
fn an_unknown_carrier_forwards_no_read_of_the_programs_own() {
    for source in [
        "function h(v: unknown): number { return v === undefined ? 1 : 2; }\nfunction f(xs: number[], c: boolean, u: unknown): number { return h(c ? xs[5] : u); }",
        "function f(xs: number[], c: boolean, u: unknown): number { const r: unknown = c ? xs[5] : u; return r === undefined ? 1 : 2; }",
        "function h(v: unknown): number { return v === undefined ? 1 : 2; }\nfunction f(xs: number[], u: unknown): number { return h(xs[5] && u); }",
    ] {
        assert!(widened_texts(source).is_empty(), "{source}");
    }
}

/// A program's own read on `&&`'s left goes where the `&&` goes (D-803):
/// into a check (`?? 2`) it is taken as `undefined`, and the `&&` with it,
/// so the check takes its right operand.
#[test]
fn a_reads_value_on_ands_left_reaches_the_check() {
    assert_eq!(
        widened_texts("function f(xs: number[]): number { return (xs[5] && 1) ?? 2; }"),
        ["xs[5]", "xs[5] && 1"]
    );
}

/// A local holding a `||`'s or an `&&`'s value names, in its message, the
/// read the value may be (`origin_of` through `carried_parts`), not the
/// operator.
#[test]
fn a_held_logical_values_message_names_its_read() {
    let source =
        "function f(a: number, xs: number[]): number {\n  const v = a || xs[7];\n  return v;\n}";
    let typed_ast = lowered(source);
    assert_eq!(
        held(&typed_ast, source),
        [(
            "v".to_string(),
            "`v` is missing: `xs[7]` on line 2 found no value".to_string(),
            false
        )]
    );
}

/// A pattern's element whose read may find no value, into a place whose
/// declared type has no `undefined` (a module-level binding, a field), is
/// no store of row `missing-read-storage` (`decide_pattern_store`'s
/// `target_names_undefined`): the read is not taken as `undefined`, and
/// the store throws (row `missing-value`); into a place whose type names
/// `undefined` it is.
#[test]
fn a_pattern_store_into_a_place_of_no_undefined_takes_no_undefined() {
    for source in [
        "let N = 0;\nfunction f(xs: number[]): number { [N] = xs; return N; }",
        "class H { v: number = 0; }\nfunction f(xs: number[], h: H): number { [h.v] = xs; return h.v; }",
    ] {
        assert!(widened_texts(source).is_empty(), "{source}");
    }
    assert!(
        !widened_texts(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number { [G] = xs; return G ?? 1; }"
        )
        .is_empty()
    );
}

/// At the lowering, a function's own local the lowering declared is a
/// source by its declaration, not by the stores that reach the read: one
/// that held a read keeps it after a store of a value, and a pattern's
/// element is one whatever its read. The `??` of each stays, and that of a
/// local that holds no such read (D-1021).
#[test]
fn a_lowered_local_is_a_source_by_its_declaration() {
    for (source, widened_local) in [
        (
            "function f(xs: number[]): number { let v = xs[5]; v = 3; return v ?? 1; }",
            true,
        ),
        (
            "function f(t: [number]): number { const [v] = t; return v ?? 1; }",
            false,
        ),
        (
            "function f(n: number): number { const v = n; return v ?? 1; }",
            false,
        ),
    ] {
        let typed_ast = lowered(source);
        let all = kinds(&typed_ast, source);
        assert!(
            all.contains(&("v ?? 1".to_string(), "NullishCoalesce".to_string())),
            "{source}: {all:?}"
        );
        assert_eq!(
            widened_texts(source).contains(&"v".to_string()),
            widened_local,
            "{source}"
        );
    }
}

/// The types of the tree's choices (`Ternary`), in order.
fn choice_types(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let expr = typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap();
            matches!(expr.kind, TypedExprKind::Ternary { .. }).then(|| expr.ty.to_string())
        })
        .collect()
}

/// A default's choice of a holding local is the target less `undefined`
/// only where the target's type names `undefined` (a type parameter
/// that may be `undefined` is not named) and the present read is
/// assignable to it (I-705).
#[test]
fn a_defaults_choice_is_narrowed_only_where_the_target_names_undefined_and_the_read_fits() {
    for (source, choice) in [
        // The target names `undefined`, the read fits: narrowed.
        (
            "function f(o: { q?: number }, t: number): number { let q: number | undefined = 1; ({ q = t } = o); return q; }",
            "number",
        ),
        (
            "function f<T extends string>(o: { q?: T }, t: T): number { let q: T | undefined = undefined; ({ q = t } = o); return 1; }",
            "T",
        ),
        // The target names no `undefined`: the target's own.
        (
            "function f<T extends string | undefined>(o: { q?: T }, t: NonNullable<T>): number { let q: T | string = \"a\"; ({ q = t } = o); return 1; }",
            "string | T",
        ),
        // The read does not fit the target less `undefined`: the target's
        // own.
        (
            "function f<T extends number | undefined>(o: { q?: T }, t: NonNullable<T>): T | undefined { let q: T | undefined = undefined; ({ q = t } = o); return q; }",
            "T | undefined",
        ),
    ] {
        assert_eq!(choice_types(&lowered(source)), [choice], "{source}");
    }
    // A read that does not fit the target at all is the pin's TS2322,
    // under a suppression directive too, which hides nothing (row
    // `suppression-directives`, PRF-002): the assignment is the error's
    // placeholder (INT-026), with no choice.
    let source = "function f(o: { q?: string }, t: number): number { let q: number | undefined = 1;\n// @ts-ignore\n({ q = t } = o); return 1; }";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<(String, &str)> = diagnostics
        .iter()
        .map(|diagnostic| (text(source, diagnostic.span), diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "q".to_string(),
                "Type 'string' is not assignable to type 'number'."
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
            ),
        ]
    );
    assert!(choice_types(&typed_ast).is_empty());
    assert_eq!(
        common::placeholders(&typed_ast)
            .into_iter()
            .map(|span| text(source, span))
            .collect::<Vec<_>>(),
        ["({ q = t } = o);"]
    );
}

/// A pattern's element or a shorthand member's default into a function's
/// own local the post-pass holds nothing in (a `for…of` loop variable) is
/// no store of row `missing-read-storage` (`decide_pattern_store`'s and
/// `decide_storage_store`'s place tests, `is_unnarrowed_pattern_store`'s
/// member test): nothing is taken as `undefined`, and the store throws
/// (row `missing-value`), as a plain store of the read into it does; into
/// a place of the rule, the same stores are taken as `undefined`.
#[test]
fn a_pattern_store_into_a_loop_variable_takes_no_undefined() {
    for (head, store, use_) in [
        ("let q of ys", "[q] = xs;", "q + 1"),
        ("let q of ys", "({ k: q } = r);", "q ?? 1"),
        ("let q of ys", "({ q = xs[5] } = o);", "q + 1"),
    ] {
        let source = format!(
            "function f(ys: (number | undefined)[], xs: number[], r: Record<string, number>, o: {{ q?: number }}): number {{ for ({head}) {{ {store} return {use_}; }} return 0; }}"
        );
        assert!(widened_texts(&source).is_empty(), "{source}");
    }
    for store in ["[G] = xs;", "({ k: G } = r);", "({ G = xs[5] } = o);"] {
        let source = format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[], r: Record<string, number>, o: {{ G?: number }}): number {{ {store} return G ?? 1; }}"
        );
        assert!(!widened_texts(&source).is_empty(), "{source}");
    }
}

/// A `JSON.stringify` whose value may have no JSON text (a function,
/// `undefined`, or a value of a type that may hold one) is a read that may
/// find no value (row `json-stringify-result`, I-885): widened where a test
/// or a place whose type names `undefined` takes it, and held by an
/// unannotated local; one of a value that always has a text is not.
#[test]
fn a_json_text_that_may_be_missing_is_taken_as_undefined() {
    for (use_, texts) in [
        ("JSON.stringify(v) ?? \"d\"", vec!["JSON.stringify(v)"]),
        (
            "String(JSON.stringify(v) === undefined)",
            vec!["JSON.stringify(v)"],
        ),
        (
            "String(!JSON.stringify(v, null, 2))",
            vec!["JSON.stringify(v, null, 2)"],
        ),
        // (The chain's own missing value too, which `String` takes, I-734.)
        (
            "String(JSON.stringify(v)?.length)",
            vec!["JSON.stringify(v)", "JSON.stringify(v)?.length"],
        ),
        (
            "(JSON.stringify(v) satisfies string) ?? \"d\"",
            vec!["JSON.stringify(v)"],
        ),
        (
            "(JSON.stringify(v) as string) ?? \"d\"",
            vec!["JSON.stringify(v)"],
        ),
        (
            "(JSON[\"stringify\"])(v) || \"d\"",
            vec!["(JSON[\"stringify\"])(v)"],
        ),
        ("JSON.stringify(v)", Vec::new()),
        ("\"x\" + JSON.stringify(v).length", Vec::new()),
    ] {
        for ty in ["unknown", "string | undefined", "(() => void) | number"] {
            let source = format!("function f(v: {ty}): string {{ return {use_}; }}");
            assert_eq!(widened_texts(&source), texts, "{source}");
        }
        for ty in ["number", "{ a?: string }", "unknown[]", "string | null"] {
            let source = format!("function f(v: {ty}): string {{ return {use_}; }}");
            assert!(widened_texts(&source).is_empty(), "{source}");
        }
    }
    // As the packed argument of a generic function value, where the type
    // argument names `undefined` by another argument (I-889).
    let source = "function f(v: unknown, u: string | undefined): number { const all = <T>(...xs: T[]): number => xs.length; return all(JSON.stringify(v), u); }";
    assert_eq!(widened_texts(source), ["JSON.stringify(v)"]);
    let source = "function f(v: unknown): string { const s = JSON.stringify(v); return s; }";
    assert_eq!(held_names(source), ["s"]);
    let source = "function f(v: number): string { const s = JSON.stringify(v); return s; }";
    assert!(held_names(source).is_empty());
    let source = "function f(v: unknown): string | undefined { return JSON.stringify(v); }";
    assert_eq!(widened_texts(source), ["JSON.stringify(v)"]);
}

/// The array or the tuple that packs a generic function's rest arguments
/// keeps the callee's own types where one of them is a read that may find
/// no value (I-889): the read is widened, for the type argument that names
/// `undefined`, and thrown for one that does not.
#[test]
fn a_generic_calls_packed_rest_keeps_its_callees_types_around_a_missing_read() {
    // A function's own call, and one of a function value, which is a call of
    // a closure with its type arguments.
    let values = [
        (
            "const all = <T>(...xs: REST): number => xs.length;",
            "",
            "all",
        ),
        (
            "",
            "const all = <T>(...xs: REST): number => xs.length; ",
            "all",
        ),
        (
            "",
            "function all<T>(...xs: REST): number { return xs.length; } ",
            "all",
        ),
        (
            "const o = { all: <T>(...xs: REST): number => xs.length };",
            "",
            "o.all",
        ),
        (
            "function g<T>(...xs: REST): number { return xs.length; }",
            "const all = g; ",
            "all",
        ),
    ];
    for (rest, packed) in [("T[]", "T[]"), ("[T, T]", "[T, T]")] {
        for (outer, inner, callee) in values {
            for (arguments, widened) in [("n[0], u", vec!["n[0]"]), ("n[0], n[1]", Vec::new())] {
                let source = format!(
                    "{outer}\nfunction f(n: number[], u: number | undefined): number {{ {inner}return {callee}({arguments}); }}"
                )
                .replace("REST", rest);
                assert_eq!(widened_texts(&source), widened, "{source}");
            }
        }
        for (arguments, widened) in [
            ("n[0], u", vec!["n[0]"]),
            ("u, n[1]", vec!["n[1]"]),
            ("n[0], n[1]", Vec::new()),
        ] {
            let source = format!(
                "function all<T>(...xs: {rest}): number {{ return xs.length; }}\nfunction f(n: number[], u: number | undefined): number {{ return all({arguments}); }}"
            );
            assert_eq!(widened_texts(&source), widened, "{source}");
            let typed_ast = lowered(&source);
            let types: Vec<String> = (0..typed_ast.exprs_len())
                .map(|index| {
                    typed_ast
                        .try_expr(ExprId(u32::try_from(index).unwrap()))
                        .unwrap()
                })
                .filter(|expr| {
                    matches!(
                        expr.kind,
                        TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
                    )
                })
                .map(|expr| expr.ty.to_string())
                .collect();
            assert_eq!(types, [packed], "{source}");
        }
    }
}

/// A call that packs many rest arguments asks of its last argument alone
/// whether the program wrote it, and a `JSON.stringify` asks of its own
/// value whether it may have no text: neither goes over the others.
#[test]
fn many_packed_arguments_and_many_json_texts_are_decided_in_linear_time() {
    grows_linearly(
        |count| {
            let arguments = "n[0], u, ".repeat(count);
            format!(
                "function all<T>(...x: T[]): T[] {{ return x; }}\nfunction f(n: number[], u: number | undefined): void {{ all({arguments}n[1]); }}\n"
            )
        },
        |typed_ast, count| assert_eq!(typed_ast.widened_missing_reads.len(), count + 1),
        2_000,
    );
    grows_linearly(
        |count| {
            many(count / 100, 100, |_| {
                "  out += JSON.stringify(xs.length > 1 ? undefined : r) ?? \"none\";\n".to_owned()
            })
        },
        |typed_ast, count| assert_eq!(typed_ast.widened_missing_reads.len(), count),
        2_000,
    );
}

#[test]
fn a_chain_on_a_read_that_may_miss_and_may_be_null_takes_the_missing_value() {
    // (I-3569, INT-604.) The read a `?.` tests is typed with `undefined`
    // where its own type names `null` alone, whatever holds the read.
    let declared = "interface N { name: string }\ntype S = { k: \"a\" } | { k: \"b\" };\n";
    for (body, expected) in [
        (
            "function f(xs: (N | null)[]): string { return xs[0]?.name ?? \"n\"; }",
            "xs[0]",
        ),
        (
            "function f(r: Record<string, N | null>): string { return r[\"k\"]?.name ?? \"n\"; }",
            "r[\"k\"]",
        ),
        (
            "function f(o: { xs: (N | null)[] }): string { return o.xs[0]?.name ?? \"n\"; }",
            "o.xs[0]",
        ),
        (
            "function f(xs: (N | null)[]): boolean { return xs[0]?.name === \"a\"; }",
            "xs[0]",
        ),
        (
            "function f(xs: (N | null)[]): string | undefined { return xs[0]?.name; }",
            "xs[0]",
        ),
        (
            "function f<T extends N | null>(xs: T[]): string { return xs[0]?.name ?? \"n\"; }",
            "xs[0]",
        ),
        (
            "function f<T extends S>(xs: T[]): boolean { return xs[0]?.k === \"b\"; }",
            "xs[0]",
        ),
    ] {
        let source = format!("{declared}{body}\n");
        assert!(
            widened_texts(&source).iter().any(|text| text == expected),
            "{source}\n{:?}",
            widened_texts(&source)
        );
    }
    let held = format!(
        "{declared}function f(xs: (N | null)[]): string {{ const x = xs[0]; return x?.name ?? \"n\"; }}\n"
    );
    assert_eq!(held_names(&held), ["x"]);
}

#[test]
fn a_read_that_may_be_null_at_a_place_with_no_room_for_undefined_is_left_to_throw() {
    let declared = "interface N { name: string }\n";
    for body in [
        "function f(xs: (N | null)[]): N | null { return xs[0]; }",
        "function f(xs: (N | null)[]): string { const x: N | null = xs[0]; return x?.name ?? \"n\"; }",
        "function f(xs: (N | null)[]): string { return xs[0]!.name; }",
        "function f<T extends N | null>(xs: T[]): T { return xs[0]; }",
    ] {
        let source = format!("{declared}{body}\n");
        assert_eq!(widened_texts(&source), Vec::<String>::new(), "{source}");
        assert_eq!(held_names(&source), Vec::<String>::new(), "{source}");
    }
}

/// Whether each read by an index or a key in `source`, in the order they are
/// written, is typed with `undefined` in the tree.
fn reads_with_undefined(source: &str) -> Vec<bool> {
    let typed_ast = lowered(source);
    let mut reads: Vec<(u32, bool)> = (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter(|expr| matches!(expr.kind, TypedExprKind::IndexAccess { .. }))
        .map(|expr| (expr.span.start, expr.ty.names_undefined()))
        .collect();
    reads.sort_unstable();
    reads.into_iter().map(|(_, with)| with).collect()
}

#[test]
fn a_view_of_a_read_that_may_miss_is_such_a_read_at_each_check_and_place() {
    // (INT-604.) Past an earlier test of the same read that says nothing of
    // a missing value, and at a type parameter's bound with no `?.`.
    for source in [
        "function f(r: Record<string, \"a\" | \"b\">): string { if (r[\"k\"] === \"a\") { return \"a\"; } return r[\"k\"] === \"b\" ? \"b\" : \"n\"; }\n",
        "function f(r: Record<string, string | number>): string { if (typeof r[\"k\"] === \"string\") { return \"s\"; } return typeof r[\"k\"]; }\n",
        "function f(r: Record<string, string | number>): number | undefined { if (typeof r[\"k\"] === \"string\") { return 1; } return r[\"k\"]; }\n",
    ] {
        assert_eq!(reads_with_undefined(source), [true, true], "{source}");
    }
    let source = "interface N { name: string }\nfunction f<T extends N | null>(xs: T[]): void { const y: N | null | undefined = xs[0]; }\n";
    assert_eq!(reads_with_undefined(source), [true]);
    // At a place with no room for `undefined` the view is left to throw.
    let source = "function f(r: Record<string, string | number>): number { if (typeof r[\"k\"] === \"string\") { return 1; } return r[\"k\"]; }\n";
    assert_eq!(reads_with_undefined(source), [true, false]);
}

/// A function that reads arrays TypeScript types `never[]`: `c`, which another
/// name may fill, and the `x` of `m`.
fn of_empty_arrays(body: &str) -> String {
    format!(
        "let g: number | undefined;
function f(w: boolean): unknown {{
  let b: number[] = [];
  const c = (b = []);
  const m = {{ x: [] }};
  b.push(3);
  if (m.x.length > 9) {{ return 0; }}
  {body}
}}
"
    )
}

/// An element of a `never[]` (I-3784) is a read that may find no value at each
/// check and place that takes it, as an element of a `string[]` is.
#[test]
fn an_element_of_a_never_array_may_miss_at_a_check_and_a_place() {
    let read = |text: &str| {
        (
            text.to_string(),
            "never".to_string(),
            "undefined".to_string(),
        )
    };
    for body in [
        "return c[0] ?? 5;",
        "return (c[0]) ?? 5;",
        "return c[0] || 5;",
        "return !c[0];",
        "if (c[0]) { return 1; } return 2;",
        "while (c[0]) { return 1; } return 2;",
        "return c[0] ? 1 : 2;",
        "return typeof c[0];",
        "return c[0] === undefined;",
        "return undefined !== c[0];",
        "return c[0] as number | undefined;",
        "const o: { a?: number } = { a: c[0] }; return o;",
        "const o: (number | undefined)[] = [c[0]]; return o;",
        "const h = (p?: number): unknown => p; return h(c[0]);",
        "const h = (): number | undefined => c[0]; return h;",
        "const h = (p = c[0] ?? 5): unknown => p; return h();",
    ] {
        let source = of_empty_arrays(body);
        assert_eq!(
            widened(&lowered(&source), &source),
            [read("c[0]")],
            "{body}"
        );
    }
    let source = of_empty_arrays("return m.x[0] ?? m.x[1] ?? 5;");
    assert_eq!(
        widened(&lowered(&source), &source),
        [read("m.x[0]"), read("m.x[1]"), read("m.x[0] ?? m.x[1]")]
    );
    let source = of_empty_arrays(
        "const u: never[] | [number] = w ? [] : [1]; if (u.length === 0) { return u[0] ?? 5; } return 1;",
    );
    assert_eq!(widened(&lowered(&source), &source), [read("u[0]")]);
    let source = of_empty_arrays("return (m.x[0] as { v: number })?.v ?? 5;");
    let found = widened(&lowered(&source), &source);
    assert!(found.contains(&read("m.x[0]")), "{found:?}");
    for body in [
        "return (w ? c[0] : 1) ?? 5;",
        "return (w ? 1 : c[0]) ?? 5;",
        "return (w && c[0]) ?? 5;",
        "return (c[0] as number) ?? 5;",
    ] {
        let source = of_empty_arrays(body);
        let found = widened(&lowered(&source), &source);
        assert!(found.contains(&read("c[0]")), "{body}: {found:?}");
    }
}

/// Where no check and no place of `undefined` takes it, such an element is left
/// to throw, and so is one that a local would hold: the local could not tell a
/// missing element from an `undefined` that the array holds (CD-508).
#[test]
fn an_element_of_a_never_array_is_left_to_throw_elsewhere_and_by_a_local() {
    for body in [
        "return String(c[0]);",
        "return `${c[0]}`;",
        "const t: number = c[0]; return t;",
        "c[0]; return 1;",
        "const r = c[0]; return r ?? 5;",
        "let r = c[0]; if (w) { r = c[1]; } return r ?? 5;",
        "const r = w ? c[0] : 1; return r ?? 5;",
        "const r = c[0] as number; return r ?? 5;",
        "const t: number | undefined = w ? c[0] : 1; return t;",
        "let t: number | undefined = 1; t = c[0]; return t;",
        "let t: number | undefined = 1; t &&= c[0]; return t;",
        "let t: number | undefined = 1; t &&= w ? c[0] : 2; return t;",
        "let t: number | undefined = 1; if (t !== undefined) { t &&= c[0]; } return t;",
        "let t; t = c[0]; return t ?? 5;",
    ] {
        let source = of_empty_arrays(body);
        let typed_ast = lowered(&source);
        assert!(held(&typed_ast, &source).is_empty(), "{body}");
        assert!(widened(&typed_ast, &source).is_empty(), "{body}");
    }
    // A place no local is takes it: a captured variable's, and a global's.
    for body in [
        "let t: number | undefined = 1; const h = (): unknown => t; t &&= c[0]; return h;",
        "g = 1; g &&= c[0]; return 1;",
    ] {
        let source = of_empty_arrays(body);
        let typed_ast = lowered(&source);
        assert!(held(&typed_ast, &source).is_empty(), "{body}");
        let found = widened(&typed_ast, &source);
        assert!(found.iter().any(|(text, _, _)| text == "c[0]"), "{body}");
    }
    // A local that holds another read takes none of them later.
    let source =
        of_empty_arrays("const xs: number[] = []; let r = xs[0]; r = c[0]; return r ?? 5;");
    let typed_ast = lowered(&source);
    assert_eq!(held_names(&source), ["r"]);
    let found = widened(&typed_ast, &source);
    assert!(
        found.iter().any(|(text, _, _)| text == "xs[0]"),
        "{found:?}"
    );
    assert!(found.iter().all(|(text, _, _)| text != "c[0]"), "{found:?}");
    // A local that another part may leave missing holds that one alone.
    let source =
        of_empty_arrays("const xs: number[] = []; const r = w ? c[0] : xs[0]; return r ?? 5;");
    let typed_ast = lowered(&source);
    assert_eq!(held_names(&source), ["r"]);
    let found = widened(&typed_ast, &source);
    assert!(
        found.iter().any(|(text, _, _)| text == "xs[0]"),
        "{found:?}"
    );
    assert!(found.iter().all(|(text, _, _)| text != "c[0]"), "{found:?}");
}

/// A missing key of a record of `never` the back end gives as `undefined` with
/// no mark, and takes none there.
#[test]
fn a_key_of_a_never_record_is_not_marked() {
    for read in ["o[\"k\"]", "o.k"] {
        let source =
            format!("function f(o: Record<string, never>): unknown {{ return {read} ?? 5; }}\n");
        assert!(widened(&lowered(&source), &source).is_empty(), "{read}");
    }
}

/// The elements that locals' values may be are found in one walk of each value,
/// of many locals and of one value of many parts.
#[test]
fn elements_of_a_never_array_in_locals_values_are_decided_in_linear_time() {
    grows_linearly(
        |functions| {
            let mut source = String::new();
            for function in 0..functions {
                write!(
                    source,
                    "function f{function}(w: boolean): number {{\n  let b: string[] = [];\n  const c = (b = []);\n"
                )
                .unwrap();
                for index in 0..20 {
                    writeln!(
                        source,
                        "  const r{index} = w ? c[0] : w ? c[1] : 1;\n  if (r{index}) {{ return 1; }}"
                    )
                    .unwrap();
                }
                source.push_str("  return 2;\n}\n");
            }
            source
        },
        |typed_ast, _| assert!(typed_ast.maybe_missing_locals.is_empty()),
        100,
    );
    let parts = "w ? c[0] : ".repeat(60);
    let source = of_empty_arrays(&format!("const r = {parts}1; return r;"));
    assert!(held(&lowered(&source), &source).is_empty());
}
