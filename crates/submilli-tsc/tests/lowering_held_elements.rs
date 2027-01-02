//! An element of an empty array in the tree (INT-574, I-3986, I-3779; D-2198 to D-2200): TypeScript
//! types it `never`, and a value that took it in by its other type; the back end reads the value by
//! the type of the tree at a read of a record, a template's part, a key's name, a `?.` and a
//! `throw`. The parity crate runs such programs (`tests/lowering/1511_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::time_limits::time_limit;
use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Span, StmtId, TypedAst};

const FILE: FileId = FileId(3);

/// A value `h` that is an element of an empty array, a number, where TypeScript has a `string`; a
/// `p` of the array of a place that holds `null`; and a `plain` string of an array of strings.
const VALUES: &str = r#"
  let o: (string | number)[] = []; const c = (o = []); o.push(1); const h = w ? c[0]! : "none";
  let q: (string | null)[] = []; const d = (q = []); q.push(null); const p = w ? d[0] : "a";
  const xs: string[] = ["x"]; const plain = w ? xs[0]! : "none";
"#;

/// The typed AST of a function of `body` among [`VALUES`], which must lower.
fn lowered(body: &str) -> (TypedAst, String) {
    let source = format!("function main(w: boolean): string {{{VALUES}  {body}\n}}\n");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    (typed_ast, source)
}

fn text(source: &str, span: Span) -> &str {
    &source[usize::try_from(span.start).unwrap()..usize::try_from(span.end).unwrap()]
}

fn expressions(typed_ast: &TypedAst) -> impl Iterator<Item = &TypedExpr> {
    (0..typed_ast.exprs_len()).map(|index| {
        typed_ast
            .try_expr(ExprId(u32::try_from(index).unwrap()))
            .unwrap()
    })
}

/// The reads that are carried to their type: each one's text, the type that it is read at and the
/// one that it has after.
fn carried(body: &str) -> Vec<(String, String, String)> {
    let (typed_ast, source) = lowered(body);
    // The expression that the temporary `#any` of a sequence holds.
    let held = |expr: &TypedExpr| {
        let TypedExprKind::Sequence { stmts, .. } = &expr.kind else {
            return None;
        };
        let &[StmtId(stmt)] = stmts.as_slice() else {
            return None;
        };
        match &typed_ast.try_stmt(StmtId(stmt)).unwrap().kind {
            TypedStmtKind::Const { name, value, .. } if name.name.as_str().starts_with("#any") => {
                Some(typed_ast.try_expr(*value).unwrap())
            }
            _ => None,
        }
    };
    let is_read = |expr: &TypedExpr| {
        matches!(
            expr.kind,
            TypedExprKind::IndexAccess { .. } | TypedExprKind::FieldAccess { .. }
        )
    };
    let mut carried: Vec<_> = expressions(&typed_ast)
        .filter_map(|expr| {
            let inner = held(expr)?;
            let read = if is_read(inner) { inner } else { held(inner)? };
            // (Of a read of another type than `never`, the one around it.)
            let is_whole = is_read(read)
                && !expressions(&typed_ast)
                    .any(|around| held(around).is_some_and(|inner| std::ptr::eq(inner, expr)));
            is_whole.then(|| {
                let text = text(&source, read.span).to_owned();
                (text, read.ty.to_string(), expr.ty.to_string())
            })
        })
        .collect();
    // (The nodes of a second temporary stay unused where the read is a `never`.)
    carried.dedup();
    carried
}

/// Asserts that the one read of each program that is carried is this one.
fn all_carried(programs: &[(&str, (&str, &str, &str))]) {
    for &(body, (text, read, after)) in programs {
        let expected = (text.to_owned(), read.to_owned(), after.to_owned());
        assert_eq!(carried(body), [expected], "{body}");
    }
}

/// The texts of what the tree converts by JavaScript's `ToString`.
fn converted(body: &str) -> Vec<String> {
    let (typed_ast, source) = lowered(body);
    expressions(&typed_ast)
        .filter(|expr| {
            matches!(
                expr.kind,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    ..
                }
            )
        })
        .map(|expr| text(&source, expr.span).to_owned())
        .collect()
}

