//! What the audit that closes the full lowering repairs (INT-098, D-1780 to
//! D-1783), through the API: a class's own `name` and `length`, a key of
//! several names off a union with a type parameter, a property a
//! parameter's default lacks, `debugger`, and the forms that failed inside
//! the compiler. The parity crate runs what lowers
//! (`submilli-tsc-contract-parity/tests/lowering/1452` to `1455`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{BinOp, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of `source`, which fails nowhere inside the compiler.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<String> = diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("internal")),
        "{source}\n{messages:#?}"
    );
    messages
}

/// The message of the refusal of `construct`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The kinds of the expressions of `typed_ast`.
fn kinds(typed_ast: &TypedAst) -> Vec<&TypedExprKind> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            let id = ExprId(u32::try_from(index).unwrap());
            &typed_ast.try_expr(id).unwrap().kind
        })
        .collect()
}

/// The strings and the numbers the tree writes.
fn literals(typed_ast: &TypedAst) -> (Vec<&str>, Vec<f64>) {
    let mut strings = Vec::new();
    let mut numbers = Vec::new();
    for kind in kinds(typed_ast) {
        match kind {
            TypedExprKind::String(text) => strings.push(text.as_str()),
            TypedExprKind::Number(number) => numbers.push(*number),
            _ => {}
        }
    }
    (strings, numbers)
}

#[test]
fn a_classs_own_name_and_length_are_read_where_it_declares_no_static_of_the_name() {
    let source = "class A { static name = \"a\"; static length = 9; }\nclass Sub extends A { constructor(a: number, b?: number, c = 1, d = 2) { super(); } }\nclass Rest extends A { constructor(a: number, ...b: number[]) { super(); } }\nclass None extends Rest {}\nconst n = Sub.name;\nconst l = [Sub.length, Rest.length, None.length];\n";
    let typed_ast = lowered(source);
    let (strings, numbers) = literals(&typed_ast);
    assert_eq!(strings, ["a", "Sub"]);
    // The base's initializer, then the parameters before the first with a
    // default or the rest: an optional one counts; none of no constructor.
    let count = |number: f64| {
        let same = |found: &&f64| found.total_cmp(&number).is_eq();
        numbers.iter().filter(same).count()
    };
    assert_eq!((count(9.0), count(2.0)), (1, 2), "{numbers:?}");
    assert!(numbers.starts_with(&[9.0, 2.0, 1.0, 0.0]), "{numbers:?}");
    // Its own static, and the base's through the base, are the globals.
    let typed_ast = lowered(
        "class A { static name = \"a\"; }\nclass C extends A { static name = \"c\"; }\nconst n = [A.name, C.name];\n",
    );
    assert_eq!(literals(&typed_ast).0, ["a", "c"]);
    // A static of another name is inherited, as before.
    let typed_ast =
        lowered("class A { static label = \"a\"; }\nclass C extends A {}\nconst n = C.label;\n");
    assert_eq!(literals(&typed_ast).0, ["a"]);
}

#[test]
fn a_classs_own_name_is_refused_where_the_static_is_of_no_type_it_has() {
    for (declared, used, what) in [
        ("static name = 1;", "B.name", "name"),
        ("static length = \"a\";", "B.length", "length"),
        (
            "static name(): string { return \"a\"; }",
            "B.name()",
            "name",
        ),
        (
            "static length(): number { return 1; }",
            "B.length()",
            "length",
        ),
        (
            "static get length(): string { return \"a\"; }",
            "B.length",
            "length",
        ),
    ] {
        let source =
            format!("class A {{ {declared} }}\nclass B extends A {{}}\nconst n = {used};\n");
        assert_eq!(
            messages(&source),
            [not_lowered(&format!(
                "the static `A.{what}` through `B`, which has its own `{what}`"
            ))],
            "{source}"
        );
        // Through the class that declares it, it lowers.
        lowered(&source.replace("= B.", "= A."));
    }
}

#[test]
fn a_classs_own_name_is_read_at_a_type_that_takes_it() {
    for ty in ["string | undefined", "number | string", "unknown"] {
        let source = format!(
            "class A {{ static name: {ty} = 1; static length: number | null = null; }}\nclass B extends A {{}}\nconst n: {ty} = B.name;\nconst l = B.length ?? 9;\n"
        )
        .replace("undefined = 1", "undefined = undefined");
        let typed_ast = lowered(&source);
        let (strings, numbers) = literals(&typed_ast);
        assert_eq!(strings, ["B"], "{source}");
        assert!(numbers.ends_with(&[0.0, 9.0]), "{source}\n{numbers:?}");
    }
}

