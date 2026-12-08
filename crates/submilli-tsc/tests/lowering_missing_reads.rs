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

use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Span, StmtId, TypedAst};

const FILE: FileId = FileId(3);

fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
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
        // A tuple's element by a key TypeScript reads through its index
        // signature, and a `Uint8Array`'s, a string's, a match group's.
        (
            "function f(t: [number, number], i: number): boolean { return t[i] === undefined; }",
            vec!["t[i]"],
        ),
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
    // A union whose every member declares the name drops the right operand,
    // as TypeScript's facts say it is never taken.
    let declared = "interface A { x: number }\ninterface B { x: number }\n\
        function f(u: A | B): number { return u.x ?? -1; }";
    let typed_ast = lowered(declared);
    assert!(
        !kinds(&typed_ast, declared)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    );
}

#[test]
fn a_local_typed_with_undefined_keeps_the_check_only_where_a_read_is_assigned_to_it() {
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
    let typed_ast = lowered(plain);
    assert!(
        !kinds(&typed_ast, plain)
            .iter()
            .any(|(_, kind)| kind == "NullishCoalesce")
    );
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
    assert!(
        large_time < small_time.saturating_mul(8).max(Duration::from_millis(500)),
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
            // TypeScript's flow analysis of each use stays short.)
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
            assert_eq!(kept, 0, "{count}");
        },
        10,
    );
}

/// A chain of locals each the value of the one before, used many times at
/// its end: each local is decided once.
#[test]
fn a_chain_of_locals_is_decided_once_for_all_its_uses() {
    grows_linearly(
        |count| {
            let mut source = String::from(
                "function g(s: string): void {}\nfunction f(xs: string[]): void {\n  const v0 = xs[0];\n",
            );
            for index in 1..count {
                writeln!(source, "  const v{index} = v{};", index - 1).unwrap();
            }
            let last = count - 1;
            for _ in 0..count {
                writeln!(source, "  g(v{last} ?? \"\");").unwrap();
            }
            source.push_str("}\n");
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
    // Without the read, neither keeps its fallback.
    let source = source.replace("c ? xs[5] : a", "a");
    let typed_ast = lowered(&source);
    let kept = kinds(&typed_ast, &source)
        .iter()
        .filter(|(_, kind)| kind == "NullishCoalesce")
        .count();
    assert_eq!(kept, 0);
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

/// A place TypeScript narrows to `T` by the store takes no missing value
/// (D-768, until INT-141): the read throws there, where nothing would test
/// a later read of the place at `T`.
#[test]
fn a_place_typescript_narrows_by_the_store_takes_no_read() {
    for source in [
        // A member, an element by a literal key or a name, `this`'s. (A
        // logical assignment's held value throws at the store: parity 957.)
        "function f(xs: number[], o: { a: number | undefined }): void { o.a = xs[5]; }",
        "function f(xs: number[], a: (number | undefined)[]): void { a[0] = xs[5]; }",
        "function f(xs: number[], a: (number | undefined)[], i: number): void { a[i] = xs[5]; }",
        "class B { a: number | undefined = 0; }\nclass D extends B { put(xs: number[]): void { this.a = xs[5]; } }",
        // A global, its initializer, a parameter, its written default.
        "let G: number | undefined;\nfunction f(xs: number[]): void { G = xs[5]; }",
        "const XS: number[] = [];\nconst G: number | undefined = XS[5];",
        "function f(xs: number[], p: number | undefined): void { p = xs[5]; }",
        "const DEF: number[] = [];\nfunction f(p: number | undefined = DEF[0]): number { return 0; }",
        // A local a closure captures.
        "function f(xs: number[]): void { let n: number | undefined = xs[5]; const g = () => n; }",
        "function f(xs: number[]): void { let n: number | undefined; const g = () => n; n = xs[5]; }",
    ] {
        assert_eq!(widened_texts(source), Vec::<String>::new(), "{source}");
    }
}

/// A logical assignment of a local that holds a read takes the missing
/// value as its store (D-767), where the target's type names `undefined`
/// or the local holds a read; a global's throws (D-768).
#[test]
fn a_logical_assignment_of_a_local_takes_the_read_as_its_store() {
    for (source, expected) in [
        (
            "function f(xs: number[]): number { let n: number | undefined = 0; n ||= xs[5]; return n === undefined ? 1 : 2; }",
            vec!["n", "xs[5]"],
        ),
        (
            "function f(xs: number[]): number { let n: number | undefined = undefined; n ??= xs[5]; return n ?? 9; }",
            vec!["n", "xs[5]"],
        ),
        (
            "function f(xs: number[]): number { let v = xs[0]; v ||= xs[5]; return v === undefined ? 1 : 2; }",
            vec!["v", "v", "xs[0]", "xs[5]"],
        ),
        // Not where the local's type has no room for `undefined` and it
        // holds nothing, nor for a global, nor where the operator is not
        // the assignment's own.
        (
            "function f(xs: number[]): number { let n: number = 0; n ||= xs[5]; return n; }",
            vec![],
        ),
        (
            "let G: number | undefined = 0;\nfunction f(xs: number[]): void { G ||= xs[5]; }",
            vec![],
        ),
        (
            "function f(xs: number[], a: number | undefined): number { let n: number | undefined = 0; n = a ?? xs[5]; return n === undefined ? 1 : 2; }",
            vec![],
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

/// A value TypeScript narrowed to `never` is no read the row decides: a
/// held value or a local that takes it neither holds nor widens it.
#[test]
fn a_value_narrowed_to_never_is_neither_held_nor_widened() {
    for source in [
        "function f(xs: number[], o: { a?: number }): void { const v = xs[6]; if (v === undefined) { console.log(o.a = v); } }",
        "function f(gs: number[], o: { a?: number }): number | undefined { let v: number | undefined = gs[6]; return v ?? (o.a = v); }",
        "function f(xs: number[], o: { a?: number }): number | undefined { const v = xs[6]; if (v === undefined) { return (o.a = v); } return 0; }",
        "function f(xs: number[]): number | undefined { let w: number | undefined; const v = xs[6]; return v ?? (w = v); }",
        "function f(xs: number[]): void { const v = xs[6]; if (v === undefined) { const w = v; console.log(w); } }",
    ] {
        let typed_ast = lowered(source);
        let names = held(&typed_ast, source)
            .into_iter()
            .map(|(name, _, _)| name)
            .collect::<Vec<_>>();
        assert_eq!(names, ["v"], "{source}");
        assert!(
            widened(&typed_ast, source)
                .iter()
                .all(|(_, written, _)| written != "never"),
            "{source}"
        );
    }
}