/// The types of the temporaries that hold what a `?.` tests.
fn tested(body: &str) -> Vec<String> {
    let (typed_ast, _) = lowered(body);
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            let stmt = typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap();
            match &stmt.kind {
                TypedStmtKind::Const { name, ty, .. }
                    if name.name.as_str().starts_with("#chain") =>
                {
                    Some(ty.to_string())
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_read_of_a_record_that_may_find_such_an_element_takes_any_value() {
    all_carried(&[
        (
            r#"const r = Object.fromEntries([["a", h]]); return String(r["a"]);"#,
            (r#"r["a"]"#, "{} | null", "string"),
        ),
        (
            r#"const r = Object.fromEntries([["a", h]]); return String(r.a);"#,
            ("r.a", "{} | null", "string"),
        ),
        // TypeScript types it `never`, which the back end finds no value to be.
        (
            r#"const r = Object.fromEntries([["a", c[0]!]]); return String(r["a"]);"#,
            (r#"r["a"]"#, "unknown", "never"),
        ),
        // The element is within what the read finds.
        (
            r#"const r = Object.fromEntries([["a", { v: h }]]); return String(r["a"]!.v);"#,
            (r#"r["a"]"#, "{} | null", "{ v: string }"),
        ),
        (
            r#"const r = Object.fromEntries([["a", [h]]]); return String(r["a"]![0]);"#,
            (r#"r["a"]"#, "{} | null", "string[]"),
        ),
        // Each key that the type names may be it.
        (
            r#"const r = { a: h, b: h }; const k = w ? "a" : "b"; return String(r[k]);"#,
            ("r[k]", "{} | null", "string"),
        ),
    ]);
}

#[test]
fn a_read_that_has_room_for_a_missing_key_keeps_it() {
    // (Of a type with no room, a missing key throws as it did: row `missing-value`.)
    all_carried(&[(
        r#"const r = Object.fromEntries([["a", h]]); return String(r["zz"] ?? "d");"#,
        (r#"r["zz"]"#, "unknown", "string | undefined"),
    )]);
    let (typed_ast, source) =
        lowered(r#"const r = Object.fromEntries([["a", h]]); return String(r["zz"] ?? "d");"#);
    let widened: Vec<_> = typed_ast
        .widened_missing_reads
        .keys()
        .map(|id| text(&source, typed_ast.try_expr(*id).unwrap().span))
        .collect();
    assert_eq!(widened, [r#"r["zz"]"#]);
}

#[test]
fn a_pattern_reads_a_record_as_a_member_does() {
    all_carried(&[
        (
            r#"const { a } = Object.fromEntries([["a", h]]); return String(a);"#,
            ("a", "unknown", "string | undefined"),
        ),
        (
            r#"const { a: x = "d" } = Object.fromEntries([["a", h]]); return String(x);"#,
            (r#"a: x = "d""#, "unknown", "string | undefined"),
        ),
        (
            r#"let y = h; ({ a: y } = Object.fromEntries([["a", h]])); return String(y);"#,
            ("a: y", "{} | null", "string"),
        ),
        (
            r#"const { a: { v } } = Object.fromEntries([["a", { v: h }]]); return String(v);"#,
            ("a: { v }", "{} | null", "{ v: string }"),
        ),
    ]);
}

#[test]
fn an_index_by_such_an_element_reads_a_never() {
    all_carried(&[(
        r#"const m: Record<"a" | "b", number> = { a: 1, b: 2 }; let ks: ("a" | "b")[] = []; const e = (ks = []); ks.push("a"); let n = 0; for (const k of e) n += m[k]; return String(n);"#,
        ("m[k]", "unknown", "never"),
    )]);
}

#[test]
fn other_reads_are_as_they_were() {
    for body in [
        // A field that the type declares, an element of an array: the back end tests neither.
        "const r = { a: h }; return String(r.a) + String(c[0]) + String([h][0]);",
        // A key that may name any member: the checker asks no place of what the holder gives it,
        // so the back end's test is all there is (I-4319).
        r#"const r = Object.fromEntries([["a", h]]); let s = ""; for (const k in r) { const t: string = r[k]; s += t; } return s;"#,
        r#"const r = Object.fromEntries([["a", h]]); const k = "a"; const { [k]: a } = r; return String(a);"#,
        r#"const r = Object.fromEntries([["a", c[0]!]]); const k: string = "a"; const n: number = r[k]; return String(n);"#,
        r#"const r: Record<string, never> = {}; const { zz } = r; return String(r["zz"] === undefined) + String(zz === undefined);"#,
        // No element of an empty array.
        r#"const r = Object.fromEntries([["a", plain]]); const { a } = r; return String(r["a"]) + r.a + String(a);"#,
        r#"const r = { a: plain, b: plain }; const k = w ? "a" : "b"; return String(r[k]);"#,
        // An array of no element's type is of it, whatever it holds.
        r#"const r = Object.fromEntries([["a", c]]); return String(r["a"]!.length);"#,
        // Another member of the record's source.
        r#"const s = { x: h, y: Object.fromEntries([["a", plain]]) }; return String(s.y["a"]);"#,
    ] {
        assert_eq!(carried(body), [], "{body}");
    }
}

#[test]
fn a_text_is_converted_where_it_may_be_such_an_element() {
    for (body, texts) in [
        ("return `${h}`;", vec!["h"]),
        ("return `${(h)}`;", vec!["(h)"]),
        ("return `${p?.trim()}`;", vec!["p?.trim()"]),
        ("return `${plain}`;", vec![]),
        ("return `${h + \"x\"}`;", vec![]),
    ] {
        assert_eq!(converted(body), texts, "{body}");
    }
    // A key's name.
    for (body, texts) in [
        (
            "const r: Record<string, number> = {}; r[h] = 1; return \"\";",
            vec!["h"],
        ),
        ("const r = { [h]: 1 }; return \"\";", vec!["h"]),
        (
            "const r: Record<string, number> = {}; r[plain] = 1; return \"\";",
            vec![],
        ),
        ("const r = { [plain]: 1 }; return \"\";", vec![]),
    ] {
        assert_eq!(converted(body), texts, "{body}");
    }
}

#[test]
fn a_chain_tests_such_an_element_for_what_its_holder_has() {
    for (body, types) in [
        (
            "return String(p?.length);",
            vec!["\"a\" | null | undefined"],
        ),
        (
            "const r = { p }; return String(r.p?.length);",
            vec!["string | null"],
        ),
        // The holder has no `null`.
        ("return String(h?.toString());", vec![]),
        ("return String(plain?.length);", vec![]),
    ] {
        assert_eq!(tested(body), types, "{body}");
    }
}

#[test]
fn a_shorthand_pattern_keeps_its_missing_key_to_its_name() {
    // The back end knows a local that may be missing by the span of its name: no temporary that
    // carries the read is of it.
    let (typed_ast, source) =
        lowered(r#"const { zz } = Object.fromEntries([["a", h]]); return String(zz ?? "d");"#);
    let missing: Vec<_> = typed_ast.maybe_missing_locals.keys().collect();
    assert_eq!(missing.len(), 1);
    for index in 0..typed_ast.stmts_len() {
        let stmt = typed_ast
            .try_stmt(StmtId(u32::try_from(index).unwrap()))
            .unwrap();
        if let TypedStmtKind::Const { name, .. } = &stmt.kind
            && name.name.as_str().starts_with("#any")
        {
            assert!(!typed_ast.maybe_missing_locals.contains_key(&name.span));
            assert_eq!(text(&source, name.span), "");
        }
    }
}

#[test]
fn an_element_of_an_array_that_its_readers_type_is_read_as_one() {
    let body = r#"const z = { x: [] }; (z.x as (string | number)[]).push(1); const g = w ? z.x[0]! : "a"; const r = Object.fromEntries([["a", g]]); return `${g}` + String(r["a"]);"#;
    all_carried(&[(body, (r#"r["a"]"#, "{} | null", "string"))]);
    assert_eq!(converted(body), ["g"]);
}

#[test]
fn an_element_that_may_be_undefined_is_read_at_a_type_with_room_for_it() {
    // By the property that the literal declares, and by the record's index signature.
    let undefined = "let u: (string | undefined)[] = []; const e = (u = []); u.push(undefined); const g = w ? e[0] : \"a\"; let y = g;";
    for (program, text) in [
        (
            r#"({ q: { a: y } } = { q: Object.fromEntries([["a", g]]) }); return String(y);"#,
            "a: y",
        ),
        (
            r#"({ a: y } = Object.fromEntries([["a", g]])); return String(y);"#,
            "a: y",
        ),
    ] {
        let body = format!("{undefined} {program}");
        let (_, read, _) = carried(&body).pop().unwrap();
        assert_eq!(read, "unknown", "{text}");
    }
}

#[test]
fn a_string_key_of_a_pattern_is_converted_where_it_may_be_such_an_element() {
    let record = "const s: string = \"a\"; const e = w ? c[0]! : s; const m: Record<string, number> = {}; const { [KEY]: x } = m; return String(x ?? 0);";
    assert_eq!(converted(&record.replace("KEY", "e")), ["e"]);
    assert!(converted(&record.replace("KEY", "plain")).is_empty());
}

#[test]
fn a_thrown_element_is_tested_to_be_an_error() {
    let thrown = |body: &str| {
        let (typed_ast, _) = lowered(body);
        (0..typed_ast.stmts_len())
            .filter_map(|index| {
                let id = StmtId(u32::try_from(index).unwrap());
                match typed_ast.try_stmt(id).unwrap().kind {
                    TypedStmtKind::Throw { value } => Some(typed_ast.try_expr(value).unwrap()),
                    _ => None,
                }
            })
            .map(|expr| {
                let is_cast = matches!(expr.kind, TypedExprKind::Cast { .. });
                (expr.ty.to_string(), is_cast)
            })
            .collect::<Vec<_>>()
    };
    let error = |is_cast| [("Error".to_owned(), is_cast)];
    assert_eq!(thrown("throw c[0]!;"), error(true));
    let errors = "let er: (Error | string)[] = []; const ec = (er = []); er.push(\"x\");";
    assert_eq!(
        thrown(&format!("{errors} throw w ? ec[0]! : new Error(\"m\");")),
        error(true)
    );
    assert_eq!(thrown(r#"throw new Error("x");"#), error(false));
    assert_eq!(
        thrown(r#"const s: string = "a"; if (typeof s === "string") { return s; } throw s;"#),
        [("never".to_owned(), false)]
    );
}

#[test]
fn a_program_with_an_error_keeps_its_errors_alone() {
    let body = r#"const r = Object.fromEntries([["a", h]]); const n: number = plain; return String(r["a"]) + `${h}` + String(p?.length);"#;
    let source = format!("function main(w: boolean): string {{{VALUES}  {body}\n}}\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<_> = diagnostics
        .iter()
        .map(|error| error.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["Type 'string' is not assignable to type 'number'."]
    );
}

/// Lowers the program of `build` of `count` uses of a value that may be such an element, and of one
/// that may not: the first in well under four times the time of the second, whose work its own is
/// (it grows faster than the source, by the flow of what they assign).
fn takes_little_more(build: impl Fn(&str) -> String) {
    let time = |value: &str| {
        let body = build(value);
        let start = Instant::now();
        let _ = lowered(&body);
        start.elapsed()
    };
    let (plain, held) = (time("plain"), time("h"));
    let least = Duration::from_millis(500);
    let slower = time_limit(least).saturating_sub(least);
    let limit = plain.saturating_mul(4).max(least).saturating_add(slower);
    assert!(
        held < limit,
        "{held:?}, and {plain:?} of a value of no such array"
    );
}

/// `part` for each number up to `count`.
fn each(count: usize, part: impl Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, index| {
        write!(all, "{}", part(index)).unwrap();
        all
    })
}

#[test]
fn many_reads_of_a_record_take_little_more_work() {
    takes_little_more(|value| {
        let reads = each(600, |_| r#" s += String(r["a"]);"#.to_owned());
        format!(r#"const r = Object.fromEntries([["a", {value}]]); let s = "";{reads} return s;"#)
    });
}

#[test]
fn a_large_pattern_takes_little_more_work() {
    takes_little_more(|value| {
        let members = each(800, |n| format!("a{n}: {value}, "));
        let names = each(800, |n| format!("a{n}: x{n}, "));
        let keys = each(800, |n| format!("[k{n}]: y{n}, "));
        let declared = each(800, |n| format!("const k{n} = \"a{n}\"; "));
        format!(
            "{declared}const r = {{ {members} }}; const {{ {names} }} = r; const {{ {keys} }} = r; return String(x0);"
        )
    });
}

#[test]
fn a_long_chain_takes_little_more_work() {
    takes_little_more(|value| {
        // (A value that is no `string` has no `trim`; `p` is TypeScript's `string`.)
        let value = if value == "h" { "p" } else { value };
        format!("return `${{{value}{}}}`;", "?.trim()".repeat(150))
    });
}
