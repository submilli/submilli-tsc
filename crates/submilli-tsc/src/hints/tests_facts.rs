//! Tests of the facts of upstream's hints that ours took (DIA-008): what the
//! goldens of the advice (`tests/goldens/advice.txt`) do not show, which is
//! where a note must not be, its related location, and its cost.

use std::time::{Duration, Instant};

use super::tests::structured;
use crate::diagnostic::{Diagnostic, Help};

/// The notes of the errors of `code` in `source`, each error's joined.
fn notes(source: &str, code: &str) -> Vec<String> {
    of(source, code).iter().map(noted).collect()
}

fn of(source: &str, code: &str) -> Vec<Diagnostic> {
    structured(source)
        .into_iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .collect()
}

fn noted(diagnostic: &Diagnostic) -> String {
    let notes: Vec<&str> = diagnostic
        .help
        .iter()
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    notes.join("\n")
}

/// The texts of the related locations of the one error of `code`, each with
/// its message.
fn related(source: &str, code: &str) -> Vec<(String, String)> {
    let found = of(source, code);
    assert_eq!(found.len(), 1, "{found:#?}");
    found[0]
        .related
        .iter()
        .map(|one| {
            let (start, end) = (one.span.start as usize, one.span.end as usize);
            (source[start..end].to_string(), one.message.clone())
        })
        .collect()
}

const OUTSIDE: &str = "is known to be outside this function";
const BEFORE: &str = "is known to be before an assignment";

/// `body` in a function of a parameter `x` that is checked at its start and
/// assigned at its end.
fn checked(body: &str) -> String {
    format!(
        "function each(f: () => void): void {{ f(); }}\nfunction next(): string | null {{ return null; }}\nfunction f(x: string | null, b: boolean): void {{\n  if (x === null) {{ return; }}\n  {body}\n  x = null;\n}}\n"
    )
}

#[test]
fn a_read_in_a_function_names_the_check_around_it() {
    for body in [
        "each(() => { console.log(x.length); });",
        "each(function () { console.log(x.length); });",
        "each(() => { each(() => { console.log(x.length); }); });",
        "const o = { read(): number { return x.length; } }; o.read();",
        "const o = new (class { read(): number { return x.length; } })(); o.read();",
    ] {
        let found = notes(&checked(body), "TS18047");
        assert_eq!(found.len(), 1, "{body}");
        assert!(found[0].contains(OUTSIDE), "{body}: {found:?}");
    }
    // (TypeScript names no value in parentheses.)
    let found = notes(
        &checked("each(() => { console.log((x).length); });"),
        "TS2531",
    );
    assert!(found[0].contains(OUTSIDE), "{found:?}");
}

#[test]
fn a_read_in_a_function_that_no_check_is_around_names_none() {
    for body in [
        // Declared functions are there before the check.
        "function g(): number { return x.length; } g();",
        "function g(): void { each(() => { console.log(x.length); }); } g();",
        // Only some of the ways to the function check it.
        "if (b) { x = next(); } each(() => { console.log(x.length); });",
        // It is assigned between the check and the function.
        "x = next(); each(() => { console.log(x.length); });",
    ] {
        let found = notes(&checked(body), "TS18047");
        assert_eq!(found.len(), 1, "{body}");
        assert!(!found[0].contains(OUTSIDE), "{body}: {found:?}");
    }
}

#[test]
fn a_read_after_an_assignment_names_it() {
    let source = checked("x = next();\n  console.log(b, x.length);");
    assert!(notes(&source, "TS18047")[0].contains(BEFORE));
    assert_eq!(
        related(&source, "TS18047"),
        [(
            "x".to_string(),
            "`x` may have another value from here on".to_string()
        )]
    );
    // An object on the way to the value is assigned.
    let path = "interface Box { v: string | null }\nfunction make(): Box { return { v: null }; }\nfunction f(o: Box): void {\n  if (o.v === null) { return; }\n  o = make();\n  console.log(o.v.length);\n}\n";
    assert!(notes(path, "TS18047")[0].contains(BEFORE));
    assert_eq!(related(path, "TS18047")[0].0, "o");
}

