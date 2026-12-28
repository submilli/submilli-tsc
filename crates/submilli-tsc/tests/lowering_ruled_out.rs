//! The values TypeScript rules out by the truth of a `!` (INT-161, D-1046):
//! `!users[id]` is `false` to TypeScript, though the element may be missing. The
//! tree types it, and what it reaches, as the boolean it is; what the program is
//! told stays TypeScript's. What each gives at the run is parity `1160` and
//! `1161`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Span, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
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

fn last_span(source: &str, needle: &str) -> Span {
    let start = u32::try_from(source.rfind(needle).expect("the needle")).unwrap();
    Span::new(FILE, start, start + u32::try_from(needle.len()).unwrap()).unwrap()
}

/// The type the local `name` is declared at.
fn local(typed_ast: &TypedAst, name: &str) -> String {
    (0..typed_ast.stmts_len())
        .map(|index| StmtId(u32::try_from(index).unwrap()))
        .find_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::Const { name: own, ty, .. }
            | TypedStmtKind::Let { name: own, ty, .. }
                if own.name == name =>
            {
                Some(shown(ty))
            }
            _ => None,
        })
        .expect("the local")
}

/// What the expression `text` of `source` is tested as, by each cast of it.
fn tests_of(typed_ast: &TypedAst, source: &str, text: &str) -> Vec<String> {
    let whole = last_span(source, text);
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter(|expr| expr.span == whole)
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Cast {
                check: Some(check), ..
            } => Some(shown(check)),
            _ => None,
        })
        .collect()
}

/// A program with `statements` past a read `u` of a `U` that may be missing.
fn program(statements: &str) -> String {
    format!(
        "type U = {{ id: string }};\nenum E {{ A, B }}\nfunction any(x: unknown): void {{}}\nfunction f(us: Record<string, U>, id: string, n: number, c: boolean, p: U, h: () => string): void {{\n  const u = us[id];\n  const hit = us[id] ?? null;\n  {statements}\n}}\n"
    )
}

