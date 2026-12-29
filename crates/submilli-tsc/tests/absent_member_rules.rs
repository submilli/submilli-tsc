//! The rules after the check of a read of a member that a value may lack
//! by its type and JavaScript may find (PRF-007, `absent_member_rules`),
//! through the API: rows `literal-computed-key` (O-147),
//! `literal-inherited-member` (O-148), `literal-spread-member` (O-149),
//! `literal-normalized-member` (O-178), `held-literal-default` (O-296) and
//! `folded-literal-member` (O-297) and `spread-normalized-member` (O-584;
//! PRF-158), STC0093, and
//! `optional-inherited-member-type` (O-176), STC0094. TypeScript accepts
//! each rejected program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// Each diagnostic of `source`: the text it is at, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
}

/// That the function `f` of `parameters` and `body` has one error alone, at
/// `at`, of `message` and `repair`.
fn rejected(parameters: &str, body: &str, at: &str, message: &str, repair: &str) {
    let source = program(parameters, body);
    assert_eq!(
        found(&source),
        [(
            at.to_string(),
            message.to_string(),
            vec![repair.to_string()]
        )],
        "{source}"
    );
}

fn program(parameters: &str, body: &str) -> String {
    format!("function f({parameters}): void {{\n  {body}\n}}\n")
}

fn inherited(name: &str) -> String {
    format!(
        "`{name}` of a value that may have no own property of the name, which JavaScript reads from `Object.prototype`"
    )
}

const RENAME: &str = "rename the property";

#[test]
fn an_optional_property_every_object_inherits_is_rejected_at_its_read() {
    for (parameters, body, at, name) in [
        (
            "h: { valueOf?: () => number }",
            "console.log(typeof h.valueOf);",
            "h.valueOf",
            "valueOf",
        ),
        (
            "h: { valueOf?: () => number }",
            "h.valueOf?.();",
            "h.valueOf",
            "valueOf",
        ),
        (
            "h?: { valueOf?: number }",
            "console.log(h?.valueOf);",
            "h?.valueOf",
            "valueOf",
        ),
        (
            "h: { valueOf?: number }",
            "console.log(h[\"valueOf\"]);",
            "h[\"valueOf\"]",
            "valueOf",
        ),
        (
            "h: { valueOf?: number }, k: \"valueOf\"",
            "console.log(h[k]);",
            "h[k]",
            "valueOf",
        ),
        (
            "h: { isPrototypeOf?: number }",
            "const { isPrototypeOf } = h; console.log(isPrototypeOf);",
            "isPrototypeOf",
            "isPrototypeOf",
        ),
        (
            "h: { valueOf?: number }",
            "const { valueOf: v = 1 } = h; console.log(v);",
            "valueOf",
            "valueOf",
        ),
        (
            "h: { a: { valueOf?: number } }",
            "const { a: { valueOf: v } } = h; console.log(v);",
            "valueOf",
            "valueOf",
        ),
        (
            "h: { valueOf?: number }",
            "let v: number | undefined; ({ valueOf: v } = h); console.log(v);",
            "valueOf",
            "valueOf",
        ),
        (
            "hs: { valueOf?: number }[]",
            "for (const { valueOf: v } of hs) { console.log(v); }",
            "valueOf",
            "valueOf",
        ),
        (
            "hs: { valueOf?: number }[]",
            "let v: number | undefined; for ({ valueOf: v } of hs) { console.log(v); }",
            "valueOf",
            "valueOf",
        ),
        (
            "{ valueOf: v }: { valueOf?: number }",
            "console.log(v);",
            "valueOf",
            "valueOf",
        ),
        // Of a union with an object literal without it.
        (
            "o?: { valueOf: number }",
            "console.log((o || {}).valueOf);",
            "(o || {}).valueOf",
            "valueOf",
        ),
    ] {
        rejected(parameters, body, at, &inherited(name), RENAME);
    }
    // Through a type parameter's bound.
    let source =
        "function f<T extends { valueOf?: number }>(h: T): void {\n  console.log(h.valueOf);\n}\n";
    let errors = found(source);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].1, inherited("valueOf"));
}

#[test]
fn a_property_a_value_has_or_whose_name_none_inherits_is_accepted() {
    for (parameters, body) in [
        // Another name, a required property, one the prelude's `Object`
        // declares, whose type the pin checks.
        ("h: { value?: number }", "console.log(h.value);"),
        ("h: { valueOf: () => number }", "console.log(h.valueOf());"),
        (
            "h: { toString?: () => string }",
            "console.log(h.toString?.());",
        ),
        // A write alone, and a read it narrows.
        ("h: { valueOf?: number }", "h.valueOf = 1;"),
        (
            "h: { valueOf?: number }",
            "h.valueOf = 1; const n: number = h.valueOf; console.log(n);",
        ),
        (
            "h: { valueOf?: number }",
            "h.valueOf = 1; const { valueOf: n } = h; console.log(n);",
        ),
        // A class's own field, which every instance has.
        ("h: Held", "console.log(h.valueOf);"),
    ] {
        accepted(&format!(
            "class Held {{\n  valueOf?: any_number;\n}}\ntype any_number = () => number;\n{}",
            program(parameters, body)
        ));
    }
}

fn normalized(name: &str, of: &str) -> String {
    format!(
        "TypeScript types `{name}` of {of} as `undefined` where it is an object literal written without the property, but the object may have been given a `{name}` since"
    )
}

const DECLARE: &str = "declare the variable that holds the literal with a type that has the property as optional (`let x: { k: number; j?: string }`)";

#[test]
fn a_member_a_held_literal_lacks_is_rejected_at_its_read() {
    for (parameters, body, at, of) in [
        // A variable typed by its assignments, an evolving array's element.
        (
            "o?: { j: string }",
            "let x; x = { k: 1 }; console.log((o || x).j);",
            "(o || x).j",
            "`(o || x)`",
        ),
        (
            "o?: { j: string }",
            "const e = []; e.push({ k: 1 }); console.log((o ?? e[0]).j);",
            "(o ?? e[0]).j",
            "`(o ?? e[0])`",
        ),
        (
            "o?: { j: string }",
            "const e = []; e.push({ k: 1 }); console.log((o || e[0])[\"j\"]);",
            "(o || e[0])[\"j\"]",
            "`(o || e[0])`",
        ),
        // By a pattern.
        (
            "o?: { j: string }",
            "let x; x = { k: 1 }; const { j } = o || x; console.log(j);",
            "j",
            "this value",
        ),
        (
            "o?: { j: string }",
            "let x; x = { k: 1 }; let j: string | undefined; ({ j } = o || x); console.log(j);",
            "j",
            "this value",
        ),
    ] {
        rejected(parameters, body, at, &normalized("j", of), DECLARE);
    }
}