#[test]
fn a_value_that_an_assignment_gave_is_known_as_a_checked_one_is() {
    let source = "function each(f: () => void): void { f(); }\nlet x: string | null = \"a\";\neach(() => { console.log(x.length); });\nx = null;\nconsole.log(x.length);\n";
    let found = notes(source, "TS18047");
    assert!(found[0].contains(OUTSIDE), "{found:?}");
    assert!(found[1].contains(BEFORE), "{found:?}");
}

#[test]
fn a_read_after_an_assignment_that_ended_no_check_names_none() {
    for body in [
        // Another way comes to the read.
        "if (b) { x = next(); } console.log(x.length);",
        "while (b) { x = next(); } console.log(x.length);",
    ] {
        let found = notes(&checked(body), "TS18047");
        assert_eq!(found.len(), 1, "{body}");
        assert!(!found[0].contains(BEFORE), "{body}: {found:?}");
    }
    let unchecked = "function next(): string | null { return null; }\nlet x = next();\nx = next();\nconsole.log(x.length);\n";
    assert!(!notes(unchecked, "TS18047")[0].contains(BEFORE));
}

#[test]
fn an_assignment_in_the_function_is_the_cause_there() {
    for (body, assigned) in [
        ("each(() => { x = next(); console.log(x.length); });", true),
        (
            "each(() => { if (x === null) { return; } x = next(); console.log(x.length); });",
            true,
        ),
        (
            "each(() => { x = next(); each(() => { console.log(x.length); }); });",
            false,
        ),
        (
            "each(() => { if (b) { x = next(); } console.log(x.length); });",
            false,
        ),
        (
            "each(() => { if (b) { x = \"longer\"; } console.log(x.length); });",
            false,
        ),
        (
            "each(() => { for (const s of [\"b\"]) { x = s; } console.log(x.length); });",
            false,
        ),
        (
            "each(() => { if (b) { x = \"c\"; } each(() => { console.log(x.length); }); });",
            false,
        ),
    ] {
        let found = notes(&checked(body), "TS18047");
        assert_eq!(found.len(), 1, "{body}");
        // (A `const` before the function would hold the older value.)
        assert!(!found[0].contains(OUTSIDE), "{body}: {found:?}");
        assert_eq!(found[0].contains(BEFORE), assigned, "{body}: {found:?}");
    }
}

#[test]
fn a_write_in_a_function_is_checked_there() {
    let source = "function each(f: () => void): void { f(); }\nfunction f(n: number | null): void {\n  if (n === null) { return; }\n  each(() => { n += 1; });\n  n = null;\n}\n";
    let found = notes(source, "TS18047");
    assert!(
        found[0].contains("in the function itself, around the write"),
        "{found:?}"
    );
    assert!(!found[0].contains("into a `const`"), "{found:?}");
}

#[test]
fn the_repairs_of_this_module_have_no_error() {
    for (source, repaired) in [
        // The cast that reads what a callback assigned.
        (
            "let best: { n: number } | null = null;\n[1].forEach((n) => { best = { n }; });\nconsole.log(best?.n);\n",
            "let best: { n: number } | null = null;\n[1].forEach((n) => { best = { n }; });\nconsole.log((best as { n: number } | null)?.n);\n",
        ),
        (
            "class A { readonly id: number = 1; }\nclass B { id: number = 1; }\nfunction f(v: A | B): void { v.id = 2; }\nf(new B());\n",
            "class A { readonly id: number = 1; }\nclass B { id: number = 1; }\nfunction f(v: A | B): void { if (v instanceof B) { v.id = 2; } }\nf(new B());\n",
        ),
        (
            "function f<V>(v: V | string): void { console.log(\"a\" in v); }\nf(1);\n",
            "function f<V>(v: V | string): void { if (typeof v === \"object\" && v !== null) { console.log(\"a\" in v); } }\nf(1);\n",
        ),
        (
            "function f(v: (() => void) | string): void { console.log(\"a\" in v); }\nf(\"\");\n",
            "function f(v: (() => void) | string): void { if (typeof v === \"function\") { console.log(\"a\" in v); } }\nf(\"\");\n",
        ),
    ] {
        let of_types = |source: &str| -> Vec<String> {
            structured(source)
                .iter()
                .map(|one| one.code.to_string())
                .filter(|code| code.starts_with("TS"))
                .collect()
        };
        assert_eq!(of_types(source).len(), 1, "{source}");
        assert!(of_types(repaired).is_empty(), "{repaired}");
    }
}