#[test]
fn a_negation_of_a_value_that_may_be_missing_is_a_boolean_in_each_local() {
    let mut wrong = Vec::new();
    for (statements, name, ty) in [
        ("const v = !u;", "v", "boolean"),
        ("const v = !!u;", "v", "boolean"),
        ("const v = !hit;", "v", "boolean"),
        ("const v = id && !us[id];", "v", "\"\"|boolean"),
        ("const v = c ? n : !u;", "v", "boolean|number"),
        ("const v = c && !u && id;", "v", "false|string"),
        ("const v = !u || p;", "v", "U|true"),
        // (Of the types the checker gives an `&&`: row `and-falsy-operand`.)
        ("const v = !u && n && id;", "v", "false|number|string"),
        ("let v = !u;", "v", "boolean"),
        ("let v; v = !u;", "v", "unknown"),
        // On from one local to the next, and through a closure's result to none.
        ("const w = !u; const v = w && n;", "v", "false|number"),
        ("const w = !u; const v = w || 5;", "v", "5|true"),
        ("const w = !u; const v = w ? w : 5;", "v", "5|true"),
        // Past a test that leaves TypeScript nothing.
        ("const w = !u; if (w) { const v = w; any(v); }", "v", "true"),
        (
            "const w = !u; if (!w) { const v = w; any(v); }",
            "v",
            "false",
        ),
        // TypeScript's own, where nothing may be missing or stale.
        ("const q = { id: \"a\" }; const v = !q;", "v", "false"),
        ("const q = [n]; const v = !q;", "v", "false"),
        (
            "const q = { id: \"a\" }; const v = id && !q;",
            "v",
            "\"\"|false",
        ),
        ("const v = !E.B;", "v", "false"),
        // Under an assertion, and to the type the operand has.
        ("const v = (!u && n)!;", "v", "false|number"),
        ("const v = (!u && !hit)!;", "v", "boolean"),
        ("const v = !u as false;", "v", "boolean"),
        ("const v = (!u && n) as false;", "v", "false|number"),
        // From a member of the program's, where one took the other boolean.
        (
            "const o: { a: \"\" | false } = { a: !us[id] }; const v = o.a;",
            "v",
            "\"\"|boolean|null|undefined",
        ),
        ("const v: boolean = !u;", "v", "boolean"),
        ("const v = !n;", "v", "boolean"),
    ] {
        let found = local(&lowered(&program(statements)), name);
        if found != ty {
            wrong.push(format!("{statements} {name}: {found}, not {ty}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_function_nothing_but_its_calls_take_gives_and_takes_the_boolean() {
    let mut wrong = Vec::new();
    for (functions, call, ty) in [
        // By its name alone.
        (
            "function g(us: Record<string, U>, id: string) { return id && !us[id]; }",
            "g(us, id)",
            "\"\"|boolean",
        ),
        (
            "function g(on: false) { return on; }",
            "g(!us[id])",
            "boolean",
        ),
        // (On from one to another, declared after it.)
        (
            "function g(on: false) { return k(on); }\nfunction k(on: false) { return on || 5; }",
            "g(!us[id])",
            "number|true",
        ),
        // Of a stated result too; passed as a value, or exported, its result is
        // what it holds of TypeScript's type, and each call is seen as any.
        (
            "function g(us: Record<string, U>, id: string): false | string { return id && !us[id]; }",
            "g(us, id)",
            "boolean|string",
        ),
        (
            "function g(us: Record<string, U>, id: string) { return id && !us[id]; }\nconst t = [g];",
            "g(us, id)",
            "\"\"|boolean|null|undefined",
        ),
        (
            "function g(us: Record<string, U>, id: string) { return id && !us[id]; }\nconst t = { g };",
            "g(us, id)",
            "\"\"|boolean|null|undefined",
        ),
        (
            "export function g(us: Record<string, U>, id: string) { return id && !us[id]; }",
            "g(us, id)",
            "\"\"|boolean|null|undefined",
        ),
        // Inferred of the argument, where the result is the type parameter's.
        (
            "function g<T>(x: T): T { return x; }",
            "g(!us[id])",
            "boolean",
        ),
        (
            "function g<T>(x: T): T[] { return [x]; }",
            "g(!us[id])",
            "boolean[]",
        ),
        (
            "function g<T extends false>(x: T): T { return x; }",
            "g(!us[id])",
            "false",
        ),
        (
            "function g<T>(x: T): T { return x; }",
            "g<false>(!us[id])",
            "false",
        ),
    ] {
        let source = format!(
            "type U = {{ id: string }};\n{functions}\nfunction f(us: Record<string, U>, id: string): void {{\n  const v = {call};\n}}\n"
        );
        let found = local(&lowered(&source), "v");
        if found != ty {
            wrong.push(format!("{functions} {call}: {found}, not {ty}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_value_is_tested_only_where_the_back_end_reads_it_by_the_type_of_its_place() {
    let mut wrong = Vec::new();
    for (statements, value, tested) in [
        // A member, an element, a method's parameter, a closure's result.
        ("const o: { a: false } = { a: !u };", "!u", None),
        ("const o: false[] = [!u];", "!u", None),
        ("const g = (): false => !u;", "!u", None),
        ("const g = (x: false): void => {}; g(!u);", "!u", None),
        ("new Set([!u]);", "!u", None),
        // The library's parameter of a primitive type takes it converted.
        (
            "const w = !u; if (w) { \"abc\".slice(w || n); }",
            "w || n",
            None,
        ),
        // An assertion to a number is checked.
        (
            "\"abc\".slice((c ? !u : n) as number);",
            "(c ? !u : n) as number",
            Some("number"),
        ),
        // A `throw` takes an error alone.
        ("const w = !u; if (w) { throw w; }", "w", Some("never")),
        // Arithmetic computes with what it is, but a `bigint`'s.
        ("const w = !u || n; any(w * 2);", "w", None),
        ("any((!u || n) > 2);", "(!u || n)", None),
        ("const w = (!u && p) || n; any(w * 2);", "w", None),
        ("const w = !u || 1n; any(w * 2n);", "w", Some("1n")),
        ("const w = !u || 1n; any(w + 2n);", "w", Some("1n")),
        // (An object beside it of a read that may find no value is followed.)
        ("const w = (!u && us[\"b\"]) || n; any(w * 2);", "w", None),
        // What a member is read of is found at the run; one called or iterated is
        // tested, and so is a function or an iterable the library takes.
        ("const w = !u || p; any(w.id);", "w", None),
        ("const w = !u || p; any(w.id.length);", "w", None),
        ("const w = !u || id; any(w.trim());", "w", Some("string")),
        (
            "const w = !u || h; [1].map(w);",
            "w",
            Some("(arg0: number, arg1: number, arg2: number[]) => string"),
        ),
        (
            "const w = !u || [n]; Math.max(...w);",
            "w",
            Some("number[]"),
        ),
        (
            "const w = !u || [n]; for (const x of w) {}",
            "w",
            Some("number[]"),
        ),
        ("const w = !u || p; [p].push(w);", "w", None),
        ("const w = !u || p; any(Object.keys(w));", "w", None),
        ("const w = !u || h; any(w());", "w", Some("() => string")),
        ("const w = !u || [n]; any([...w]);", "w", Some("number[]")),
        ("const w = !u || p; any({ ...w });", "w", None),
    ] {
        let source = program(statements);
        let found = tests_of(&lowered(&source), &source, value);
        let tested: Vec<&str> = tested.into_iter().collect();
        if found != tested {
            wrong.push(format!("{statements} {value}: {found:?}, not {tested:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_a_place_is_taken_as_is_no_matter_of_the_functions_before_it() {
    // (The walk asks of each expression in the order of the source, not in one of
    // a table's: an answer depends on those before.)
    let casts = |before: usize| {
        let mut source = String::new();
        for index in 0..before {
            writeln!(source, "function pad{index}(): void {{}}").unwrap();
        }
        let own = source.len();
        source.push_str(&program(
            "const a = (!us[id] && p) || id;\n  const b = (!us[id] && p) || n;\n  any(a + b);\n  any(b * 2);",
        ));
        let typed_ast = lowered(&source);
        (0..typed_ast.exprs_len())
            .map(|index| {
                typed_ast
                    .try_expr(ExprId(u32::try_from(index).unwrap()))
                    .unwrap()
            })
            .filter(|expr| usize::try_from(expr.span.start).unwrap() >= own)
            .map(|expr| {
                let check = match &expr.kind {
                    TypedExprKind::Cast {
                        check: Some(check), ..
                    } => shown(check),
                    _ => String::new(),
                };
                format!("{} {check}", shown(&expr.ty))
            })
            .collect::<Vec<String>>()
    };
    let alone = casts(0);
    assert!(alone.iter().any(|cast| cast == "never "), "{alone:?}");
    for before in 1..=12 {
        assert_eq!(casts(before), alone, "{before} functions before");
    }
}

#[test]
fn a_switch_of_a_value_typescript_rules_out_is_lowered() {
    // (A clause TypeScript finds none of is no reason to refuse it.)
    for clauses in [
        "",
        "case false: n = 1;",
        "case w: n = 1;",
        "default: n = 1;",
    ] {
        lowered(&program(&format!(
            "const w = !u; switch (w) {{ {clauses} }} if (w) {{ switch (w) {{ {clauses} }} }}"
        )));
    }
}

#[test]
fn a_value_of_too_many_types_is_an_unknown() {
    // Beside TypeScript's own: 32 members, and no more.
    let of = |count: usize| {
        let mut statements = String::from("let v: object | false = false;");
        for index in 0..count {
            write!(statements, " v = !u && {{ k{index}: 1 }};").unwrap();
        }
        local(&lowered(&program(&statements)), "v")
    };
    assert_ne!(of(4), "unknown");
    let start = Instant::now();
    // Two guards of each local double what may be left of the one before.
    let mut source = String::from("type U = { id: string };\ninterface K { k: number }\n");
    for index in 0..14 {
        for class in ["T", "S"] {
            writeln!(
                source,
                "class {class}{index} {{ {class}{index}: number = 1; }}\nfunction is{class}{index}(x: unknown): x is {class}{index} {{ return x instanceof {class}{index}; }}"
            )
            .unwrap();
        }
    }
    source.push_str("function f(us: Record<string, U>, k: K): string {\n  let v0: K | false = !us[\"z\"] && k;\n");
    for index in 0..14 {
        writeln!(
            source,
            "  let v{0}: K | false = false; if (isT{index}(v{index})) v{0} = v{index}; else if (isS{index}(v{index})) v{0} = v{index};",
            index + 1
        )
        .unwrap();
    }
    source.push_str("  return String(v14);\n}\n");
    lowered(&source);
    // (Unbounded, this takes minutes.)
    let took = start.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}

#[test]
fn a_program_is_told_what_typescript_says_of_a_negation() {
    // (The type the tree gives it is the lowering's alone.)
    let source = "type U = { id: string };\nfunction f(us: Record<string, U>, id: string): void {\n  const isNew = id && !us[id];\n  const v: number = isNew;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Type 'string | boolean' is not assignable to type 'number'."]
    );
}

#[test]
fn the_values_typescript_rules_out_are_found_in_linear_time() {
    let time = |program: &dyn Fn(usize) -> String, n: usize| {
        let source = program(n);
        let started = Instant::now();
        lowered(&source);
        started.elapsed()
    };
    // Reads of one local; a chain of locals; an operator of many operands; and
    // calls of one function.
    let reads = |n: usize| {
        let mut body = String::from("  const v = !us[\"a\"];\n");
        for _ in 0..n {
            writeln!(body, "  any(v || 5);").unwrap();
        }
        body
    };
    let chain = |n: usize| {
        let mut body = String::from("  const v0 = !us[\"a\"];\n");
        for index in 1..=n {
            writeln!(body, "  const v{index} = v{} || c;", index - 1).unwrap();
        }
        body
    };
    let calls = |n: usize| {
        let mut body = String::from("  function g(on: false | string) { return on || 5; }\n");
        for _ in 0..n {
            writeln!(body, "  any(g(!us[\"a\"]));").unwrap();
        }
        body
    };
    let operands = |n: usize| {
        let mut body = String::from("  const v = !us[\"a\"]");
        for index in 0..n {
            if index % 200 == 0 {
                write!(body, ";\n  const w{index} = !us[\"a\"]").unwrap();
            }
            write!(body, " || !us[\"b\"]").unwrap();
        }
        body.push_str(";\n");
        body
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 4] = [
        ("reads", &reads),
        ("chain", &chain),
        ("calls", &calls),
        ("operands", &operands),
    ];
    for (name, form) in forms {
        let program = |n: usize| {
            format!(
                "function any(x: unknown): void {{}}\nfunction f(us: Record<string, {{ id: string }}>, c: boolean): void {{\n{}}}\n",
                form(n)
            )
        };
        let small = time(&program, 300);
        let large = time(&program, 2_400);
        // 8x the program: a walk of all of it for each part would take 64x.
        assert!(
            large < small * 16 + Duration::from_millis(100),
            "{name}: {small:?} -> {large:?}"
        );
    }
}
