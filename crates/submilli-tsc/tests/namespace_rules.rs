//! The rule after the check of a write to a built-in namespace's member
//! (the operator's O-151, D-410; INT-054, `namespace_rules`), through the
//! API: each write TypeScript accepts is rejected (STC0038) in `submilli`
//! mode with its repair, at the written member (or `Object.assign`'s
//! target), and the lowering reports nothing of its own there (INT-026);
//! each edge the rule leaves alone adds no error of its own. TypeScript
//! accepts each rejected program (`tsc --strict`, with the lib's
//! namespaces).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

/// A function of the script to write over a namespace's member.
const F: &str = "function f(x: number): number {\n  return x;\n}\n";

/// Each diagnostic of `source`: the text it is at, its message and its
/// help; but row `method-slot-write`'s errors, which a write of a
/// namespace's method (`console.log`) gets beside this rule's (O-192,
/// PRF-024, D-949; tested in `tests/member_rules.rs`), each asserted at
/// the span of another diagnostic, the namespace's.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let (methods, others): (Vec<Diagnostic>, Vec<Diagnostic>) = diagnostics
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(common::METHOD_WRITE));
    for method in &methods {
        assert!(
            others.iter().any(|other| other.span == method.span),
            "{source}\n{method:#?}"
        );
    }
    located(source, &others)
}

fn located(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String, Vec<String>)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// The diagnostics of `source` that are STC0038's, at their texts.
fn rule_errors(source: &str) -> Vec<(String, String)> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("is read-only"))
        .map(|(at, message, _)| (at, message))
        .collect()
}

/// The message of a write of `member` of `namespace` (`member` is its
/// access after the namespace's name: `.floor`, `[0]`).
fn written(namespace: &str, member: &str) -> String {
    let member = access(member);
    format!(
        "`{namespace}{member}` is written, but Submilli's built-in namespace `{namespace}` is read-only"
    )
}

/// A member's name as its access: `.floor` for a name, the element access
/// (`[0]`) as it is given.
fn access(member: &str) -> String {
    if member.starts_with('[') {
        member.to_string()
    } else {
        format!(".{member}")
    }
}