#[test]
fn an_object_assigned_in_a_branch_of_the_function_is_no_value_of_before() {
    for assigned in [
        "for (const s of xs) { o.v = s; }",
        "if (xs.length > 0) { o = { v: \"q\" }; }",
    ] {
        let source = format!(
            "interface Box {{ v: string | null }}\nfunction each(f: () => void): void {{ f(); }}\nfunction f(o: Box, xs: string[]): void {{\n  if (o.v === null) {{ return; }}\n  each(() => {{ {assigned} console.log(o.v.length); }});\n}}\n"
        );
        let found = notes(&source, "TS18047");
        assert_eq!(found.len(), 1, "{assigned}");
        assert!(!found[0].contains(OUTSIDE), "{assigned}: {found:?}");
    }
}

#[test]
fn a_test_before_in_is_one_that_a_value_may_pass() {
    for (declared, expected) in [
        (
            "i: typeof K | string",
            "`if (typeof i === \"function\") { … }`",
        ),
        (
            "i: (keyof D & string) | { a: 1 }",
            "`if (typeof i === \"object\" && i !== null) { … }`",
        ),
        ("i: keyof D & string", "`i.includes(part)`"),
        ("i: keyof D", "test what it is with `typeof i`"),
        // (What a caller chooses may be `null`, where no bound is asked.)
        (
            "i: T | { a: 1 }",
            "`if (typeof i === \"object\" && i !== null) { … }`",
        ),
        ("i: T | number", "test what it is with `typeof i`"),
    ] {
        let source = format!(
            "class K {{ a = 1; }}\nfunction f<D extends {{ a: number }}, T extends string>({declared}): boolean {{ return \"a\" in i; }}\nconsole.log(new K(), f);\n"
        );
        let found = notes(&source, "TS2322");
        assert!(found[0].contains(expected), "{declared}: {found:?}");
    }
}

/// The notes that walk have an allowance of their own: a program that spends
/// it keeps the repairs of every error.
#[test]
fn a_spent_allowance_of_the_facts_leaves_the_repairs() {
    let members: String = (0..31).map(|at| format!("m{at}: string; ")).collect();
    let types: Vec<String> = (0..32)
        .map(|at| {
            let readonly = if at % 2 == 0 { "readonly " } else { "" };
            format!("{{ {members}{readonly}x: number; t{at}?: 1 }}")
        })
        .collect();
    let source = format!(
        "function f(u: {}): void {{ {} }}\nfunction g(s: string | null): void {{ {} }}\n",
        types.join(" | "),
        "u.x = 1;\n".repeat(600),
        "console.log(s.length);\n".repeat(20)
    );
    let found = of(&source, "TS18047");
    assert_eq!(found.len(), 20);
    assert!(found.iter().all(|one| one.help.len() >= 3));
}

#[test]
fn a_variable_of_another_clause_names_its_declaration() {
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let x = 1;\n      return x;\n    default:\n      return x;\n  }\n}\n";
    assert_eq!(
        related(source, "TS2454"),
        [(
            "x".to_string(),
            "`x` is declared in this clause".to_string()
        )]
    );
    // A `switch` around the one that declares it, and a function in a clause.
    let nested = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let x: number;\n      switch (k) { case 2: x = 1; break; default: return x; }\n      return x;\n    default: return 0;\n  }\n}\n";
    let found = notes(nested, "TS2454");
    assert!(!found.is_empty());
    assert!(
        found.iter().all(|note| !note.contains("another clause")),
        "{found:?}"
    );
}