#[test]
fn a_classs_own_name_is_held_at_its_statics_type_wherever_that_is_narrowed() {
    for (class, body) in [
        ("static name: string | undefined = \"a\";", "B.name?.length"),
        (
            "static name: string | undefined = \"a\";",
            "B[\"name\"]?.length",
        ),
        (
            "static name: string | undefined = \"a\";",
            "(() => B.name?.length)()",
        ),
        (
            "static name: string | undefined = \"a\"; static f(): unknown { return this.name?.length; }",
            "A.f()",
        ),
        (
            "static name: unknown = 1; static f(): unknown { return this.name?.toString(); }",
            "B.f()",
        ),
        (
            "static get name(): string | string[] { return \"a\"; }",
            "typeof B.name === \"string\" ? B.name.length : 0",
        ),
        ("static length: number | null = 1;", "B.length?.toFixed(1)"),
        ("static length: unknown = 4;", "B.length instanceof A"),
        ("static name: {} = 4;", "B.name"),
    ] {
        lowered(&format!(
            "class A {{ {class} }}\nclass B extends A {{}}\nfunction main(): unknown {{ return {body}; }}\n"
        ));
    }
}

#[test]
fn a_classs_own_name_uses_the_class_where_it_may_not_be_defined_yet() {
    let tests = |typed_ast: &TypedAst| {
        kinds(typed_ast)
            .iter()
            .filter(|kind| matches!(kind, TypedExprKind::InstanceOf { .. }))
            .count()
    };
    let head =
        "class A { static name: string = \"a\"; static f(): string { return this.name; } }\n";
    // By the class's name, a write's too.
    let named = lowered(&format!(
        "{head}function f(): string {{ B.name = \"x\"; return B.name; }}\nclass B extends A {{}}\n"
    ));
    assert_eq!(tests(&named), 2);
    // Through `this`, or in the class itself, it is defined.
    let within = lowered(&format!(
        "{head}class B extends A {{ static g(): string {{ return this.name + B.name; }} }}\n"
    ));
    assert_eq!(tests(&within), 0);
}

#[test]
fn a_static_of_a_base_that_reads_another_types_name_of_its_this_throws_in_a_subclasss_copy_alone() {
    // The subclass's copy is what no call may reach: it refuses nothing.
    for (declared, message) in [
        (
            "static name = 1; static tag(): number { return this.name; }",
            "'name' of class 'B' is its own, not the static of class 'A'",
        ),
        (
            "static name(): number { return 1; } static tag(): number { return this.name(); }",
            "B.name is not a function",
        ),
    ] {
        let source =
            format!("class A {{ {declared} }}\nclass B extends A {{}}\nconst n = A.tag();\n");
        let typed_ast = lowered(&source);
        let thrown = |typed_ast: &TypedAst| {
            literals(typed_ast)
                .0
                .iter()
                .filter(|text| **text == message)
                .count()
        };
        assert_eq!(thrown(&typed_ast), 1, "{source}");
        // With no subclass there is no copy.
        let alone = lowered(&source.replace("class B extends A {}\n", ""));
        assert_eq!(thrown(&alone), 0, "{source}");
    }
}

#[test]
fn a_write_of_a_classs_own_name_throws_and_leaves_the_static() {
    let source = "class A { static name = \"a\"; static w(): void { this.name = \"z\"; } }\nclass B extends A {}\nfunction f(): void { B.name = \"x\"; }\n";
    let typed_ast = lowered(source);
    let message = "Cannot assign to read only property 'name' of class 'B'";
    let thrown = literals(&typed_ast)
        .0
        .into_iter()
        .filter(|text| *text == message)
        .count();
    // The write by the name, and that of the copy of `w` run on `B`.
    assert_eq!(thrown, 2);
}