/// That `source`, `F` before it, has exactly one diagnostic: the rule's
/// write of `namespace.member` at `at`.
fn rejected_write(source: &str, at: &str, namespace: &str, member: &str) {
    let source = format!("{F}{source}");
    let found = found(&source);
    let accessed = access(member);
    // (A spread of `console` copies its members, which are enumerable.)
    let copies = if namespace == "console" {
        String::new()
    } else {
        format!(
            " (`{{ ...{namespace} }}` copies nothing, as a built-in namespace's members are not enumerable)"
        )
    };
    let expected = vec![(
        at.to_string(),
        written(namespace, member),
        vec![format!(
            "declare a function or an object of the program's own and use it where `{namespace}{accessed}` was{copies}"
        )],
    )];
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_write_of_a_namespaces_member_is_rejected_with_its_repair() {
    // Each write TypeScript takes as an assignment target: `=`, a compound
    // and a logical assignment, a destructuring assignment's target, a
    // `for…of` loop's.
    rejected_write("Math.floor = f;\n", "Math.floor", "Math", "floor");
    rejected_write("Math.floor ||= f;\n", "Math.floor", "Math", "floor");
    rejected_write("Math.floor ??= f;\n", "Math.floor", "Math", "floor");
    rejected_write("[Math.floor] = [f];\n", "Math.floor", "Math", "floor");
    rejected_write(
        "({ a: Math.floor } = { a: f });\n",
        "Math.floor",
        "Math",
        "floor",
    );
    rejected_write(
        "for (Math.floor of [f]) {\n}\n",
        "Math.floor",
        "Math",
        "floor",
    );
    // A nested namespace, by its dotted names; `console`, the prelude's
    // value.
    rejected_write(
        "Temporal.Now.timeZoneId = () => \"UTC\";\n",
        "Temporal.Now.timeZoneId",
        "Temporal.Now",
        "timeZoneId",
    );
    rejected_write(
        "console.log = (...data: unknown[]) => {};\n",
        "console.log",
        "console",
        "log",
    );
}

#[test]
fn a_write_that_typescript_rejects_is_its_error_alone() {
    // A compound assignment and an update of a function are the pin's
    // errors; the rule adds its own (the write TypeScript checks).
    let source = format!("{F}Math.floor++;\n");
    assert_eq!(
        rule_errors(&source),
        [("Math.floor".to_string(), written("Math", "floor"))]
    );
    // A `const` member is the pin's TS2540, which the rule leaves alone, as
    // is `JSON`'s readonly `parse`.
    for source in [
        "Math.PI = 3;\n",
        "Math.PI += 1;\n",
        "JSON.parse = (text: string) => 1;\n",
    ] {
        let found = found(source);
        assert!(rule_errors(source).is_empty(), "{source}\n{found:?}");
        assert!(
            found
                .iter()
                .any(|(_, message, _)| message.contains("read-only property")),
            "{source}\n{found:?}"
        );
    }
    // A `delete` of a member, no namespace's member being optional, is the
    // pin's TS2790.
    let source = "delete Math.floor;\n";
    assert!(rule_errors(source).is_empty(), "{:?}", found(source));
    assert!(!found(source).is_empty());
}

#[test]
fn the_receiver_is_the_namespace_through_what_names_it() {
    // Through parentheses, a comma's right operand, `!`, `satisfies` and a
    // cast to its own type; by a literal key.
    rejected_write("(Math).floor = f;\n", "(Math).floor", "Math", "floor");
    rejected_write(
        "function g(): number {\n  return 1;\n}\n(g(), Math).floor = f;\n",
        "(g(), Math).floor",
        "Math",
        "floor",
    );
    rejected_write("Math!.floor = f;\n", "Math!.floor", "Math", "floor");
    rejected_write(
        "(Math satisfies typeof Math).floor = f;\n",
        "(Math satisfies typeof Math).floor",
        "Math",
        "floor",
    );
    rejected_write(
        "(Math as typeof Math).floor = f;\n",
        "(Math as typeof Math).floor",
        "Math",
        "floor",
    );
    rejected_write("Math[\"abs\"] = f;\n", "Math[\"abs\"]", "Math", "abs");
    rejected_write("Math[`abs`] = f;\n", "Math[`abs`]", "Math", "abs");
    // A member the namespace does not declare is the pin's error alone
    // (TS2339, TS7053).
    for source in [
        "Math[0] = f;\n",
        "Math[\"a b\"] = f;\n",
        "(Math as { extra: number }).extra = 1;\n",
        "Math.extra = f;\n",
    ] {
        let source = format!("{F}{source}");
        assert!(
            rule_errors(&source).is_empty(),
            "{source}\n{:?}",
            found(&source)
        );
        assert!(!found(&source).is_empty(), "{source}");
    }
}

#[test]
fn a_member_named_by_no_literal_is_the_namespaces() {
    // A key of a literal type the checker reads the member by: the
    // namespace alone.
    let source = format!("{F}const k: \"floor\" = \"floor\";\nMath[k] = f;\n");
    assert_eq!(
        found(&source),
        [(
            "Math[k]".to_string(),
            "a member of `Math` is written, but Submilli's built-in namespace `Math` is read-only".to_string(),
            vec!["declare an object of the program's own and use it where `Math` was (`{ ...Math }` copies nothing, as a built-in namespace's members are not enumerable)".to_string()],
        )]
    );
}

#[test]
fn a_script_namespace_or_a_missing_target_is_no_finding() {
    // A script's namespace that merges with a global one is the script's
    // (refused, `namespaces`); `Object.assign()` with no target under a
    // directive: no error of the rule's.
    for source in [
        "namespace Math {\n  export let extra = 1;\n}\nMath.floor = (x: number) => x;\n",
        "// @ts-ignore\nObject.assign();\n",
    ] {
        assert!(
            rule_errors(source).is_empty(),
            "{source}\n{:?}",
            found(source)
        );
    }
}

#[test]
fn a_long_chain_of_aliases_is_resolved_once() {
    // 100,000 `const` aliases, the last one written, then each of 5,000
    // more: each alias resolved once (the walk marks a symbol where it
    // meets it, the rust review, round 2).
    let mut source = String::from(F);
    source.push_str("const a0 = Math;\n");
    for index in 1..100_000 {
        let _ = writeln!(source, "const a{index} = a{};", index - 1);
    }
    source.push_str("a99999.floor = f;\n");
    for index in 0..5_000 {
        let _ = writeln!(source, "a{index}.floor = f;");
    }
    let started = Instant::now();
    assert_eq!(rule_errors(&source).len(), 5_001);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_const_alias_of_the_namespace_is_the_namespace() {
    // Through `const` aliases, a chain of them too (whose declarations read
    // the namespace as a value, CD-018's refusal).
    for (source, at, namespace, member) in [
        (
            "const m = Math;\nm.floor = f;\n",
            "m.floor",
            "Math",
            "floor",
        ),
        (
            "const a = Math;\nconst b = (a);\nb.floor = f;\n",
            "b.floor",
            "Math",
            "floor",
        ),
        (
            "const n = Temporal.Now;\nn.timeZoneId = () => \"UTC\";\n",
            "n.timeZoneId",
            "Temporal.Now",
            "timeZoneId",
        ),
        (
            "const c = console;\nc.log = (...data: unknown[]) => {};\n",
            "c.log",
            "console",
            "log",
        ),
        // An exported alias, whose reads resolve to its local symbol
        // (INT-025, I-197).
        (
            "export const m = Math;\nm.floor = f;\n",
            "m.floor",
            "Math",
            "floor",
        ),
        (
            "export const a = Math;\nexport const b = a;\nb.floor = f;\n",
            "b.floor",
            "Math",
            "floor",
        ),
    ] {
        let source = format!("{F}{source}");
        assert_eq!(
            rule_errors(&source),
            [(at.to_string(), written(namespace, member))],
            "{source}"
        );
    }
}

/// The message of a write of `member` through a value of `namespace`'s
/// type named `value`.
fn written_through(value: &str, namespace: &str, member: &str) -> String {
    format!(
        "`{value}.{member}` is written, and `{value}` has the type of Submilli's built-in namespace `{namespace}`, which is read-only"
    )
}

#[test]
fn a_value_of_the_namespaces_type_is_rejected_by_its_type() {
    // "Where the checker sees the namespace's type" (the row's words, D-433):
    // a value that may hold the namespace (`console`, which lowers as a
    // value, reaches a write through a `let`, a parameter, a conditional,
    // an element) and a program's own object of its type, whose method the
    // back end calls as the built-in's anyway (I-267). Named by the value
    // where it is a name as written, else as "a value".
    let repair = |namespace: &str| {
        format!(
            "where it holds `{namespace}`, declare a function or an object of the program's own and use it instead; where it holds an object of the program's own, give the object a type of its own rather than `{namespace}`'s"
        )
    };
    for (source, at, value, namespace, member) in [
        (
            "let c = console;\nc.log = (...data: unknown[]) => {};\n",
            "c.log",
            "c",
            "console",
            "log",
        ),
        (
            "function setLog(c: Console): void {\n  c.log = (...data: unknown[]) => {};\n}\nsetLog(console);\n",
            "c.log",
            "c",
            "console",
            "log",
        ),
        (
            "const mine: Console = { log: (...data: unknown[]) => {} };\nmine.log = (...data: unknown[]) => {};\n",
            "mine.log",
            "mine",
            "console",
            "log",
        ),
        (
            "function w(m: typeof Math): void {\n  m.floor = (x: number) => x;\n}\n",
            "m.floor",
            "m",
            "Math",
            "floor",
        ),
        (
            "function w(n: typeof Temporal.Now): void {\n  n.timeZoneId = () => \"UTC\";\n}\n",
            "n.timeZoneId",
            "n",
            "Temporal.Now",
            "timeZoneId",
        ),
    ] {
        assert_eq!(
            found(source),
            [(
                at.to_string(),
                written_through(value, namespace, member),
                vec![repair(namespace)]
            )],
            "{source}"
        );
    }
    // A value no name names; `Object.assign` onto a `let`.
    for (source, at, message) in [
        (
            "const b = Math.random() > 2;\n(b ? console : console).log = (...data: unknown[]) => {};\n",
            "(b ? console : console).log",
            "a member of a value is written, and the value has the type of Submilli's built-in namespace `console`, which is read-only",
        ),
        (
            "[console][0].log = (...data: unknown[]) => {};\n",
            "[console][0].log",
            "a member of a value is written, and the value has the type of Submilli's built-in namespace `console`, which is read-only",
        ),
        (
            "let c = console;\nObject.assign(c, {});\n",
            "c",
            "`Object.assign` writes members of `c`, which has the type of Submilli's built-in namespace `console`, which is read-only",
        ),
    ] {
        let found: Vec<(String, String)> = found(source)
            .into_iter()
            .map(|(at, message, _)| (at, message))
            .collect();
        assert_eq!(found, [(at.to_string(), message.to_string())], "{source}");
    }
}

#[test]
fn a_value_that_may_hold_the_namespace_is_rejected_by_its_type() {
    // The receiver as written (`c!` of a `Console | undefined` is
    // `Console`), a type parameter whose constraint is the namespace's
    // type, a union with a member of it (the behavior fix check, round 2).
    for (source, at) in [
        (
            "function f(c: Console | undefined): void {\n  c!.log = (...data: unknown[]) => {};\n}\n",
            "c!.log",
        ),
        (
            "function f<T extends Console>(c: T): void {\n  c.log = (...data: unknown[]) => {};\n}\n",
            "c.log",
        ),
        (
            "function f(c: Console | { log: (...data: unknown[]) => void }): void {\n  c.log = (...data: unknown[]) => {};\n}\n",
            "c.log",
        ),
        (
            "function f<T extends typeof Math>(m: T): void {\n  m.floor = (x: number) => x;\n}\n",
            "m.floor",
        ),
    ] {
        let errors = rule_errors(source);
        assert_eq!(errors.len(), 1, "{source}\n{:?}", found(source));
        assert_eq!(errors[0].0, at, "{source}");
    }
    // A type parameter of no such constraint, a union of no such member:
    // none.
    for source in [
        "function f<T extends { log: () => void }>(c: T): void {\n  c.log = () => {};\n}\n",
        "function f(c: { log: () => void } | undefined): void {\n  c!.log = () => {};\n}\n",
    ] {
        assert!(
            rule_errors(source).is_empty(),
            "{source}\n{:?}",
            found(source)
        );
    }
}

#[test]
fn a_key_of_a_union_of_literals_writes_each_member_it_names() {
    // A key of literal types resolves no single symbol: each literal's
    // member is the namespace's (the rust review, round 3); one that names
    // no member is the pin's error.
    for (source, at) in [
        (
            "const key: \"floor\" | \"ceil\" = Math.random() > 2 ? \"floor\" : \"ceil\";\nMath[key] = f;\n",
            "Math[key]",
        ),
        (
            "const key: \"floor\" | \"ceil\" = Math.random() > 2 ? \"floor\" : \"ceil\";\nfunction w(m: typeof Math): void {\n  m[key] = f;\n}\n",
            "m[key]",
        ),
    ] {
        let source = format!("{F}{source}");
        let found = found(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert_eq!(found[0].0, at, "{source}");
        assert!(found[0].1.contains("is read-only"), "{found:?}");
    }
    // A key of a literal that names no member, or a readonly one: none of
    // the rule's.
    for source in [
        "function w(key: \"floor\" | \"nothing\"): void {\n  // @ts-ignore\n  Math[key] = f;\n}\n",
        "function w(key: \"floor\" | \"PI\"): void {\n  // @ts-ignore\n  Math[key] = f;\n}\n",
    ] {
        let source = format!("{F}{source}");
        assert!(
            rule_errors(&source).is_empty(),
            "{source}\n{:?}",
            found(&source)
        );
    }
    // A key of a type no literal is, or of a union with such a member (a
    // `string`, a `number`, a template literal type, a branded literal):
    // the guard ahead of the checker's `getPropertyNameFromType`, which
    // takes literals only (the rust reviews, rounds 3 and 4). No error of
    // the rule's, and no internal failure.
    for key in [
        "string",
        "\"floor\" | number",
        "`fl${string}`",
        "\"floor\" & { b: 1 }",
    ] {
        let source =
            format!("{F}function w(k: {key}): void {{\n  // @ts-ignore\n  Math[k] = f;\n}}\n");
        let found = found(&source);
        assert!(rule_errors(&source).is_empty(), "{source}\n{found:?}");
        assert!(
            found
                .iter()
                .all(|(_, message, _)| !message.contains("internal compiler failure")),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn a_type_parameter_of_no_constraint_holds_no_namespace() {
    // A type parameter with no constraint, or a circular one, has no base
    // constraint (the checker's nil), which the type's walk skips (the
    // rust review, round 4). No error of the rule's, and no internal
    // failure.
    for source in [
        "function w<T>(c: T): void {\n  // @ts-ignore\n  c.log = 1;\n}\n",
        "// @ts-ignore\nfunction w<T extends U, U extends T>(c: T): void {\n  // @ts-ignore\n  c.log = 1;\n}\n",
    ] {
        let found = found(source);
        assert!(rule_errors(source).is_empty(), "{source}\n{found:?}");
        assert!(
            found
                .iter()
                .all(|(_, message, _)| !message.contains("internal compiler failure")),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn the_rules_remaining_forms_each_have_their_message() {
    // A `const` whose initializer names no single symbol (a conditional):
    // no alias, but its type is the namespace's.
    let source =
        format!("{F}const b = Math.random() > 2;\nconst m = b ? Math : Math;\nm.floor = f;\n");
    assert_eq!(
        rule_errors(&source),
        [("m.floor".to_string(), written_through("m", "Math", "floor"))]
    );
    // An intersection with the namespace's type; `JSON` by its type,
    // through `Object.assign`.
    for (source, at, message) in [
        (
            "function w(c: Console & { extra: number }): void {\n  c.log = (...data: unknown[]) => {};\n}\n",
            "c.log",
            written_through("c", "console", "log"),
        ),
        (
            "function w(j: typeof JSON): void {\n  Object.assign(j, {});\n}\n",
            "j",
            "`Object.assign` writes members of `j`, which has the type of Submilli's built-in namespace `JSON`, which is read-only".to_string(),
        ),
        (
            "Object.assign([console][0], {});\n",
            "[console][0]",
            "`Object.assign` writes members of a value, which has the type of Submilli's built-in namespace `console`, which is read-only".to_string(),
        ),
        (
            "function w(c: Console, k: \"log\" | \"log\"): void {\n  c[k] = (...data: unknown[]) => {};\n}\n",
            "c[k]",
            "a member of `c` is written, and `c` has the type of Submilli's built-in namespace `console`, which is read-only".to_string(),
        ),
    ] {
        assert_eq!(
            rule_errors(source),
            [(at.to_string(), message)],
            "{source}\n{:?}",
            found(source)
        );
    }
}

#[test]
fn the_round_five_forms_are_rejected() {
    // A `const` of no initializer (a `for…of` binding over an array of the
    // namespace): by its type (the rust review, round 5).
    for (source, at, value, namespace, member) in [
        (
            "for (const m of [Math]) {\n  m.floor = f;\n}\n",
            "m.floor",
            "m",
            "Math",
            "floor",
        ),
        (
            "for (const c of [console]) {\n  c.log = (...data: unknown[]) => {};\n}\n",
            "c.log",
            "c",
            "console",
            "log",
        ),
    ] {
        let source = format!("{F}{source}");
        let found = found(&source);
        assert_eq!(
            rule_errors(&source),
            [(at.to_string(), written_through(value, namespace, member))],
            "{source}\n{found:?}"
        );
        assert!(
            found
                .iter()
                .all(|(_, message, _)| !message.contains("internal compiler failure")),
            "{found:?}"
        );
    }
    // `Object.assign` by a literal key or through a `const` alias; a key of
    // a type parameter, read through its constraint.
    for (source, at) in [
        ("Object[\"assign\"](console, {});\n", "console"),
        ("const assign = Object.assign;\nassign(Math, {});\n", "Math"),
        (
            "const a = Object.assign;\nconst b = a;\nb(JSON, {});\n",
            "JSON",
        ),
        ("let a = Object.assign;\na(Math, {});\n", "Math"),
        (
            "function w(a: typeof Object.assign): void {\n  a(console, {});\n}\n",
            "console",
        ),
        (
            "function w<K extends \"floor\" | \"ceil\">(k: K): void {\n  Math[k] = f;\n}\n",
            "Math[k]",
        ),
    ] {
        let source = format!("{F}{source}");
        let errors = rule_errors(&source);
        assert_eq!(errors.len(), 1, "{source}\n{:?}", found(&source));
        assert_eq!(errors[0].0, at, "{source}");
    }
    // A function of the program's own of `assign`'s shape, and a callee of
    // no symbol and no such type: none.
    for source in [
        "function mine<T, U>(t: T, u: U): T & U {\n  return t as T & U;\n}\nmine(Math, {});\n",
        "function pick(): (t: object, u: object) => void {\n  return (t: object, u: object) => {};\n}\npick()(Math, {});\n",
    ] {
        let source = format!("{F}{source}");
        let found: Vec<String> = found(&source)
            .into_iter()
            .map(|(_, message, _)| message)
            .collect();
        assert!(
            found
                .iter()
                .all(|message| !message.contains("`Object.assign` writes")),
            "{source}\n{found:?}"
        );
    }
    // A key of a type parameter of no constraint: none.
    let source = format!("{F}function w<K>(k: K): void {{\n  // @ts-ignore\n  Math[k] = f;\n}}\n");
    assert!(rule_errors(&source).is_empty(), "{:?}", found(&source));
}

#[test]
fn a_type_parameters_key_is_the_rules_whatever_its_members() {
    // TypeScript checks no readonly member of a type parameter's key, so
    // the write is the rule's whatever its constraint's members are (the
    // rust review, round 6, and its fix check).
    let source = format!(
        "{F}function g<K extends \"floor\" | \"PI\">(k: K, v: (typeof Math)[K]): void {{\n  Math[k] = v;\n}}\n"
    );
    assert_eq!(rule_errors(&source).len(), 1, "{:?}", found(&source));
    let source = format!(
        "{F}function g<K extends \"PI\" | \"E\">(k: K, v: number): void {{\n  Math[k] = v;\n}}\n"
    );
    assert_eq!(rule_errors(&source).len(), 1, "{:?}", found(&source));
}

#[test]
fn a_cycle_of_aliases_ends() {
    // A `const` that aliases itself or another that aliases it, under a
    // directive: the walk ends, with no error of the rule's.
    for source in [
        "// @ts-ignore\nconst a: { floor: number } = a;\na.floor = 1;\n",
        "// @ts-ignore\nconst a: { floor: number } = b;\n// @ts-ignore\nconst b: { floor: number } = a;\na.floor = 1;\n",
    ] {
        assert!(
            rule_errors(source).is_empty(),
            "{source}\n{:?}",
            found(source)
        );
    }
}

#[test]
fn a_value_the_checker_types_otherwise_is_no_namespace() {
    // An object of the script's, a cast to `any` (row `no-any`'s), a
    // package's namespace binding (TypeScript keeps an import's members
    // read-only), a local that shadows the name: no error of the rule's.
    for source in [
        "const o = { floor: (x: number) => x };\no.floor = (x: number) => x + 1;\n",
        "function g(): void {\n  const Math = { floor: (x: number) => x };\n  Math.floor = (x: number) => x + 1;\n}\n",
        "(Math as any).extra = 1;\n",
        "import * as uuid from \"submilli:uuid\";\nuuid.v4 = () => \"x\";\n",
    ] {
        assert!(
            rule_errors(source).is_empty(),
            "{source}\n{:?}",
            found(source)
        );
    }
    // A read, a call, a namespace's function read as a value: none.
    let source = "const a = Math.floor(1.5);\nconst g = Math.floor;\nconst n = Temporal.Now.timeZoneId();\nconsole.log(a, g(2.5), n);\n";
    assert!(found(source).is_empty(), "{:?}", found(source));
}

#[test]
fn object_assign_onto_a_namespace_is_rejected_at_its_target() {
    let expected = |namespace: &str| {
        (
            format!(
                "`Object.assign` writes members of `{namespace}`, but Submilli's built-in namespace `{namespace}` is read-only"
            ),
            vec![if namespace == "console" {
                "assign onto an object of the program's own instead, such as `Object.assign({}, …)`"
                    .to_string()
            } else {
                format!(
                    "assign onto an object of the program's own instead, such as `Object.assign({{}}, …)` (`{{ ...{namespace} }}` copies nothing, as a built-in namespace's members are not enumerable)"
                )
            }],
        )
    };
    for (source, at, namespace) in [
        (
            "Object.assign(Math, { floor: (x: number) => x });\n",
            "Math",
            "Math",
        ),
        ("(Object).assign(JSON, {});\n", "JSON", "JSON"),
        ("(Object.assign)(console, {});\n", "console", "console"),
        (
            "Object.assign(Temporal.Now, {});\n",
            "Temporal.Now",
            "Temporal.Now",
        ),
        // At the namespace through a comma, where the lowering's refusal of
        // it as a value is (the rust review, round 1).
        ("Object.assign((0, JSON), {});\n", "JSON", "JSON"),
    ] {
        let (message, help) = expected(namespace);
        let found = found(source);
        assert!(
            found.contains(&(at.to_string(), message, help)),
            "{source}\n{found:?}"
        );
        assert!(
            found
                .iter()
                .all(|(_, message, _)| !message.starts_with("this compiler cannot lower")),
            "the rule's error covers the lowering's: {source}\n{found:?}"
        );
    }
    // A target that is no namespace, a source that is one, a spread target,
    // another `Object` function, another `assign`: none.
    for source in [
        "const o = Object.assign({}, { a: 1 });\n",
        "const o = Object.assign({ a: 1 }, Math);\n",
        "const t: [typeof Math, {}] = [Math, {}];\nObject.assign(...t);\n",
        "const k = Object.keys(Math);\n",
        "const O = { assign(t: unknown, s: unknown): void {} };\nO.assign(Math, {});\n",
        "function assign(t: unknown, s: unknown): void {}\nassign(Math, {});\n",
    ] {
        assert!(
            rule_errors(source).is_empty(),
            "{source}\n{:?}",
            found(source)
        );
    }
}

#[test]
fn the_rule_s_errors_are_in_source_order() {
    let source = format!(
        "{F}console.log = (...data: unknown[]) => {{}};\nMath.floor = f;\nMath.ceil = f;\n"
    );
    let at: Vec<String> = rule_errors(&source).into_iter().map(|(at, _)| at).collect();
    assert_eq!(at, ["console.log", "Math.floor", "Math.ceil"]);
}

#[test]
fn many_writes_are_checked_in_linear_time() {
    // 20,000 writes, and a receiver in 2,000 parentheses: one walk of the
    // syntax, each write's receiver read once.
    let mut source = String::from(F);
    for _ in 0..20_000 {
        source.push_str("Math.floor = f;\n");
    }
    let _ = writeln!(
        source,
        "{}Math{}.ceil = f;",
        "(".repeat(2_000),
        ")".repeat(2_000)
    );
    let started = Instant::now();
    let errors = rule_errors(&source);
    assert_eq!(errors.len(), 20_001);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