#[test]
fn a_member_of_a_literal_the_read_makes_is_accepted() {
    for (parameters, body) in [
        (
            "o?: { j: string }",
            "console.log((o || {}).j, (o ?? { k: 1 }).j);",
        ),
        (
            "o: { j: string }, b: boolean",
            "console.log((b ? o : { k: 1 }).j);",
        ),
        (
            "o?: { j: string }",
            "const { j } = o || {}; const { j: i = \"d\" } = o ?? {}; console.log(i, j);",
        ),
        // A variable declared with the property, and one of a literal's
        // widened type that has it.
        (
            "o?: { j?: string }",
            "const x: { k: number; j?: string } = { k: 1 }; console.log((o || x).j);",
        ),
        (
            "o?: { j: string }",
            "const x = { j: \"s\" }; console.log((o || x).j);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
}

const DECLARED: &str = "give the value a type that declares the property as optional (`let x: { k: number; j?: string }`), and read it off that";

#[test]
fn a_member_of_a_value_folded_into_the_reads_literal_is_rejected() {
    // Row `folded-literal-member` (O-297): an operand beside the literal has
    // a type that does not list the member.
    let message = |ty: &str| {
        format!(
            "TypeScript types `j` by the object literal written here, which lacks it, but the value may be one of the type `{ty}` instead, which does not list `j` and may hold any"
        )
    };
    let o = "o: { j: string } | {} | undefined";
    for (parameters, body, at) in [
        (o, "console.log((o ?? {}).j);", "(o ?? {}).j"),
        (o, "console.log((o || {}).j);", "(o || {}).j"),
        (o, "console.log((o ?? {})[\"j\"]);", "(o ?? {})[\"j\"]"),
        (
            "o: { j: string } | {}, b: boolean",
            "console.log((b ? o : {}).j);",
            "(b ? o : {}).j",
        ),
        // In a value the expression makes, and by a pattern: a
        // declaration's, a nested one's, an assignment's, a loop's.
        (o, "console.log({ p: o ?? {} }.p.j);", "{ p: o ?? {} }.p.j"),
        (o, "const { j } = o ?? {}; console.log(j);", "j"),
        (o, "const { j = \"d\" } = o ?? {}; console.log(j);", "j"),
        (
            o,
            "const { p: { j } } = { p: o ?? {} }; console.log(j);",
            "j",
        ),
        (
            o,
            "let j: string | undefined; ({ j } = o ?? {}); console.log(j);",
            "j",
        ),
        (
            "o: { j: string } | {}",
            "for (const { j } of [o, {}]) { console.log(j); }",
            "j",
        ),
    ] {
        rejected(parameters, body, at, &message("{}"), DECLARED);
    }
    // A type parameter of no bound; one whose bound does not say.
    for (parameters, ty) in [("<T>", "T"), ("<T extends {}>", "T")] {
        let source = format!(
            "function f{parameters}(t: T | undefined, o: {{ j: string }} | undefined): void {{\n  console.log((t ?? o ?? {{}}).j);\n}}\n"
        );
        assert_eq!(
            found(&source),
            [(
                "(t ?? o ?? {}).j".to_string(),
                message(ty),
                vec![DECLARED.to_string()]
            )],
            "{source}"
        );
    }
    // Its repair, a value whose type says what the member is, and a cast,
    // which states it.
    for (parameters, body) in [
        (
            "o: { j: string } | { j?: undefined } | undefined",
            "console.log((o ?? {}).j);",
        ),
        (
            "o?: { j: string }, p?: { j: string }",
            "console.log((o ?? p ?? {}).j);",
        ),
        (
            "o: { j: string } | {} | undefined",
            "console.log(((o ?? {}) as { j?: string }).j);",
        ),
        (
            "o?: { j: string }, n?: Record<string, string>",
            "console.log((o ?? n ?? {}).j);",
        ),
        (
            "o: { j: string } | undefined, e: {} | undefined",
            "console.log((e && (o ?? {}).j));",
        ),
    ] {
        accepted(&program(parameters, body));
    }
    accepted(
        "function f<T extends { j: string }>(t: T | undefined): void {\n  console.log((t ?? {}).j);\n}\n",
    );
}

#[test]
fn a_defaulted_property_a_held_literal_lacks_is_rejected() {
    // Row `held-literal-default` (O-296): a variable or an evolving array
    // holds the literal as written.
    let held = "TypeScript types `b` by its default alone, as this object literal's type does not list it, but the object may have been given a `b` since";
    for (parameters, body) in [
        (
            "",
            "const e = []; e.push({ a: 1 }); const { b = 2 } = e[0]; console.log(b);",
        ),
        (
            "",
            "const e = []; e.push({ a: 1 }); let b: number; ({ b = 2 } = e[0]); console.log(b);",
        ),
        (
            "",
            "const e = []; e.push({ a: 1 }); for (const { b = 2 } of e) { console.log(b); }",
        ),
        (
            "",
            "const e = []; e.push({ a: 1 }); const { p: { b = 2 } } = { p: e[0] }; console.log(b);",
        ),
    ] {
        rejected(parameters, body, "b", held, DECLARED);
    }
    // Another value of the initializer may stand for its literal.
    let folded = |ty: &str| {
        format!(
            "TypeScript types `b` by its default alone, as an object literal written here does not list it, but the value may be one of the type `{ty}` instead, which may hold a `b`"
        )
    };
    rejected(
        "c: boolean, x: { a: number }",
        "const { a, b = 2 } = c ? { a: 1 } : { ...x }; console.log(a, b);",
        "b",
        &folded("{ a: number; }"),
        DECLARED,
    );
}

#[test]
fn a_defaulted_property_of_a_literal_the_pattern_is_given_is_accepted() {
    for (parameters, body) in [
        (
            "c: boolean",
            "const { a, b = 2 } = c ? { a: 1 } : { a: 2 }; console.log(a, b);",
        ),
        ("", "const { b = 2 } = {}; console.log(b);"),
        ("{ a, b = 2 } = { a: 1 }", "console.log(a, b);"),
        ("", "const { p: { b = 2 } = {} } = {}; console.log(b);"),
        ("", "for (const { b = 2 } of [{}, {}]) { console.log(b); }"),
        // The repair.
        (
            "",
            "const x: { a: number; b?: number } = { a: 1 }; const { b = 2 } = x; console.log(b);",
        ),
        (
            "",
            "const e: { a: number; b?: number }[] = [{ a: 1 }]; const { b = 2 } = e[0]; console.log(b);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
}

#[test]
fn long_expressions_and_deep_patterns_are_read_within_a_time_bound() {
    // Many operands, read by many names; a pattern nested in patterns whose
    // every level has a default.
    let mut source = String::new();
    let names: Vec<String> = (0..200).map(|at| format!("p{at}")).collect();
    let listed: Vec<String> = names
        .iter()
        .map(|name| format!("{name}?: number"))
        .collect();
    writeln!(source, "interface L {{ {} }}", listed.join("; ")).unwrap();
    writeln!(
        source,
        "function f(o: L | undefined, e: {{}} | undefined, c: boolean, k: {}): void {{",
        (0..300)
            .map(|at| format!("'a{at}'"))
            .collect::<Vec<_>>()
            .join(" | ")
    )
    .unwrap();
    writeln!(
        source,
        "  const {{ {} }} = o ?? {}{{}};",
        names.join(", "),
        "(c ? {} : undefined) ?? ".repeat(60)
    )
    .unwrap();
    // Many nested patterns by a key of many names, of a literal with them.
    let keys: Vec<String> = (0..300).map(|at| format!("a{at}")).collect();
    writeln!(
        source,
        "  const {{ {} }} = {{ {} }};",
        (0..300)
            .map(|at| format!("[k]: {{ x: b{at} }}"))
            .collect::<Vec<_>>()
            .join(", "),
        keys.iter()
            .map(|key| format!("{key}: {{ x: 1 }}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
    .unwrap();
    let depth = 95;
    writeln!(
        source,
        "  const {}{{ b = 2 }}{} = {}{{}}{};",
        "{ p: ".repeat(depth),
        " = {} }".repeat(depth),
        "{ p: ".repeat(depth),
        " }".repeat(depth)
    )
    .unwrap();
    writeln!(source, "}}").unwrap();
    let started = Instant::now();
    // (The lowering has a limit of nesting of its own, and the strict
    // relation one of 100 levels.)
    let errors: Vec<_> = found(&source)
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
        .collect();
    assert_eq!(errors, []);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_defaulted_property_a_literals_spread_may_hold_is_rejected() {
    let message = "TypeScript types `b` by its default alone, as this object literal's type does not list it, but the value the literal spreads may hold a `b`";
    let repair = "give the spread value a type that declares the property, or read the property off that value";
    for (parameters, body) in [
        (
            "x: { a: number }",
            "const { b = 2 } = { ...x }; console.log(b);",
        ),
        (
            "x: { a: number }",
            "let b: number; ({ b = 2 } = { ...x }); console.log(b);",
        ),
        (
            "x: { a: number }",
            "const { a, ...r } = { a: 1, r: 2 }; const g = ({ b = 2 } = { ...x }): void => console.log(b); g(); console.log(a, r);",
        ),
        ("x: { a: number }, { b = 2 } = { ...x }", "console.log(b);"),
        // One value of several, and a value in a spread literal.
        (
            "x: { a: number }, d: boolean",
            "const { a, b = 2 } = { ...(d ? { a: 1 } : x) }; console.log(a, b);",
        ),
        (
            "x: { a: number }",
            "const { a, b = 2, c } = { ...{ c: 1, ...x } }; console.log(a, b, c);",
        ),
        // A literal written with the property, which a cast's type leaves
        // out, and one written with a name no type tells.
        (
            "",
            "const { a, b = 2 } = { ...({ a: 1, b: \"s\" } as { a: number }) }; console.log(a, b);",
        ),
        (
            "k: number",
            "const { a, b = 2 } = { ...({ [k]: \"s\" } as { a?: number }) }; console.log(a, b);",
        ),
        (
            "x: { a: number }",
            "for (const { b = 2 } of [{ ...x }]) { console.log(b); }",
        ),
    ] {
        rejected(parameters, body, "b", message, repair);
    }
    for (parameters, body) in [
        // No default and a listed property.
        (
            "x: { a: number; b?: number }",
            "const { b = 2 } = { ...x }; console.log(b);",
        ),
        (
            "x: { a: number }",
            "const { a = 2 } = { ...x }; console.log(a);",
        ),
        (
            "x: { a: number }",
            "const { b = 2 } = {}; console.log(b, x);",
        ),
        // The spread's value itself has its own property read off it.
        (
            "x: { a: number }",
            "const { b = 2 } = { ...x, b: 3 }; console.log(b);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
}

#[test]
fn a_defaulted_property_of_a_literal_that_spreads_literals_alone_is_accepted() {
    // Each property the value may have is written there (I-930).
    for (parameters, body) in [
        (
            "d: boolean",
            "const { a = 0, b = 2 } = { ...(d ? { a: 1 } : {}) }; console.log(a, b);",
        ),
        (
            "v: number | undefined",
            "const { a, b = 2 } = { a: 1, ...(v !== undefined && { a: 3 }) }; console.log(a, b);",
        ),
        ("{ a = 0, b = 2 } = { ...{ a: 1 } }", "console.log(a, b);"),
        (
            "d: boolean",
            "const { a = 0, b = 2 } = { ...{ ...(d ? { a: 1 } : null) } }; console.log(a, b);",
        ),
        (
            "d: boolean",
            "let a: number, b: number; ({ a = 0, b = 2 } = { ...(d ? { a: 1 } : undefined) }); console.log(a, b);",
        ),
        (
            "d: boolean",
            "const { p: { a = 0, b = 2 } } = { p: { ...(d ? { a: 1 } : {}) } }; console.log(a, b);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
    // What the literal is given since, and another value beside it, are row
    // `held-literal-default`'s; a name every object inherits is its own row's.
    rejected(
        "",
        "const e = []; e.push({ ...{ a: 1 } }); const { b = 2 } = e[0]; console.log(b);",
        "b",
        "TypeScript types `b` by its default alone, as this object literal's type does not list it, but the object may have been given a `b` since",
        DECLARED,
    );
    rejected(
        "x: { a: number }, d: boolean",
        "const { a, b = 2 } = d ? { ...{ a: 1 } } : { ...x }; console.log(a, b);",
        "b",
        "TypeScript types `b` by its default alone, as an object literal written here does not list it, but the value may be one of the type `{ a: number; }` instead, which may hold a `b`",
        DECLARED,
    );
    let found = found(&program(
        "",
        "const { a, valueOf: v = 2 } = { ...{ a: 1 } }; console.log(a, v);",
    ));
    assert!(
        matches!(found.as_slice(), [(at, message, _)] if at == "valueOf" && message.contains("inherits from `Object.prototype`")),
        "{found:?}"
    );
}

#[test]
fn a_literal_of_many_spread_literals_is_read_within_a_time_bound() {
    let mut value = "{ a: 1 }".to_string();
    for at in 0..60 {
        value = format!("{{ ...{value}, p{at}: 1 }}");
    }
    let wide: Vec<String> = (0..1_000)
        .map(|at| format!("...{{ q{at}: 1 }}, "))
        .collect();
    let names: Vec<String> = (0..200).map(|at| format!("n{at} = 2, ")).collect();
    let started = Instant::now();
    accepted(&format!(
        "function f(): void {{ const {{ {} ...rest }} = {{ {} ...{value} }}; console.log(n0, rest); }}\n",
        names.concat(),
        wide.concat()
    ));
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_defaulted_property_every_object_inherits_is_rejected_of_a_literal() {
    let message = |name: &str| {
        format!(
            "TypeScript types `{name}` by its default alone, as this object literal's type does not list it, but JavaScript reads the `{name}` every object inherits from `Object.prototype`"
        )
    };
    let repair = "use another name, or write the property in the literal";
    for (parameters, body, at, name) in [
        (
            "",
            "const { valueOf: v = 2 } = {}; console.log(v);",
            "valueOf",
            "valueOf",
        ),
        (
            "",
            "const { hasOwnProperty: v = 2 } = {}; console.log(v);",
            "hasOwnProperty",
            "hasOwnProperty",
        ),
        (
            "{ valueOf: v = 2 } = {}",
            "console.log(v);",
            "valueOf",
            "valueOf",
        ),
        (
            "",
            "const { a: { valueOf: v = 2 } = {} } = {}; console.log(v);",
            "valueOf",
            "valueOf",
        ),
    ] {
        rejected(parameters, body, at, &message(name), repair);
    }
    accepted(&program(
        "",
        "const { valueOf: v = 2 } = { valueOf: 3 }; const { a = 1 } = {}; console.log(v, a);",
    ));
}

#[test]
fn a_defaulted_key_of_no_literal_type_is_rejected_of_a_literal() {
    let message = |ty: &str| {
        format!(
            "TypeScript types `[n]` by its default alone, as no index signature of this object literal reads a key of the type `{ty}`, but the literal may have the property the key names"
        )
    };
    let repair = "give the literal a type with an index signature (`const r: Record<number, number> = …`), or use a key of a literal type";
    for (parameters, body, ty) in [
        (
            "n: number",
            "const { [n]: v = 9 } = { 1: 5 }; console.log(v);",
            "number",
        ),
        (
            "n: string",
            "let v: number; ({ [n]: v = 9 } = { a: 5 }); console.log(v);",
            "string",
        ),
        (
            "n: string, { [n]: v = 9 } = { a: 1 }",
            "console.log(v);",
            "string",
        ),
        // A key type with a literal beside.
        (
            "n: number | \"a\"",
            "const { [n]: v = 9 } = { 1: 5 }; console.log(v);",
            "number",
        ),
        (
            "n: \"a\" | \"b\" | number",
            "const { [n]: v = 9 } = { a: 5 }; console.log(v);",
            "number",
        ),
    ] {
        rejected(parameters, body, "[n]", &message(ty), repair);
    }
    for (parameters, body) in [
        (
            "k: \"a\"",
            "const { [k]: v = 9 } = { a: 5 }; console.log(v);",
        ),
        (
            "n: number",
            "const r: Record<number, number> = { 1: 5 }; const { [n]: v = 9 } = r; console.log(v);",
        ),
        (
            "n: string, m: string",
            "const { [n]: v = 9 } = { [m]: 5 }; console.log(v);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
}

#[test]
fn a_read_within_an_error_of_typescripts_has_that_error_alone() {
    let errors = found(&program(
        "pick: (s: string) => { valueOf?: number }",
        "console.log(pick(1).valueOf);",
    ));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_ne!(errors[0].1, inherited("valueOf"), "{errors:?}");
}

#[test]
fn a_literal_that_a_made_value_holds_is_made() {
    // The receiver is a member or an element of what the expression makes.
    for (parameters, body) in [
        (
            "c?: { db: { url: string } }",
            "console.log((c ?? { db: {} }).db.url ?? \"none\");",
        ),
        (
            "k: \"a\" | \"b\"",
            "console.log({ a: { label: \"A\", hint: \"h\" }, b: { label: \"B\" } }[k].hint ?? \"none\");",
        ),
        (
            "i: number",
            "console.log([{ id: 1, note: \"a\" }, { id: 2 }][i].note ?? \"none\");",
        ),
        (
            "o?: { j: string }",
            "console.log(({ x: o ?? { k: 1 } }).x.j, { x: { y: o ?? { k: 1 } } }.x.y.j);",
        ),
    ] {
        accepted(&program(parameters, body));
    }
    // One a variable holds is not, though this read may make it.
    for (value, of) in [
        (
            "o || (c ? (x = { k: 1 }) : x!)",
            "(o || (c ? (x = { k: 1 }) : x!))",
        ),
        ("{ y: x ?? o! }.y", "({ y: x ?? o! }.y)"),
    ] {
        let errors = found(&program(
            "c: boolean, o?: { j: string }",
            &format!("let x; if (c) {{ x = {{ k: 1 }}; }} console.log(({value}).j);"),
        ));
        assert!(
            errors
                .iter()
                .any(|(_, message, _)| *message == normalized("j", &format!("`{of}`"))),
            "{errors:?}"
        );
    }
}

#[test]
fn a_read_by_a_type_parameters_key_is_one_of_each_property_it_names() {
    let h = "interface H { valueOf?: number; a?: number }\n";
    for (parameters, body) in [
        (
            "<K extends keyof H>(r: H, k: K): boolean",
            "return r[k] === undefined;",
        ),
        ("<K extends keyof H>(r: H, k: K): H[K]", "return r[k];"),
        (
            "<K extends keyof H>(r: H, k: K): string",
            "return typeof (r[k] ?? 1);",
        ),
    ] {
        let source = format!("{h}function f{parameters} {{ {body} }}\n");
        let errors = found(&source);
        assert_eq!(errors.len(), 1, "{source}{errors:?}");
        assert_eq!(errors[0].0, "r[k]", "{source}");
        assert_eq!(errors[0].1, inherited("valueOf"), "{source}");
    }
    for source in [
        "interface R { valueOf: number; a?: number }\nfunction f<K extends keyof R>(r: R, k: K): R[K] { return r[k]; }\n",
        "function f<K extends \"a\" | \"b\">(r: { a?: number; b?: number }, k: K): boolean { return r[k] === undefined; }\n",
    ] {
        accepted(source);
    }
}

#[test]
fn a_parameters_default_is_a_value_of_the_type_the_parameter_is_given() {
    // By an annotation or a context, as a variable's of an annotation is.
    let o = "interface O { a?: number; b?: number }\nconst defaults = { a: 1 };\n";
    for source in [
        "function f({ a = 0, b = 2 }: O = { ...defaults }): number { return a + b; }\n",
        "class C { constructor({ a = 0, b = 2 }: O = { ...defaults }) { console.log(a, b); } }\n",
        "const f: (o?: O) => number = ({ a = 0, b = 2 } = { ...defaults }) => a + b;\n",
        "function f({ o: { a = 0, b = 2 } = { ...defaults } }: { o?: O } = {}): number { return a + b; }\n",
        "function f(n: number, { [n]: v = 9 }: Record<number, number> = { 1: 5 }): number { return v; }\n",
    ] {
        accepted(&format!("{o}{source}"));
    }
    for source in [
        "const f = ({ a = 0, b = 2 } = { ...defaults }): number => a + b;\n",
        "function f({ o: { a = 0, b = 2 } = { ...defaults } }): number { return a + b; }\n",
    ] {
        let source = format!("{o}{source}");
        let errors = found(&source);
        assert!(
            errors
                .iter()
                .any(|(at, message, _)| at == "b" && message.contains("spreads may hold a `b`")),
            "{source}{errors:?}"
        );
    }
}

#[test]
fn a_pattern_of_a_signature_of_no_body_reads_nothing() {
    for source in [
        "interface I { m({ valueOf }: { valueOf?: number }): number }\n",
        "type F = ({ valueOf }: { valueOf?: number }) => number;\n",
        "abstract class C { abstract m({ valueOf }: { valueOf?: number }): number; }\n",
    ] {
        accepted(source);
    }
    for source in [
        "class C { m({ valueOf: v }: { valueOf?: number }): void { console.log(typeof v); } }\n",
        "const f = ({ valueOf: v }: { valueOf?: number }): string => typeof v;\n",
    ] {
        let errors = found(source);
        assert_eq!(errors.len(), 1, "{source}{errors:?}");
        assert_eq!(errors[0].1, inherited("valueOf"));
    }
}

#[test]
fn many_reads_of_a_union_of_many_literals_are_checked_within_a_time_bound() {
    // A union of many literals' types read by many names, each once by its
    // type, and a pattern nested deep.
    let mut source = String::from("function f(o?: { j: string }): void {\n  const e = [];\n");
    for index in 0..300 {
        writeln!(source, "  e.push({{ k{index}: {index} }});").unwrap();
    }
    for _ in 0..1_000 {
        writeln!(source, "  (o || e[0]).j;").unwrap();
    }
    writeln!(source, "}}").unwrap();
    writeln!(
        source,
        "const {}v = 1{} = {}1{};",
        "{ a: ".repeat(60),
        " }".repeat(60),
        "{ a: ".repeat(60),
        " }".repeat(60)
    )
    .unwrap();
    let started = Instant::now();
    let errors = found(&source);
    assert_eq!(errors.len(), 1_000, "{:?}", errors.last());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

const DECLARE_GETTER: &str = "declare a getter of the name beside the setter, or read the value from where the setter stores it";

/// Asserts that `source` has exactly the errors of row `setter-only-read`
/// (O-120) at each of `at`, a read of the property `w`.
fn write_only(source: &str, at: &[&str]) {
    let expected: Vec<(String, String, Vec<String>)> = at
        .iter()
        .map(|at| {
            (
                (*at).to_string(),
                "property `w` is write-only (no getter)".to_string(),
                vec![DECLARE_GETTER.to_string()],
            )
        })
        .collect();
    assert_eq!(found(source), expected, "{source}");
}

const WRITE_ONLY: &str = "class W { v = 1; set w(n: number) { this.v = n; } }\n";

#[test]
fn a_read_of_a_property_with_only_a_setter_is_rejected() {
    for (body, at) in [
        ("const n = o.w;", vec!["o.w"]),
        ("const n = o[\"w\"];", vec!["o[\"w\"]"]),
        ("const n = o?.w;", vec!["o?.w"]),
        ("console.log(typeof o.w);", vec!["o.w"]),
        // A compound assignment and an update read.
        ("o.w += 1;", vec!["o.w"]),
        ("o.w++;", vec!["o.w"]),
        ("o.w ??= 1;", vec!["o.w"]),
        // Patterns, of a declaration, a parameter, an assignment and a loop.
        ("const { w } = o;", vec!["w"]),
        ("const { w: x = 2 } = o;", vec!["w"]),
        ("const f = ({ w }: W): void => {};", vec!["w"]),
        ("let w = 0; ({ w } = o);", vec!["w"]),
        ("for (const { w } of [o]) { }", vec!["w"]),
        // In a literal that is no pattern, and of an element of one.
        ("const x = [[o.w]];", vec!["o.w"]),
        ("const x = { a: o.w };", vec!["o.w"]),
        ("[o.w.toFixed(1).length];", vec!["o.w"]),
    ] {
        write_only(
            &format!("{WRITE_ONLY}function f(o: W): void {{ {body} }}\n"),
            &at,
        );
    }
}

const WRITE_ONLY_LIST: &str = "class W { v: number[] = []; set w(n: number[]) { this.v = n; } }\n";

#[test]
fn a_rest_target_writes_and_a_spread_reads() {
    for body in [
        "[...o.w] = [1, 2];",
        "let a = 0; [a, ...o.w] = [1, 2];",
        "let a = 0; [a, ...[...o[\"w\"]]] = [1, 2];",
        "for ([...o.w] of [[1], [2]]) { }",
    ] {
        accepted(&format!(
            "{WRITE_ONLY_LIST}function f(o: W): void {{ {body} }}\n"
        ));
    }
    accepted(
        "class W { set w(o: { b: number }) {} static set s(o: { b: number }) {} m(): void { let a = 0; ({ a, ...this.w } = { a: 1, b: 2 }); ({ a, ...W.s } = { a: 1, b: 2 }); console.log(a); } }\n",
    );
    for body in ["const x = [...o.w];", "for (const n of [...o.w]) { }"] {
        write_only(
            &format!("{WRITE_ONLY_LIST}function f(o: W): void {{ {body} }}\n"),
            &["o.w"],
        );
    }
    write_only(
        &format!(
            "{WRITE_ONLY}function f(o: {{ w: W }}, i: W): void {{ const x = {{ ...{{ w: i.w }} }}; }}\n"
        ),
        &["i.w"],
    );
}

#[test]
fn a_mapped_type_s_member_of_a_setter_is_an_ordinary_property() {
    // Any value may give it: a literal, another class, a parameter's.
    for rest in [
        "const p: Pick<W, \"w\"> = { w: 3 };\nconsole.log(p.w);\n",
        "const p: Readonly<W> = { v: 1, w: 2 };\nconst { w } = p;\nconsole.log(w + p[\"w\"]);\n",
        "const p: Required<Pick<W, \"w\">> = { w: 3 };\nconsole.log({ ...p }.w);\n",
        "type Snap = { [K in keyof W]: W[K] };\nconst p: Snap = { v: 1, w: 2 };\nconsole.log(p.w);\n",
        "class X implements Pick<W, \"w\"> { w = 4; }\nconst p: Pick<W, \"w\"> = new X();\nconsole.log(p.w);\n",
        "class I { v = 0; constructor(init: Pick<W, \"w\">) { this.v = init.w; } }\nconsole.log(new I({ w: 7 }).v);\n",
        "function f(p: Pick<W, \"w\"> & Readonly<W>): number { return p.w; }\n",
    ] {
        accepted(&format!("{WRITE_ONLY}{rest}"));
    }
}

#[test]
fn an_intersection_s_member_is_write_only_where_every_part_s_is() {
    let head = format!("{WRITE_ONLY}class V {{ q = 1; set w(n: number) {{ this.q = n; }} }}\n");
    write_only(
        &format!("{head}function f(x: W & V): number {{ return x.w; }}\n"),
        &["x.w"],
    );
    accepted(&format!(
        "{head}function f(x: W & V & {{ w: number }}): number {{ return x.w; }}\n"
    ));
}

#[test]
fn a_receiver_of_any_form_that_declares_only_a_setter_is_read_so() {
    for (source, at) in [
        // In the class, through `super`, of a static, an abstract one.
        (
            "class W { set w(n: number) {} m(): number { return this.w; } }\n",
            "this.w",
        ),
        (
            "class W { set w(n: number) {} }\nclass D extends W { m(): number { return super.w; } }\n",
            "super.w",
        ),
        (
            "class W { static set w(n: number) {} }\nconst n = W.w;\n",
            "W.w",
        ),
        (
            "abstract class W { abstract set w(n: number); m(): number { return this.w; } }\n",
            "this.w",
        ),
        // An inherited one, a generic class's, an interface's, a type
        // parameter's, a union's member, a key of several names.
        (
            "class W { set w(n: number) {} }\nclass D extends W {}\nconst n = new D().w;\n",
            "new D().w",
        ),
        (
            "class W<T> { set w(n: T) {} }\nconst n = new W<number>().w;\n",
            "new W<number>().w",
        ),
        (
            "type I = { set w(n: number) };\nfunction f(i: I): number { return i.w; }\n",
            "i.w",
        ),
        (
            "class W { set w(n: number) {} }\nfunction f<T extends W>(o: T): number { return o.w; }\n",
            "o.w",
        ),
        (
            "class W { set w(n: number) {} }\nclass R { w = 1; }\nfunction f(o: W | R): number { return o.w; }\n",
            "o.w",
        ),
        (
            "class W { v = 1; set w(n: number) {} }\nfunction f<K extends keyof W>(o: W, k: K): number { return o[k]; }\n",
            "o[k]",
        ),
    ] {
        write_only(source, &[at]);
    }
}

#[test]
fn a_write_and_a_read_a_getter_answers_are_accepted() {
    for source in [
        format!("{WRITE_ONLY}const o = new W();\no.w = 5;\n(o.w) = 6;\n[o.w] = [7];\n({{ a: o.w }} = {{ a: 8 }});\nfor (o.w of [1, 2]) {{ }}\nconsole.log(\"w\" in o);\n"),
        "class W { v = 1; get w(): number { return this.v; } set w(n: number) { this.v = n; } }\nconst o = new W();\no.w += o.w;\n".to_string(),
        "class W { accessor w = 1; }\nconst o = new W();\no.w += o.w;\n".to_string(),
        // A getter the class inherits below an abstract setter.
        "class A { get w(): number { return 3; } }\nabstract class B extends A { abstract set w(n: number); r(): number { return this.w; } }\n".to_string(),
        // An intersection with a part that reads.
        format!("{WRITE_ONLY}function f(o: W & {{ w: number }}): number {{ return o.w; }}\n"),
    ] {
        accepted(&source);
    }
}

#[test]
fn a_read_of_a_setter_that_hides_a_getter_is_the_setter_s_error() {
    // O-156, O-166 (I-343): one error, at the setter, and none at a read.
    for source in [
        "class A { get w(): number { return 3; } }\nclass B extends A { set w(n: number) {} }\nconsole.log(new B().w);\n",
        "class A { static get w(): number { return 3; } static set w(n: number) {} }\nclass B extends A { static set w(n: number) {} }\nconsole.log(B.w);\n",
        "class A { static w = 1; }\nclass B extends A { static set w(n: number) {} }\nconsole.log(B.w);\n",
        "class A { get w(): number { return 3; } }\nclass B extends A { set w(n: number) {} }\nclass D extends B { m(): number { return super.w; } }\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].1.starts_with("the setter `w` hides the "),
            "{found:?}"
        );
    }
}

/// What the programs of I-1045 declare.
const GENERICS: &str = "class W { v = 1; set w(n: number) { this.v = n; } }
class X extends W { get w(): number { return 9; } set w(n: number) { this.v = n; } }
class Maybe { set w(n: number | undefined) { } }
function get<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }
function first<T, K extends keyof T>(xs: readonly T[], k: K): T[K] | null { for (const x of xs) { return x[k]; } return null; }
function pluck<T, K extends keyof T>(xs: T[], k: K): T[K][] { return xs.map((x) => x[k]); }
interface Sink<A> { put(a: A): void; }
function sink<T, K extends keyof T>(o: T, k: K): Sink<T[K]> { return { put: (a: T[K]): void => { o[k] = a; } }; }
function set<T, K extends keyof T>(o: T, k: K, v: T[K]): T[K] { o[k] = v; return v; }
function ro<T>(x: T): Readonly<T> { return x; }
function opt<T>(x: T): Partial<T> { return x; }
function same<T>(x: T): { [K in keyof T]: T[K] } { return x; }
function pick<T, K extends keyof T>(o: T, ...ks: K[]): Pick<T, K> { return o; }
function patched<T>(x: T, part: Partial<T>): Readonly<T> { return x; }
function made<T>(text: string): Readonly<T> | null { return null; }
function id<T>(x: T): T { return x; }
function take(p: { readonly w: number }): number { return p.w; }
";

#[test]
fn a_setter_a_generic_reads_by_a_key_is_write_only() {
    for (body, at) in [
        ("console.log(get(o, \"w\"));", "get(o, \"w\")"),
        (
            "const n: number = get(new W(), \"w\"); console.log(n);",
            "get(new W(), \"w\")",
        ),
        (
            "console.log(get(o, d ? \"v\" : \"w\"));",
            "get(o, d ? \"v\" : \"w\")",
        ),
    ] {
        write_only(
            &format!("{GENERICS}function f(o: W, d: boolean): void {{ {body} }}\n"),
            &[at],
        );
    }
    for body in [
        "console.log(get(o, \"v\"), pluck([o], \"v\"));",
        // A getter beside it, a type with the `undefined` the read gives.
        "console.log(get(new X(), \"w\"), get(new Maybe(), \"w\"));",
        // A result that only holds a `T[K]` may be a value that read none.
        "console.log(first([o], \"w\") === null, pluck([o], \"w\").length);",
        "sink(o, \"w\").put(7); console.log(o.v);",
        // A `T[K]` the function is given.
        "console.log(set(o, \"w\", 3));",
    ] {
        accepted(&format!(
            "{GENERICS}function f(o: W, d: boolean): void {{ {body} }}\n"
        ));
    }
}

#[test]
fn a_setter_read_off_what_a_call_makes_of_its_type_is_write_only() {
    for (body, at) in [
        ("console.log(ro(o).w);", "ro(o).w"),
        ("console.log(same(o)[\"w\"]);", "same(o)[\"w\"]"),
        (
            "console.log(pick(o, \"v\", \"w\").w);",
            "pick(o, \"v\", \"w\").w",
        ),
        ("const r = ro(o); console.log(r.v, r.w);", "r.w"),
        (
            "const r = ro(o); const q = d ? r : r; console.log(q.w);",
            "q.w",
        ),
        ("const { w } = ro(o); console.log(w);", "w"),
        ("let w: number; ({ w } = ro(o)); console.log(w);", "w"),
        // A use of it at a type that reads the property.
        ("console.log(take(ro(o)));", "ro(o)"),
        ("const r = ro(o); console.log(take(r));", "r"),
        (
            "console.log(Object.assign(o, { w: 3 }).w);",
            "Object.assign(o, { w: 3 }).w",
        ),
        (
            "const r = Object.assign(o, { w: 3 }); console.log(r.v, r.w);",
            "r.w",
        ),
        (
            "const { v, w } = Object.assign(o, { w: 3 }); console.log(v, w);",
            "w",
        ),
        ("const r = ro(d ? o : new Z()); console.log(r.w);", "r.w"),
    ] {
        write_only(
            &format!(
                "{GENERICS}class Z {{ v = 2; set w(n: number) {{ this.v = n; }} }}\nfunction f(o: W, d: boolean): void {{ {body} }}\n"
            ),
            &[at],
        );
    }
    for body in [
        "const r = ro(o); console.log(r.v, id(r).v);",
        "const { v } = pick(o, \"v\", \"w\"); console.log(v);",
        "console.log(opt(o).w, ro(new X()).w);",
        // A use of a union of its views, at the same type.
        "const r = ro(u); console.log([r].map((q) => q.v), (({ v }) => v)(r));",
        // A test told the value to be another member, or of the class below.
        "const r = ro(o); if (r instanceof X) { console.log(r.w, take(r)); }",
        "const r = ro(k); if (r.kind === \"p\") { const { w } = r; console.log(r.w, w, take(r)); }",
        "const r = Object.assign(k, { t: 1 }); if (r.kind === \"p\") { console.log(r.w); }",
        "const r = ro(o); console.log((r as X).w);",
        // A view of a union with a member that has the property.
        "const r = ro(u); if (!(r instanceof W)) { console.log(r.w, take(r)); }",
        "const r = pick(u, \"v\", \"w\"); if (r instanceof W) { return; } const { w } = r; console.log(w);",
        // The function gives no `W` at all, or may be given an `X`.
        "console.log(made<W>(\"\")?.w, patched(o, { w: 3 }).w);",
        // The write runs the setter; the value is a `W`.
        "Object.assign(o, { w: 3 }); const r: W = Object.assign(o, { w: 3 }); r.w = 4; const s = Object.assign(o, { w: 3 }); s.w = 5; console.log(r.v, s.v);",
        "console.log(Object.assign({ w: 1 }, { w: 3 }).w, Object.assign(new X(), { w: 3 }).w);",
    ] {
        accepted(&format!(
            "{GENERICS}class K {{ readonly kind = \"k\"; v = 1; set w(n: number) {{ this.v = n; }} }}\nfunction f(o: W, u: W | {{ v: number; w: number }}, k: K | {{ readonly kind: \"p\"; w: number }}): void {{ {body} }}\n"
        ));
    }
}

#[test]
fn a_cast_to_a_type_that_reads_a_setter_is_write_only() {
    for (body, at) in [
        ("console.log((o as { w: number }).w);", "o as { w: number }"),
        (
            "const r = <{ readonly w: number }>o; console.log(r.w);",
            "<{ readonly w: number }>o",
        ),
        ("console.log((n as { w: number }).w);", "n as { w: number }"),
    ] {
        write_only(
            &format!("{GENERICS}function f(o: W, n: W | null): void {{ {body} }}\n"),
            &[at],
        );
    }
    for body in [
        // A class that derives from it, which a test tells; what the type
        // does not read; the setter again; `undefined`.
        "console.log((o as X).w);",
        "console.log((o as { v: number }).v);",
        // Which member of the union the value is.
        "console.log((u as { w: number }).w);",
        "const s = o as { set w(n: number) }; s.w = 3;",
        "console.log((o as { readonly w?: number }).w);",
        "console.log((o as W).v, o satisfies W);",
    ] {
        accepted(&format!(
            "{GENERICS}function f(o: W, u: W | {{ w: number }}): void {{ {body} }}\n"
        ));
    }
}

#[test]
fn many_uses_of_calls_with_a_setter_are_read_within_a_time_bound() {
    // Each `const` of the one before it, and each read many times.
    let mut body = String::from("const r0 = ro(o);");
    for at in 1..1_500 {
        write!(body, " const r{at} = r{};", at - 1).unwrap();
    }
    body.push_str(&" r1499.v;".repeat(1_500));
    body.push_str(&" get(o, \"v\"); ro(o).v;".repeat(1_500));
    let started = Instant::now();
    accepted(&format!("{GENERICS}function f(o: W): void {{ {body} }}\n"));
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_generic_over_an_alias_that_grows_without_end_is_read_within_a_time_bound() {
    // Each step of `J` is a new type: the parameters are read so far, once
    // for each function.
    let mut source = String::from("class W { v = 1; set w(n: number) { this.v = n; } }\n");
    let mut calls = String::new();
    for at in 0..16 {
        write!(
            source,
            "type J{at}<T, U> = [T, J{at}<U, T | U[]>] | [];\nfunction f{at}<T>(t: T, x?: J{at}<T, T>): number {{ return 1; }}\nfunction r{at}<T>(t: T): J{at}<T, T> {{ return []; }}\n"
        )
        .unwrap();
        write!(calls, "f{at}(new W()); r{at}(new W()); ").unwrap();
    }
    write!(source, "function main(): void {{ {calls} }}\nmain();\n").unwrap();
    let started = Instant::now();
    accepted(&source);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

/// The message of the row `spread-normalized-member`.
fn beside_a_spread(name: &str) -> String {
    format!(
        "TypeScript types `{name}` by the type beside an object literal that does not list it, but the value may be that literal, whose spread may hold a `{name}` of any type"
    )
}

const DECLARE_SPREAD: &str =
    "give the spread value a type that declares the property, or read the property off that value";

/// A value that may lack `b` by its type, and the value a literal spreads.
const BESIDE: &str = "o: { a: number; b?: number } | undefined, x: { a: number }, c: boolean";

#[test]
fn a_member_a_spread_may_hold_beside_a_type_that_lists_it_is_rejected() {
    // Row `spread-normalized-member` (O-584): each read of `b` may give what
    // `x` holds.
    for (body, at) in [
        ("console.log((o || { ...x }).b);", "(o || { ...x }).b"),
        (
            "console.log((o ?? { ...x })[\"b\"]);",
            "(o ?? { ...x })[\"b\"]",
        ),
        ("console.log((o ?? { ...x })?.b);", "(o ?? { ...x })?.b"),
        (
            "console.log((c && o ? o : { ...x }).b);",
            "(c && o ? o : { ...x }).b",
        ),
        (
            "console.log((o ?? { ...x, a: 2 }).b);",
            "(o ?? { ...x, a: 2 }).b",
        ),
        // Of a member or an element of a value the expression makes.
        ("console.log([o ?? { ...x }][0].b);", "[o ?? { ...x }][0].b"),
        (
            "console.log(({ p: o ?? { ...x } }).p.b);",
            "({ p: o ?? { ...x } }).p.b",
        ),
        (
            "console.log((o ?? ({ ...x } satisfies { a: number })).b);",
            "(o ?? ({ ...x } satisfies { a: number })).b",
        ),
        (
            "console.log(({ p: o ?? { ...x } } as const).p.b);",
            "({ p: o ?? { ...x } } as const).p.b",
        ),
        // A pattern's element, with a default and without, an assignment's, a
        // loop's, a nested default's and a parameter's.
        ("const { b } = o ?? { ...x }; console.log(b);", "b"),
        ("const { b = 7 } = o ?? { ...x }; console.log(b);", "b"),
        (
            "let b: number | undefined; ({ b } = o ?? { ...x }); console.log(b);",
            "b",
        ),
        (
            "for (const { b } of [o ?? { ...x }]) { console.log(b); }",
            "b",
        ),
        (
            "const { p: { b } = { ...x } } = { p: o }; console.log(b);",
            "b",
        ),
        (
            "const g = ({ b } = o ?? { ...x }): void => { console.log(b); }; g();",
            "b",
        ),
    ] {
        rejected(BESIDE, body, at, &beside_a_spread("b"), DECLARE_SPREAD);
    }
    // Of an index signature that types the read, and of a chain.
    rejected(
        "o: { a: number; [k: string]: number } | undefined, x: { a: number }",
        "console.log((o ?? { ...x }).b);",
        "(o ?? { ...x }).b",
        &beside_a_spread("b"),
        DECLARE_SPREAD,
    );
    rejected(
        "o: { n?: { a: number; b?: number } } | undefined, x: { a: number }",
        "console.log((o ?? { n: { ...x } }).n?.b);",
        "(o ?? { n: { ...x } }).n?.b",
        &beside_a_spread("b"),
        DECLARE_SPREAD,
    );
}

#[test]
fn a_member_no_spread_may_hold_or_whose_type_is_stated_is_accepted() {
    for body in [
        // A member the literal lists, one its spread's type lists, and
        // spreads of literals written there.
        "console.log((o ?? { ...x }).a);",
        "console.log((o ?? { ...x, b: 3 }).b);",
        "const y: { a: number; b?: number } = { a: 1 }; console.log((o ?? { ...y }).b);",
        "console.log((o ?? { ...{ a: 1 } }).b);",
        "console.log((o ?? { a: 1 }).b);",
        // A write alone, and a value that is no literal of the read's.
        "(o ?? { ...x }).b = 3;",
        "console.log(o?.b);",
        "console.log((o ?? { a: x.a, ...(c ? { b: 1 } : {}) }).b);",
        // A cast, an annotation or a context states the type (O-600).
        "console.log((o ?? ({ ...x } as { a: number; b?: number })).b);",
        "console.log(({ p: o ?? { ...x } } as { p: { a: number; b?: number } }).p.b);",
        "const { b }: { a: number; b?: number } = o ?? { ...x }; console.log(b);",
        "const g = ({ b }: { a: number; b?: number } = o ?? { ...x }): void => { console.log(b); }; g();",
        "const g: (v: { a: number; b?: number }) => void = ({ b } = o ?? { ...x }) => { console.log(b); }; g({ a: 1 });",
        // One the join made of it, held by a variable.
        "const y = o ?? { ...x }; console.log(y.b);",
    ] {
        accepted(&program(BESIDE, body));
    }
    // One a spread's literal lists only by another name than the type's: the
    // default's row (O-149) comes first.
    let (at, message, _) = found(&program(
        "x: { a: number }",
        "const { b = 1 } = { ...x }; console.log(b);",
    ))
    .remove(0);
    assert_eq!(at, "b");
    assert!(message.contains("by its default alone"), "{message}");
}

#[test]
fn a_held_spread_beside_a_type_that_lists_a_member_is_rejected_at_the_join() {
    // A literal a variable holds is no fresh one: row
    // `optional-member-width` (O-33), and no error of these rows' beside it.
    for (body, at) in [
        ("console.log((o || e[0]).b);", "e[0]"),
        ("const { b } = o ?? e[0]; console.log(b);", "e[0]"),
    ] {
        let source = program(BESIDE, &format!("const e = []; e.push({{ ...x }}); {body}"));
        let found = found(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!(found[0].0, at, "{source}");
        assert!(found[0].1.contains("is not assignable to"), "{found:#?}");
    }
}

#[test]
fn long_chains_and_joins_with_spreads_are_read_within_a_time_bound() {
    // A chain of 2,000 accesses off a join, a join of 500 literals, and a
    // pattern of 500 names of a join of 500.
    let mut source = String::from(
        "interface N { a: number; n: N; b?: number }\nfunction f(o: N | undefined, x: N, c: boolean): void {\n  console.log((o ?? { ...x })",
    );
    source.push_str(&".n".repeat(2_000));
    source.push_str(".b);\n  console.log((");
    source.push_str(&"c ? { ...x } : ".repeat(500));
    source.push_str("x).b);\n  const { ");
    for i in 0..500 {
        let _ = write!(source, "a: a{i}, ");
    }
    source.push_str("} = ");
    source.push_str(&"c ? { ...x } : ".repeat(500));
    source.push_str("x;\n}\n");
    let started = Instant::now();
    let _ = found(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