#[test]
fn a_property_a_parameters_default_lacks_is_read_as_one_that_may_be_absent() {
    for function in [
        "function g({ s, q: { u, t = 0 } } = { s: 1, q: { u: 2 } }): number { return u + t; }",
        "class C { m({ s, q: { u, t = 0 } } = { s: 1, q: { u: 2 } }): number { return u + t; } }",
    ] {
        let typed_ast = lowered(function);
        let reads: Vec<ExprId> = kinds(&typed_ast)
            .into_iter()
            .filter_map(|kind| match kind {
                TypedExprKind::FieldAccess { receiver, name, .. } if name.name == "t" => {
                    Some(*receiver)
                }
                _ => None,
            })
            .collect();
        // An object's, and a function's, which is asked whether it has it.
        assert_eq!(reads.len(), 2, "{function}");
        for receiver in reads {
            let Type::Object { fields, .. } = &typed_ast.try_expr(receiver).unwrap().ty else {
                panic!("{function}");
            };
            let field = fields.get("t").unwrap();
            assert!(field.optional && field.ty.holds_undefined(), "{field:?}");
            assert!(!fields.get("u").unwrap().optional);
        }
        let asked = kinds(&typed_ast)
            .into_iter()
            .filter(|kind| match kind {
                TypedExprKind::Binary {
                    op: BinOp::In, lhs, ..
                } => matches!(
                    &typed_ast.try_expr(*lhs).unwrap().kind,
                    TypedExprKind::String(key) if key == "t"
                ),
                _ => false,
            })
            .count();
        assert_eq!(asked, 1, "{function}");
    }
    // One the type has is read as it is; a nested pattern of one it has not
    // stays refused (INT-460), and so does an inherited member.
    lowered(
        "function g({ q: { u, t = 0 } }: { q: { u: number; t?: number } } = { q: { u: 2 } }): number { return u + t; }",
    );
    assert_eq!(
        messages(
            "function g({ q: { u, z: { w } = { w: 5 } } } = { q: { u: 1 } }): number { return w; }"
        ),
        [not_lowered(
            "the read of `z` in a pattern, of a value of the type `{ u: number; }`"
        )]
    );
    // A name that a string, an array or a function has, or an element: refused.
    // So is a member of JavaScript's that the prelude leaves out (`call`).
    for name in [
        "length",
        "name",
        "slice",
        "push",
        "index",
        "groups",
        "0: z",
        "call",
        "byteOffset",
        "link",
        "stack",
        "toArray",
    ] {
        let source = format!("function g({{ q: {{ {name} = 0 }} }} = {{ q: {{}} }}): void {{}}");
        let read = name.split(':').next().unwrap_or(name);
        assert_eq!(
            messages(&source),
            [not_lowered(&format!(
                "the read of `{read}` in a pattern, of a value of the type `{{}}`"
            ))],
            "{source}"
        );
    }
    // The arrow function of it is TypeScript's TS2339.
    assert_eq!(
        messages("const g = ({ q: { u, t = 0 } } = { q: { u: 2 } }): number => u + t;"),
        ["Property 't' does not exist on type '{ u: number; }'."]
    );
}

#[test]
fn a_key_of_several_names_off_a_union_with_a_type_parameter_reads_no_element() {
    for body in [
        "return m[k];",
        "const { [k]: v } = m; return v;",
        "let v = 0; ({ [k]: v } = m); return v;",
    ] {
        let source = format!(
            "interface I {{ a: number; b: number }}\nfunction f<T extends I>(m: T | I, k: \"a\" | \"b\"): number {{ {body} }}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            !kinds(&typed_ast)
                .iter()
                .any(|kind| matches!(kind, TypedExprKind::IndexAccess { .. })),
            "{source}"
        );
        // A lone type parameter's value is read by the key as it is.
        let typed_ast = lowered(&source.replace("m: T | I", "m: T"));
        assert!(
            kinds(&typed_ast)
                .iter()
                .any(|kind| matches!(kind, TypedExprKind::IndexAccess { .. })),
            "{source}"
        );
    }
    // A method among the names is a method kept as a value (EXT-001).
    assert_eq!(
        messages(
            "function f<T extends { size: number; has: number }>(m: T | Set<string>, k: \"size\" | \"has\"): unknown { return m[k]; }"
        ),
        [not_lowered(
            "the method `has` of the class `Set` read as a value"
        )]
    );
}

#[test]
fn a_debugger_statement_does_nothing() {
    let with =
        lowered("debugger;\nfunction f(): number { debugger; if (f() > 0) debugger; return 1; }\n");
    let without = lowered("function f(): number { if (f() > 0) {} return 1; }\n");
    assert_eq!(kinds(&with).len(), kinds(&without).len());
    // What follows it ends the function as what follows an empty statement.
    assert_eq!(
        messages("function f(n: number): number { if (n > 0) { return 1; } debugger; }\n"),
        messages("function f(n: number): number { if (n > 0) { return 1; } ; }\n")
    );
}

