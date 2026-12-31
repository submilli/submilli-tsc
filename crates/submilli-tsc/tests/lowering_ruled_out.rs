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

/// The type of the local `v` of `functions`, or of the function `take` they give a
/// value to where they have none. An `@` declares a `done` that no longer is what
/// TypeScript types it.
fn taken_by(functions: &str) -> String {
    let functions = functions.replace(
        '@',
        "let done = false; const set = () => { done = true; }; set();",
    );
    let taken = if functions.contains(" v = ") || functions.contains(" v: ") {
        "w"
    } else {
        "v"
    };
    let source = format!("function take(c: boolean): void {{ const {taken} = c; }}\n{functions}\n");
    local(&lowered(&source), "v")
}

#[test]
fn a_type_parameter_is_named_where_it_is_in_scope_alone() {
    // (I-3206: a place out of the function named its type parameter.)
    let nested = format!("{}one{}", "[".repeat(150), "]".repeat(150));
    let deep = format!("function f<T>(one: T): void {{ @ take(!done || {nested}); }}");
    let mut wrong = Vec::new();
    for (functions, ty) in [
        // The parameter of a function called by its name (I-3206).
        (
            "function f<T>(items: T[]): void { @ take(!done || [...[items]]); }",
            "boolean|unknown[][]",
        ),
        (
            "function f<T>(items: T[], ok: true): void { take(ok || [...items]); }\nfunction g(o: { n: number }[]): boolean { return !o[7]; }",
            "boolean|unknown[]",
        ),
        (
            "class C<T> { f(items: T[]): void { @ take(!done || [...items]); } }",
            "boolean|unknown[]",
        ),
        (
            "class C<T> { f(items: T[]): void { @ take(!done || [this]); } }",
            "C<unknown>[]|boolean",
        ),
        (
            "const f: <T>(items: T[]) => void = (items) => { @ take(!done || [...items]); };",
            "boolean|unknown[]",
        ),
        // One nested past the checker's limit of an instantiation, 100.
        (&deep, "unknown"),
        // Of no type parameter, though a function around it has one.
        (
            "function f<T>(items: number[], one: T): void { @ take(!done || [...items]); }",
            "boolean|number[]",
        ),
        (
            "class C { f(): void { @ take(!done || [this]); } }",
            "C[]|boolean",
        ),
        // In scope: a function in the generic one.
        (
            "function f<T>(items: T[]): void { @ take(true); function own(c: boolean): void { const v = c; } own(!done || [...items]); }",
            "T[]|boolean",
        ),
        (
            "function f<T>(items: T[]): void { @ take(true); const v: boolean = !done || [...items]; }",
            "T[]|boolean",
        ),
        // Out of an inner generic function, in scope of the outer one alone.
        (
            "function f<T>(items: T[]): void { take(true); let v: boolean = false; function inner<U>(own: U[]): void { @ v = !done || [...items]; v = !done || [...own]; } inner(items); }",
            "T[]|boolean|unknown[]",
        ),
        // A variable of the script.
        (
            "let kept: boolean = false;\nfunction f<T>(items: T[]): void { @ kept = !done || [...items]; }\nfunction g(): void { const v = kept; }",
            "boolean|unknown[]",
        ),
        // A value of a type parameter itself, and a function that takes one.
        (
            "function f<T>(one: T): void { @ take(!done || one); }",
            "unknown",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || ((x: T) => x)); }",
            "unknown",
        ),
        // An object and a function that name none, in the methods of any class; and
        // one of the type the place states, which it has.
        (
            "class C { f(): void { @ take(!done || { n: 1 }); } }",
            "boolean|{ n: number }",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || (() => 1)); }",
            "() => number|boolean",
        ),
        (
            "type G = boolean | { n: unknown };\nfunction give(c: G): void { const v = c; }\nfunction f<T>(n: T): void { @ take(true); give(!done || { n }); }",
            "G",
        ),
        // A read of a place that one like it may have gone to, elsewhere.
        (
            "interface I { on: true }\nfunction f<T>(items: T[], i: I): void { @ i.on = !done || [...items]; }\nfunction g(i: I): void { const v = i.on || 6; }",
            "6|true|unknown[]",
        ),
    ] {
        let found = taken_by(functions);
        if found != ty {
            wrong.push(format!("{functions}: {found}, not {ty}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_type_parameter_that_a_signature_alone_names_is_out_of_scope_too() {
    // (In what a predicate tells, and in the default and the constraint of a type
    // parameter of the function's own.)
    let mut wrong = Vec::new();
    for (functions, ty) in [
        (
            "function f<T>(is: (x: unknown) => x is T): void { @ take(!done || is); }",
            "(arg0: unknown) => boolean|boolean",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || [<U = T>(): U[] => []]); }",
            "(<U = unknown>() => U[])[]|boolean",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || (<U extends T>(): number => 1)); }",
            "unknown",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || [<K extends keyof T>(k: K): string => typeof one[k]]); }",
            "unknown",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || (<U extends string>(u: U): U => u)); }",
            "<U extends string>(arg0: U) => U|boolean",
        ),
        // A constraint of an operator over the function's own, which names none.
        (
            "class C { f(): void { @ take(!done || (<U, K extends keyof U>(u: U, k: K): U[K] => u[k])); } }",
            "<U, K extends keyof U>(arg0: U, arg1: K) => U[K]|boolean",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || (<A extends string, B extends `x${A}`>(a: A, b: B): A => a)); }",
            "<A extends string, B extends `x${A}`>(arg0: A, arg1: B) => A|boolean",
        ),
        (
            "function f<T>(one: T): void { @ take(!done || (<U, W extends Partial<U>>(u: U, w: W): U => u)); }",
            "<U, W extends Partial<U>>(arg0: U, arg1: W) => U|boolean",
        ),
    ] {
        let found = taken_by(functions);
        if found != ty {
            wrong.push(format!("{functions}: {found}, not {ty}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_type_of_many_parts_that_names_no_type_parameter_is_kept() {
    // (600 members: of a union of literals, which is not walked, and of an object
    // type, past the walk's bound.)
    let stale = "let done = false; const set = () => { done = true; }; set();";
    let codes: Vec<String> = (0..600).map(|index| format!("\"k{index}\"")).collect();
    let members: Vec<String> = (0..600)
        .map(|index| format!("m{index}: (x: number) => number"))
        .collect();
    let members = members.join("; ");
    for (stated, given) in [
        (codes.join(" | "), "(): Many => \"k1\""),
        (format!("{{ {members}}}"), "(): Many => many"),
    ] {
        for function in ["class C { f", "function g<T>(one: T): void { function f"] {
            let source = format!(
                "type Many = {stated};\nfunction act(call: boolean | (() => Many)): string {{ const v = call; return typeof v === \"function\" ? typeof v() : \"none\"; }}\n{function}(many: Many): string {{ {stale} return act(!done || ({given})); }} }}\n"
            );
            assert_eq!(
                local(&lowered(&source), "v"),
                "() => Many|boolean",
                "{function}"
            );
        }
    }
    // One that names one past the bound is an `unknown`.
    let object: Vec<String> = (0..600)
        .map(|index| format!("m{index}: () => {index}"))
        .collect();
    let object = object.join(", ");
    let source = format!(
        "function take(c: boolean): void {{ const v = c; }}\nfunction f<T>(one: T): void {{ {stale} const many = {{ {object}}}; take(!done || {{ last: [one], many }}); }}\n"
    );
    assert_eq!(local(&lowered(&source), "v"), "unknown");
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
    // Values out of generic functions, each into one variable and one member.
    let generics = |n: usize| {
        let mut body = String::from(
            "  let v: boolean = false;\n  const o: { on: boolean } = { on: false };\n",
        );
        for index in 0..n {
            writeln!(
                body,
                "  function g{index}<T>(x: T): void {{ v = !us[\"a\"] && [x]; o.on = !us[\"a\"] && [x]; }}"
            )
            .unwrap();
        }
        body
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 5] = [
        ("reads", &reads),
        ("chain", &chain),
        ("calls", &calls),
        ("operands", &operands),
        ("generics", &generics),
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