#[test]
fn a_class_without_a_name_is_the_class() {
    let source = "const o = new (class { get n(): number { return 1; } })();\no.n = 2;\n";
    let found = notes(source, "TS2540");
    assert!(found[0].contains("add a setter to the class"), "{found:?}");
}

#[test]
fn the_call_of_super_is_the_constructors_own() {
    let source = "class P { constructor(f: number[]) { console.log(f); } }\nclass C extends P { w = 1; constructor() { super([1, this.w]); } }\n";
    let found = notes(source, "TS17009");
    assert!(
        found[0].contains("the arguments of `super(…)`"),
        "{found:?}"
    );
    // The `super(…)` of a class inside the `try` is another object's.
    let inner = "class P { constructor() {} }\nclass C extends P {\n  w = 1;\n  constructor() {\n    try { new (class extends P { constructor() { super(); } })(); } catch { console.log(this.w); }\n    super();\n  }\n}\n";
    let found = notes(inner, "TS17009");
    assert!(
        found[0].contains("before the first use of `this`"),
        "{found:?}"
    );
}

#[test]
fn symbol_iterator_names_the_method_in_its_place() {
    let source = "class Bag { [Symbol.iterator](): Iterator<number> { return [1].values(); } }\nconsole.log(new Bag());\n";
    let found = notes(source, "STC0027");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("declare `iterator(): Iterator<T> { … }`"));
    // Any other use of the name has no such method.
    for other in [
        "const it = [1][Symbol.iterator]();",
        "const s = Symbol(\"iterator\");",
        "const s = Symbol.for(\"iterator\");",
    ] {
        let found = notes(other, "STC0027");
        assert_eq!(found.len(), 1, "{other}");
        assert!(
            found[0].contains("the runtime has no such global"),
            "{found:?}"
        );
    }
}

/// The time of the check of `count` copies of `part`, each with its number for
/// `#`, then of `tail`; and how many of its errors have a help.
fn timed(part: &str, count: usize, tail: &str) -> (Duration, usize) {
    let mut source: String = (0..count)
        .map(|at| part.replace('#', &at.to_string()))
        .collect();
    source.push_str(tail);
    let started = Instant::now();
    let found = structured(&source);
    let helped = found.iter().filter(|one| !one.help.is_empty()).count();
    (started.elapsed(), helped)
}

/// Each note of many errors costs no more than that of a few does, where the
/// errors are of one function too.
#[test]
fn the_facts_of_many_errors_are_linear() {
    let parts = [
        (
            "a member of a union, read-only in some",
            "interface A# { kind: \"a\"; readonly x: number }\ninterface B# { kind: \"b\"; x: number }\nfunction u#(v: A# | B#): void { v.x = 1; }\n",
            "",
        ),
        (
            "an argument for each array of a union",
            "function v#(v: number[] | string[]): void { v.push(#); }\n",
            "",
        ),
        (
            "a name of another clause",
            "function n#(k: number): number { switch (k) { case 1: let x = 1; return x; default: return x; } }\n",
            "",
        ),
        (
            "a function after a check",
            "let q#: string | null = \"\".at(0) ?? null;\nif (q# !== null) { [1].forEach(() => q#.length); }\nq# = null;\n",
            "",
        ),
        (
            "a function after no check",
            "let q#: string | null = \"\".at(0) ?? null;\n[1].forEach(() => q#.length);\nq# = null;\n",
            "",
        ),
        (
            "an assignment after a check",
            "let q#: string | null = \"\".at(0) ?? null;\nif (q# !== null) { q# = \"\".at(1) ?? null; q#.length; }\n",
            "",
        ),
        (
            "assignments of others after a check",
            "z = #; if (x !== null) { x = \"\".at(1) ?? null; z = #; x.length; }\n",
            "let z = 0; let x: string | null = \"\".at(0) ?? null;\n",
        ),
        (
            "a class to iterate",
            "class I# { x = 1; }\nfor (const i of new I#()) { i; }\n",
            "",
        ),
        (
            "a read in the arguments of `super`",
            "class P# { constructor(x: number) { x; } }\nclass C# extends P# { w = 1; constructor() { super(this.w); } }\n",
            "",
        ),
        (
            "a value `in` does not look in",
            "function i#(s: string): boolean { return \"a\" in s; }\n",
            "",
        ),
        (
            "a chain of an unknown",
            "function k#(u: unknown): void { u?.length; }\n",
            "",
        ),
    ];
    std::thread::scope(|scope| {
        for (what, part, tail) in parts {
            scope.spawn(move || {
                let (few, some) = timed(part, 250, tail);
                let (many, all) = timed(part, 2000, tail);
                assert!(some > 0 && all >= some, "{what}: {some}, {all}");
                assert!(
                    many < few.saturating_mul(24) + Duration::from_secs(1),
                    "{what}: {many:?} against {few:?}"
                );
            });
        }
    });
}