#[test]
fn programs_that_failed_inside_the_compiler_lower_or_end_in_their_errors() {
    // Each an internal failure at INT-098's base.
    for source in [
        // I-605.
        "class X { x = 1; }\nclass Y { y = 2; }\nfunction is(x: unknown): x is X | Y { return x instanceof X || x instanceof Y; }\nclass B { n = 1; }\nclass C extends B { m(): unknown { if (is(this)) { return this.n; } return 0; } }\n",
        // I-779.
        "function outer<X>(xv: X): X { type R = <P0>(x: X) => R; let r0: R | 0 = 0; return xv; }\n",
        // I-2042.
        "interface S { (a: string): string }\nconst g: { m?: S & ((a: number) => string) } = { m: (a: string | number): string => `${a}!` };\nconst r = g.m?.(\"s\");\n",
        // I-2125.
        "type D<X> = 1 extends 2 ? 1 : Pick<{ a: D<X>; x: X }, \"a\" | \"x\">;\nfunction main(): string { function f<T>(q: T): { a: D<T> } { return null!; } return typeof f; }\n",
        // I-2309.
        "type A = Partial<Set<A>>;\n",
        "type A = Readonly<Set<A>>;\nconst a: A = new Set<A>();\n",
    ] {
        lowered(source);
    }
    for (source, error) in [
        // I-668: a narrowed read past a tuple's end, or by a missing name.
        (
            "function f(t: [number, number]): unknown { do { } while (!t[2]); return t[2] ?? 1; }",
            "Tuple type '[number, number]' of length '2' has no element at index '2'.",
        ),
        (
            "function f(xs: (number | string)[]): void { let i = x; if (typeof xs[i] === \"number\") { xs[i] += 1; } }",
            "Cannot find name 'x'.",
        ),
        // I-2126: a default written by another type parameter of the callee.
        (
            "function f<T, U = T>(x: T): U { return null!; }\nconst v = [f<number>(\"a\")];",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        // I-2128.
        (
            "interface GI<T> { u?: Required<R<number>> }\ninterface R<T> extends GI<T> { r: R<T[]>; me: this }",
            "this compiler cannot lower the type `this` to the runtime's typed AST yet",
        ),
        // I-2310: two classes that stop each other through a static getter.
        (
            "class C { static get s() { return [new D(1)]; } }\nclass D<T> { constructor(a = C.s) {} }\nconst q = C.s;",
            "'s' implicitly has return type 'any' because it does not have a return type annotation and is referenced directly or indirectly in one of its return expressions.",
        ),
        (
            "class C { static get s() { return new D(1); } }\nclass D { constructor(a = C.s) {} }\nlet c: C = null!;",
            "'s' implicitly has return type 'any' because it does not have a return type annotation and is referenced directly or indirectly in one of its return expressions.",
        ),
    ] {
        let found = messages(source);
        assert!(
            found.iter().any(|message| message == error),
            "{source}\n{found:#?}"
        );
    }
    // I-2095: a generic function made from another, at a generic type.
    let found = messages(
        "function pipe<A extends unknown[], B>(f: (a: A) => B): (...a: A) => B { return f; }\nfunction id<T>(x: T): T { return x; }\nconst gs: (typeof id)[] = [pipe(id)];\nconst o: { f: typeof id } = { f: pipe(id) };",
    );
    assert!(!found.is_empty());
}

#[test]
fn many_generic_signatures_that_write_recursive_aliases_are_lowered_in_bounded_time() {
    // The aliases synthesized in a signature are kept by the names it
    // writes: each function takes what its own names made, not a walk of
    // all the others'.
    let mut source =
        String::from("type D<X> = 1 extends 2 ? 1 : Pick<{ a: D<X>; x: X }, \"a\" | \"x\">;\n");
    for index in 0..1_000 {
        writeln!(
            source,
            "function o{index}(): string {{ function f<T{index}>(q: T{index}): {{ a: D<T{index}> }} {{ return null!; }} return typeof f; }}"
        )
        .unwrap();
    }
    let start = Instant::now();
    lowered(&source);
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn long_chains_on_a_name_that_is_not_found_are_read_once() {
    // The check gives no link a symbol; asking for each again checked
    // every link below it (three seconds for each of these chains).
    let chain = "?.a".repeat(4_000);
    let source = (0..12)
        .map(|index| format!("x{index} = a{index}{chain};"))
        .collect::<Vec<_>>()
        .join("\n");
    let start = Instant::now();
    assert!(!messages(&source).is_empty());
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(12), "{elapsed:?}");
}

#[test]
fn programs_of_the_upstream_notes_that_wait_for_an_issue_lower() {
    // I-1554 and I-2309, with the validator's acceptance: their parity scripts
    // wait for the issues' ids (INT-479, D-219).
    for source in [
        "function run(ws: (number | undefined)[]): string {\n  for (let r of ws) {\n    r = 5;\n    const g = () => r;\n    return String(g() ?? 4);\n  }\n  return \"\";\n}\nfunction main(): string {\n  return run([undefined]);\n}\n",
        "type A = Readonly<Set<A>>;\nfunction main(): number {\n  const a: A = new Set<A>();\n  return a.size;\n}\n",
    ] {
        lowered(source);
    }
}