/// The clauses of one `switch`, the reads of one `catch` clause and the types
/// of one union, each of which a note looks through.
#[test]
fn the_facts_of_one_large_construct_are_bounded() {
    let numbered = |count: usize, part: &str| -> String {
        (0..count)
            .map(|at| part.replace('#', &at.to_string()))
            .collect()
    };
    let clauses = format!(
        "function f(k: number): number {{ switch (k) {{ {} default: return 0; }} }}\n",
        numbered(1500, "case #: let x# = 1; return x# + x0;\n")
    );
    let reads = format!(
        "class P {{ constructor() {{}} }}\nclass C extends P {{ w = 1; constructor() {{ try {{ {} super(); }} catch {{ {} }} }} }}\n",
        numbered(1500, "console.log(#);\n"),
        numbered(1500, "console.log(this.w);\n")
    );
    let union = format!(
        "{}type U = {};\nfunction f(v: U): void {{ {} }}\n",
        numbered(400, "interface I# { kind: \"k#\"; readonly x: number }\n"),
        numbered(400, "I# | ") + "{ kind: \"last\"; x: number }",
        "v.x = 1;\n".repeat(400)
    );
    let arrays = format!(
        "{}function f(v: {}): void {{ {} }}\n",
        numbered(200, "interface I# { k#: number }\n"),
        numbered(200, "I#[] | ") + "string[]",
        "v.push(1);\n".repeat(200)
    );
    // (Each element is itself of many members, and so is what is narrowed.)
    let elements = format!(
        "{}function f(v: {}string[]): void {{ {} }}\n",
        numbered(20, "type T# = ")
            .split_inclusive("= ")
            .enumerate()
            .map(|(of, start)| format!(
                "{start}{}\"\";\n",
                numbered(2000, &format!("\"a{of}_#\" | "))
            ))
            .collect::<String>(),
        numbered(20, "T#[] | "),
        "v.push(1);\n".repeat(1500)
    );
    let narrowed = format!(
        "function f(x: {}null): void {{ {}{}x = null; }}\n",
        numbered(4000, "\"k#\" | "),
        numbered(300, "if (x === \"k#\") { return; }\n"),
        "[1].forEach(() => x.length);\n".repeat(1000)
    );
    std::thread::scope(|scope| {
        for (what, source) in [
            ("elements", elements),
            ("narrowed", narrowed),
            ("clauses", clauses),
            ("reads", reads),
            ("union", union),
            ("arrays", arrays),
        ] {
            scope.spawn(move || {
                let started = Instant::now();
                let found = structured(&source);
                let elapsed = started.elapsed();
                assert!(found.iter().any(|one| !one.help.is_empty()), "{what}");
                let bound = if cfg!(debug_assertions) { 120 } else { 15 };
                assert!(elapsed.as_secs() < bound, "{what}: {elapsed:?}");
            });
        }
    });
}
