//! Tests of the call, assignment and possibly-null hints (DIA-003).

use super::tests::{checked_alone, checked_hints, is_advice, structured};
use crate::diagnostic::{Diagnostic, Help};

/// Each diagnostic of `source` of the code `code`, with its helps as
/// `[kind] text`.
fn hints(source: &str, code: &str) -> Vec<Vec<String>> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(shown)
        .collect()
}

/// The helps of `diagnostic` as `[kind] text`.
fn shown(diagnostic: &Diagnostic) -> Vec<String> {
    diagnostic
        .help
        .iter()
        .map(|help| format!("[{}] {}", help.kind(), help.text()))
        .collect()
}

/// The helps of the one diagnostic of `code` in `source`.
fn one(source: &str, code: &str) -> Vec<String> {
    shown(&diagnostic(source, code))
}

/// The one diagnostic of `code` in `source`.
fn diagnostic(source: &str, code: &str) -> Diagnostic {
    let all = structured(source);
    let mut found: Vec<Diagnostic> = all
        .iter()
        .filter(|d| d.code.to_string() == code)
        .cloned()
        .collect();
    assert_eq!(found.len(), 1, "one {code} in {source}: {all:#?}");
    found.pop().unwrap()
}

/// Whether one of `helps` starts with `[kind]` and holds `text`.
fn has(helps: &[String], kind: &str, text: &str) -> bool {
    let prefix = format!("[{kind}] ");
    helps
        .iter()
        .any(|help| help.starts_with(&prefix) && help.contains(text))
}

fn kinds(helps: &[String]) -> Vec<&str> {
    helps
        .iter()
        .map(|help| help.get(1..help.find(']').unwrap()).unwrap())
        .collect()
}

/// `source` with each rewrite of the one diagnostic of `code` applied
/// alone, with its label.
fn applied(source: &str, code: &str) -> Vec<(String, String)> {
    diagnostic(source, code)
        .help
        .iter()
        .filter_map(|help| match help {
            Help::Rewrite {
                span,
                replacement,
                label,
            } => {
                let (start, end) = (span.start as usize, span.end as usize);
                Some((
                    format!("{}{replacement}{}", &source[..start], &source[end..]),
                    label.clone(),
                ))
            }
            _ => None,
        })
        .collect()
}

/// The programs [`applied`] gives, without the labels.
fn rewritten(source: &str, code: &str) -> Vec<String> {
    applied(source, code)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

/// The TypeScript codes of the diagnostics of `source`.
fn codes(source: &str) -> Vec<String> {
    structured(source)
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .filter(|code| code.starts_with("TS"))
        .collect()
}

// --- Calls -------------------------------------------------------------

#[test]
fn too_few_arguments_show_the_signature_and_add_named_placeholders() {
    let source = "/** Greets a user. */\nfunction greet(name: string, loud: boolean): string { return name; }\ngreet(\"u\");\n";
    let helps = one(source, "TS2554");
    assert_eq!(kinds(&helps), ["signature", "rewrite"], "{helps:?}");
    assert_eq!(
        helps[0],
        "[signature] /** Greets a user. */\ngreet(name: string, loud: boolean): string"
    );
    let applied = applied(source, "TS2554");
    assert!(applied[0].0.contains("greet(\"u\", loud);"), "{applied:?}");
    assert_eq!(
        applied[0].1,
        "add the missing argument, a placeholder named after its parameter"
    );
    // Several, in order; a call of none writes them bare.
    let source = "function f(a: number, b: string, c?: boolean) {}\nf();\n";
    assert!(rewritten(source, "TS2554")[0].contains("f(a, b);"));
    assert!(has(
        &one(source, "TS2554"),
        "rewrite",
        "add the missing arguments, placeholders named after their parameters"
    ));
}

#[test]
fn a_missing_argument_is_written_after_a_trailing_comma_and_into_a_new_of_no_list() {
    let source = "function f(a: number, b: number) {}\nf(1,);\n";
    assert!(rewritten(source, "TS2554")[0].contains("f(1, b);"));
    let source = "class C { constructor(a: number) {} }\nconst c = new C;\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "new C(a: number): C"), "{helps:?}");
    assert!(rewritten(source, "TS2554")[0].contains("new C(a);"));
    let source = "class C { constructor(a: number, b: number) {} }\nconst c = new C(1);\n";
    assert!(rewritten(source, "TS2554")[0].contains("new C(1, b);"));
}

#[test]
fn a_method_and_a_rest_arity_name_the_callee() {
    let source = "class Rest { constructor(first: number, ...ns: number[]) {} }\nnew Rest();\n";
    let helps = one(source, "TS2555");
    assert!(
        has(
            &helps,
            "signature",
            "new Rest(first: number, ...ns: number[]): Rest"
        ),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2555")[0].contains("new Rest(first);"));
    let source = "const o = { m(a: string, b: string) { return a + b; } };\no.m(\"x\");\n";
    let helps = one(source, "TS2554");
    assert!(
        has(&helps, "signature", "m(a: string, b: string): string"),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2554")[0].contains("o.m(\"x\", b);"));
    // An element access's literal key names the callee too.
    let source = "const o = { m(a: string) { return a; } };\no[\"m\"]();\n";
    assert!(has(
        &one(source, "TS2554"),
        "signature",
        "m(a: string): string"
    ));
    // A template literal key of no substitution too.
    let source = "const o = { m(a: string) { return a; } };\no[`m`]();\n";
    assert!(has(
        &one(source, "TS2554"),
        "signature",
        "m(a: string): string"
    ));
}

#[test]
fn a_missing_parameter_of_no_name_gets_no_placeholder() {
    let source = "function f({ a }: { a: number }) {}\nf();\n";
    let helps = one(source, "TS2554");
    assert_eq!(kinds(&helps), ["signature"], "{helps:?}");
}

#[test]
fn a_new_passed_as_an_argument_is_told_from_its_call_by_the_count() {
    // The inner `new` has the arity error; the outer call is fine.
    let source = "class C { constructor(a: number) {} }\nfunction take(c: C) {}\ntake(new C());\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "new C(a: number): C"), "{helps:?}");
    assert!(rewritten(source, "TS2554")[0].contains("take(new C(a));"));
    // The outer call's arity, reported at its callee, with a `new` among
    // its arguments: the outer signature.
    let source =
        "class C { constructor() {} }\nfunction take(c: C, n: number) {}\ntake(new C());\n";
    let helps = one(source, "TS2554");
    assert!(
        has(&helps, "signature", "take(c: C, n: number): void"),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2554")[0].contains("take(new C(), n);"));
}

#[test]
fn one_excess_argument_that_is_a_new_or_a_tagged_template_is_the_outer_calls() {
    // The pin reports too many over the excess arguments: one `new` (or
    // tagged template) is that span, whose own count may equal the one
    // the message names.
    let source = "class C { constructor(a: number, b: number) {} }\nfunction f(a: number) {}\nf(1, new C(1, 2));\n";
    let helps = one(source, "TS2554");
    assert_eq!(helps, ["[signature] f(a: number): void"]);
    let source = "function tag(s: TemplateStringsArray, n: number) {}\nfunction f(a: number) {}\nf(1, tag`x${2}`);\n";
    let helps = one(source, "TS2554");
    assert_eq!(helps, ["[signature] f(a: number): void"]);
    // A count no overload takes, of a `new`: its own.
    let source = "declare class D { constructor(a: number); constructor(a: number, b: number, c: number); }\nnew D(1, 2);\n";
    let helps = one(source, "TS2575");
    assert_eq!(kinds(&helps), ["signature", "signature"], "{helps:?}");
    assert!(
        helps[0].starts_with("[signature] new D(a: number)"),
        "{helps:?}"
    );
}

#[test]
fn excess_arguments_show_the_signature_and_add_nothing() {
    let source = "function f(a: number) {}\nf(1, 2, 3);\n";
    let helps = one(source, "TS2554");
    assert_eq!(helps, ["[signature] f(a: number): void"]);
}

#[test]
fn an_argument_names_its_parameter_and_its_field_difference() {
    let source = "interface User { name: string; age: number }\nfunction save(user: User, force: boolean) {}\nsave({ name: \"a\", age: \"b\" }, true);\n";
    let diagnostic = diagnostic(source, "TS2322");
    // The pin elaborates into the property: an assignment's error at the
    // literal's property name, its value against the property's type.
    assert!(
        !diagnostic
            .help
            .iter()
            .any(|help| matches!(help.kind(), "signature" | "field_diff")),
        "{:?}",
        diagnostic.help
    );
    let source = "interface User { name: string; age: number }\nfunction save(force: boolean, user: User) {}\ndeclare const u: { name: string; age: string };\nsave(true, u);\n";
    let helps = one(source, "TS2345");
    assert_eq!(
        kinds(&helps),
        ["signature", "note", "field_diff"],
        "{helps:?}"
    );
    assert_eq!(
        helps[1],
        "[note] this argument is passed to parameter `user` of `save`"
    );
    assert_eq!(
        helps[2],
        "[field_diff] `age`: expected `number`, got `string`"
    );
    let diagnostic = self::diagnostic(source, "TS2345");
    assert!(
        diagnostic
            .related
            .iter()
            .any(|related| related.message == "the expected type `User` is declared here"),
        "{:?}",
        diagnostic.related
    );
}

#[test]
fn an_argument_past_the_parameters_is_passed_to_the_rest() {
    let source = "function log(first: string, ...items: number[]) {}\nlog(\"a\", 1, \"b\");\n";
    let helps = one(source, "TS2345");
    assert!(
        has(
            &helps,
            "note",
            "this argument is passed to the rest parameter `items` of `log`"
        ),
        "{helps:?}"
    );
    let source = "function one(first: string) {}\none(1);\n";
    assert!(has(
        &one(source, "TS2345"),
        "note",
        "parameter `first` of `one`"
    ));
}

#[test]
fn a_spread_of_no_tuple_shows_the_signature() {
    let source = "function f(a: number, b: number) {}\nconst xs = [1, 2];\nf(...xs);\n";
    let helps = one(source, "TS2556");
    assert_eq!(helps, ["[signature] f(a: number, b: number): void"]);
}

#[test]
fn no_matching_overload_shows_every_overload() {
    let source = "declare function pick(a: string): string;\ndeclare function pick(a: number): number;\npick(true);\n";
    let helps = one(source, "TS2769");
    assert_eq!(
        helps,
        [
            "[signature] pick(a: string): string",
            "[signature] pick(a: number): number"
        ]
    );
    // One overload of the count, its argument rejected: the pin's union
    // of the candidates is no declared signature, so every overload, and
    // no parameter named.
    let source = "declare function pick(a: string): string;\ndeclare function pick(a: number, b: number): number;\npick(true);\n";
    let helps = one(source, "TS2345");
    assert_eq!(
        helps,
        [
            "[signature] pick(a: string): string",
            "[signature] pick(a: number, b: number): number",
            "[rewrite] convert the value to a text: `String(true)`",
        ]
    );
    // A count no overload takes (TS2575).
    let source = "function pick(a: string): string;\nfunction pick(a: number, b: number, c: number): number;\nfunction pick(a: any, b?: any, c?: any): any { return a; }\npick(1, 2);\n";
    let helps = one(source, "TS2575");
    assert_eq!(kinds(&helps), ["signature", "signature"], "{helps:?}");
}

#[test]
fn overloads_past_eight_are_counted() {
    let overloads: String = (0..11)
        .map(|i| format!("declare function many(a: \"k{i}\"): {i};\n"))
        .collect();
    let source = format!("{overloads}many(\"z\");\n");
    let helps = one(&source, "TS2769");
    assert_eq!(helps.len(), 9, "{helps:?}");
    assert_eq!(helps[8], "[note] 3 more overloads are not shown");
    assert_eq!(kinds(&helps[..8]), ["signature"; 8]);
}

#[test]
fn a_generic_signature_is_shown_as_declared_not_as_inferred() {
    let source = "function pair<T>(a: T, b: T): [T, T] { return [a, b]; }\npair(1, \"x\");\n";
    let helps = one(source, "TS2345");
    assert!(
        has(&helps, "signature", "pair<T>(a: T, b: T): [T, T]"),
        "{helps:?}"
    );
    // A method of an instance keeps the instance's types.
    let source = "const xs: number[] = [];\nxs.push(\"a\");\n";
    let helps = one(source, "TS2345");
    assert!(
        has(&helps, "signature", "push(...items: number[]): number"),
        "{helps:?}"
    );
    assert!(
        has(&helps, "note", "the rest parameter `items` of `push`"),
        "{helps:?}"
    );
}

#[test]
fn a_documented_arrow_shows_its_statements_doc() {
    let source = "/** Adds one. */\nconst inc = (n: number) => n + 1;\ninc();\n";
    let helps = one(source, "TS2554");
    assert!(
        has(
            &helps,
            "signature",
            "/** Adds one. */\ninc(n: number): number"
        ),
        "{helps:?}"
    );
    // Two declarations in one statement: the doc is the statement's, not
    // the arrow's own.
    let source =
        "/** Both. */\nconst inc = (n: number) => n + 1, dec = (n: number) => n - 1;\ninc();\n";
    assert!(has(
        &one(source, "TS2554"),
        "signature",
        "inc(n: number): number"
    ));
    assert!(!has(&one(source, "TS2554"), "signature", "Both"));
}

#[test]
fn a_super_call_and_a_tagged_template_name_their_callee() {
    let source =
        "class A { constructor(a: number) {} }\nclass B extends A { constructor() { super(); } }\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "super"), "{helps:?}");
    assert!(rewritten(source, "TS2554")[0].contains("super(a);"));
    let source = "function tag(s: TemplateStringsArray, n: number) {}\ntag`a${\"x\"}`;\n";
    let helps = one(source, "TS2345");
    assert!(
        has(
            &helps,
            "signature",
            "tag(s: TemplateStringsArray, n: number): void"
        ),
        "{helps:?}"
    );
}

#[test]
fn a_callee_of_no_name_shows_the_bare_signature() {
    let source = "((a: number) => a)();\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "(a: number): number"), "{helps:?}");
    assert!(rewritten(source, "TS2554")[0].contains("((a: number) => a)(a);"));
}

#[test]
fn a_call_signature_of_the_runtime_has_no_name_to_find_a_doc_by() {
    // `Number(…)` and `RegExp(…)` are call signatures of the prelude's
    // constructor interfaces, which have no name: the signature without
    // a doc.
    let helps = one("const r = RegExp(1);\n", "TS2345");
    assert!(
        has(&helps, "signature", "RegExp(source: string | RegExp"),
        "{helps:?}"
    );
    assert!(!helps[0].contains("/**"), "{helps:?}");
    let helps = one("const r = new RegExp(1);\n", "TS2345");
    assert!(has(&helps, "signature", "new RegExp("), "{helps:?}");
}

#[test]
fn a_closure_argument_of_the_wrong_parameters_names_the_parameter() {
    let source = "function each(f: (x: number) => void) {}\neach((x: string) => {});\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `f` of `each`"), "{helps:?}");
    // A function is no field difference.
    assert!(!kinds(&helps).contains(&"field_diff"), "{helps:?}");
}

#[test]
fn a_tagged_template_gets_no_placeholder_and_its_template_is_its_first_argument() {
    // Too few: the template has no argument list to write into.
    let source = "function tag(s: TemplateStringsArray, a: number, b: number) {}\ntag`x${1}`;\n";
    let helps = one(source, "TS2554");
    assert_eq!(kinds(&helps), ["signature"], "{helps:?}");
    // A template of no substitution passed where the first parameter
    // takes no strings: the parameter of the strings.
    let source = "function tag(s: number) {}\ntag`x`;\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `s` of `tag`"), "{helps:?}");
    // The second substitution is the third argument.
    let source =
        "function tag(s: TemplateStringsArray, a: number, b: number) {}\ntag`x${1}y${\"z\"}`;\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `b` of `tag`"), "{helps:?}");
}

#[test]
fn callees_of_no_name_and_parameters_of_no_name() {
    // A `new` of a class expression: `new (…)`.
    let source = "new (class { constructor(a: number) {} })();\n";
    let helps = one(source, "TS2554");
    assert!(
        helps[0].starts_with("[signature] new (a: number)"),
        "{helps:?}"
    );
    // A callee read by a key that is no literal is named by nothing; a
    // parenthesized name is the name.
    let source = "declare const k: \"m\";\nconst o = { m(a: string) { return a; } };\no[k]();\n";
    let helps = one(source, "TS2554");
    assert!(helps[0].starts_with("[signature] (a: string)"), "{helps:?}");
    let source = "function f(a: number) {}\n(f)();\n";
    assert!(has(
        &one(source, "TS2554"),
        "signature",
        "f(a: number): void"
    ));
    // A binding pattern's parameter has no name to pass the argument to.
    let source = "function f({ a }: { a: number }) {}\nf(1);\n";
    let helps = one(source, "TS2345");
    assert!(!kinds(&helps).contains(&"note"), "{helps:?}");
}

// --- Assignments -------------------------------------------------------

#[test]
fn a_declarations_value_shows_the_field_difference_and_the_types_declaration() {
    let source = "interface Point { x: number; y: number }\nconst p: Point = { x: 1, y: \"2\" } as { x: number; y: string };\n";
    let diagnostic = diagnostic(source, "TS2322");
    let helps = shown(&diagnostic);
    assert_eq!(helps, ["[field_diff] `y`: expected `number`, got `string`"]);
    assert_eq!(diagnostic.related.len(), 1, "{:?}", diagnostic.related);
    let related = &diagnostic.related[0];
    assert_eq!(
        related.message,
        "the expected type `Point` is declared here"
    );
    let at = source.find("Point").unwrap();
    assert_eq!(
        (related.span.start as usize, related.span.end as usize),
        (at, at + 5)
    );
}

#[test]
fn a_missing_field_is_listed_with_its_type_and_lifted_declaration() {
    let source =
        "interface Point { x: number; y: number; label?: string }\nconst p: Point = { x: 1 };\n";
    let helps = one(source, "TS2741");
    assert_eq!(kinds(&helps), ["field_diff", "declaration"], "{helps:?}");
    assert_eq!(helps[0], "[field_diff] missing: `y: number`");
    assert!(helps[1].contains("interface Point"), "{helps:?}");
    let source = "interface P { a: number; b: string; c: boolean }\nconst p: P = {};\n";
    let helps = one(source, "TS2739");
    assert_eq!(
        helps[0],
        "[field_diff] missing: `a: number`, `b: string`, `c: boolean`"
    );
}

#[test]
fn a_fresh_literal_lists_its_extra_fields_unless_the_target_has_an_index_signature() {
    let source = "interface P { a: number }\nfunction f(): P { return { b: 1 }; }\n";
    // The pin reports the excess property (TS2353), not the return.
    assert!(codes(source).contains(&"TS2353".to_string()));
    let source =
        "interface P { a: number; b: number }\nconst q = { a: 1, c: 2 };\nconst p: P = q;\n";
    // A literal through a name is no longer fresh: no extra.
    let helps = one(source, "TS2741");
    assert_eq!(helps[0], "[field_diff] missing: `b: number`");
    // A fresh one lists them (an argument is checked fresh, its excess
    // is the missing field's report); an index signature takes any key.
    let source = "interface P { a: number; b: number }\nfunction f(p: P) {}\nf({ a: 1, c: 2 } as { a: number; c: number });\n";
    let helps = one(source, "TS2741");
    assert!(
        has(&helps, "field_diff", "missing: `b: number`"),
        "{helps:?}"
    );
    assert!(!has(&helps, "field_diff", "extra"), "{helps:?}");
    let source = "interface P { a: number; b: number }\nconst p: P = { a: 1, ...{ c: 2 } };\n";
    let helps = one(source, "TS2741");
    assert!(has(&helps, "field_diff", "extra: `c`"), "{helps:?}");
    let source = "interface P { a: number; b: number; [k: string]: number }\nconst p: P = { a: 1, ...{ c: 2 } };\n";
    let helps = one(source, "TS2741");
    assert!(!has(&helps, "field_diff", "extra"), "{helps:?}");
}

#[test]
fn a_return_is_checked_against_the_functions_return_type() {
    let source = "interface P { a: number; b: string }\ndeclare const v: { a: number; b: number };\nfunction f(): P {\n  return v;\n}\n";
    let diagnostic = diagnostic(source, "TS2322");
    assert_eq!(
        shown(&diagnostic),
        ["[field_diff] `b`: expected `string`, got `number`"]
    );
    assert!(!diagnostic.related.is_empty());
}

#[test]
fn a_parameter_default_and_an_assignment_are_checked_against_the_declared_type() {
    let source = "interface P { a: number; b: string }\ndeclare const v: { a: number };\nfunction f(p: P = v) {}\n";
    let helps = one(source, "TS2741");
    assert_eq!(helps[0], "[field_diff] missing: `b: string`");
    let source = "interface P { a: number; b: string }\ndeclare const v: { a: number; b: boolean };\nlet p: P = { a: 1, b: \"\" };\np = v;\n";
    assert_eq!(
        one(source, "TS2322"),
        ["[field_diff] `b`: expected `string`, got `boolean`"]
    );
    let source = "interface P { a: number; b: string }\ndeclare const v: { a: number; b: boolean };\nclass C { p: P = v; }\n";
    assert_eq!(
        one(source, "TS2322"),
        ["[field_diff] `b`: expected `string`, got `boolean`"]
    );
}

#[test]
fn a_union_value_merges_its_members_differences() {
    let source = "interface P { a: number; b: number }\ndeclare const v: { a: number } | { b: number; a: string };\nconst p: P = v;\n";
    let helps = one(source, "TS2322");
    assert!(
        has(&helps, "field_diff", "missing: `b: number`"),
        "{helps:?}"
    );
    assert!(
        has(&helps, "field_diff", "`a`: expected `number`, got `string`"),
        "{helps:?}"
    );
}

#[test]
fn a_nullable_target_is_diffed_without_its_null() {
    let source = "interface P { a: number; b: string }\ndeclare const v: { a: number };\nconst p: P | undefined = v;\n";
    assert!(has(
        &one(source, "TS2741"),
        "field_diff",
        "missing: `b: string`"
    ));
}

#[test]
fn no_field_difference_of_a_primitive_an_array_a_function_or_a_union_target() {
    for source in [
        "const n: number = \"x\";\n",
        "const xs: number[] = [\"a\"] as string[];\n",
        "const f: (a: number) => void = (a: string) => {};\n",
        "declare const v: { a: string };\nconst u: { a: number } | { b: number } = v;\n",
        "declare const v: { a: number } | number;\nconst p: { a: number; b: number } = v;\n",
    ] {
        for code in ["TS2322", "TS2741"] {
            for helps in hints(source, code) {
                assert!(
                    !kinds(&helps).contains(&"field_diff"),
                    "{source}: {helps:?}"
                );
            }
        }
    }
}

/// An array and an iterator are the prelude's `Iterable` with no `iterator`
/// member (row `named-iterator-protocol`): none is missing where their elements
/// are of another type. Another object's is.
#[test]
fn no_iterator_is_missing_of_an_array_or_an_iterator_at_an_iterable() {
    for value in ["[\"a\"].values()", "[1].map((x) => \"\" + x)"] {
        let source = format!("export const xs: Iterable<number> = {value};\n");
        let helps = one(&source, "TS2322");
        assert!(!has(&helps, "field_diff", "missing"), "{helps:?}");
    }
    let helps = one(
        "const own = { length: 1 };\nexport const xs: Iterable<number> = own;\n",
        "TS2741",
    );
    assert!(has(&helps, "field_diff", "missing: `iterator"), "{helps:?}");
}

#[test]
fn a_spread_that_may_leave_a_field_out_says_to_give_it_after() {
    let source =
        "interface P { a: number }\ndeclare const o: { a?: number };\nconst p: P = { ...o };\n";
    let helps = one(source, "TS2322");
    assert!(
        has(
            &helps,
            "field_diff",
            "`a`: expected `number`, got `number | undefined`"
        ),
        "{helps:?}"
    );
    assert!(
        has(
            &helps,
            "note",
            "a spread may leave `a` out: give `a` a value after the spread (`{ ...value, a: … }`)"
        ),
        "{helps:?}"
    );
    // A spread of a union that may lack it.
    let source = "interface P { a: number }\ndeclare const o: { a: number } | { b: number };\nconst p: P = { ...o };\n";
    let helps = one(source, "TS2322");
    assert!(
        has(&helps, "field_diff", "missing: `a: number`"),
        "{helps:?}"
    );
    assert!(
        has(&helps, "note", "a spread may leave `a` out"),
        "{helps:?}"
    );
    // No spread, no note; a field optional in a value of no spread
    // neither.
    let source = "interface P { a: number }\nconst p: P = {};\n";
    assert!(!kinds(&one(source, "TS2741")).contains(&"note"));
    let source = "interface P { a: number }\ndeclare const o: { a?: number };\nconst p: P = o;\n";
    assert!(!kinds(&one(source, "TS2322")).contains(&"note"));
}

#[test]
fn an_excess_field_gets_its_near_miss_a_rename_a_removal_and_the_fields() {
    let source = "interface Opts { width: number; height?: number; draw(): void }\nconst o: Opts = { width: 1, heigth: 2, draw() {} };\n";
    let helps = one(source, "TS2561");
    assert_eq!(
        kinds(&helps),
        ["did_you_mean", "rewrite", "rewrite", "candidates"],
        "{helps:?}"
    );
    assert_eq!(helps[0], "[did_you_mean] did you mean `height`?");
    assert!(has(&helps, "candidates", "draw()"), "{helps:?}");
    let applied = applied(source, "TS2561");
    assert!(
        applied[0].0.contains("{ width: 1, height: 2, draw() {} }"),
        "{applied:?}"
    );
    assert_eq!(applied[0].1, "rename `heigth`");
    assert!(
        applied[1].0.contains("{ width: 1, draw() {} }"),
        "{applied:?}"
    );
    assert_eq!(applied[1].1, "remove `heigth`");
}

#[test]
fn an_excess_field_of_no_near_miss_is_removed_with_its_comma() {
    let base = "interface P { a: number; b?: number }\n";
    for (literal, removed) in [
        ("{ zzzz: 1, a: 1 }", "{ a: 1 }"),
        ("{ a: 1, zzzz: 1, b: 2 }", "{ a: 1, b: 2 }"),
        ("{ a: 1, zzzz: 1 }", "{ a: 1 }"),
        ("{ a: 1, zzzz: 1, }", "{ a: 1, }"),
    ] {
        let source = format!("{base}const p: P = {literal};\n");
        let helps = one(&source, "TS2353");
        assert!(!kinds(&helps).contains(&"did_you_mean"), "{helps:?}");
        let programs = rewritten(&source, "TS2353");
        assert_eq!(programs.len(), 1, "{programs:?}");
        assert!(
            programs[0].contains(&format!("= {removed};")),
            "{literal}: {programs:?}"
        );
        assert!(codes(&programs[0]).is_empty(), "{}", programs[0]);
    }
    // The only one.
    let source = "const p: { a?: number } = { zzzz: 1 };\n";
    assert!(rewritten(source, "TS2353")[0].contains("= {  };"));
}

#[test]
fn an_excess_field_of_a_union_target_lists_the_named_members_fields() {
    let source = "type AB = { a: number } | { b: string };\nconst v: AB = { a: 1, c: 2 };\n";
    let helps = one(source, "TS2353");
    assert!(has(&helps, "candidates", "a"), "{helps:?}");
    // A quoted key is renamed to a quoted name where it must be.
    let source = "interface P { \"my-key\": number }\nconst p: P = { \"my-kee\": 1 };\n";
    let helps = one(source, "TS2353");
    assert!(has(&helps, "did_you_mean", "\"my-key\""), "{helps:?}");
    assert!(
        has(&helps, "rewrite", "rename `\"my-kee\"`: `\"my-key\"`"),
        "{helps:?}"
    );
    // The excess field is the diagnostic's: the difference lists what
    // else differs.
    assert!(
        has(&helps, "field_diff", "missing: `\"my-key\": number`"),
        "{helps:?}"
    );
    assert!(!has(&helps, "field_diff", "extra"), "{helps:?}");
    let source = "interface P { a: number }\nconst p: P = { a: 1, zzzz: 1, yyyy: 2 };\n";
    let helps = one(source, "TS2353");
    assert!(has(&helps, "field_diff", "extra: `yyyy`"), "{helps:?}");
    assert!(!has(&helps, "field_diff", "`zzzz`"), "{helps:?}");
}

#[test]
fn an_excess_field_of_a_nested_literal_is_against_its_property() {
    let source =
        "interface O { inner: { alpha: number } }\nconst o: O = { inner: { alpah: 1 } };\n";
    let helps = one(source, "TS2561");
    assert_eq!(helps[0], "[did_you_mean] did you mean `alpha`?");
    let programs = rewritten(source, "TS2561");
    assert!(
        programs[0].contains("{ inner: { alpha: 1 } }"),
        "{programs:?}"
    );
}

#[test]
fn a_type_declared_in_the_runtime_is_not_a_related_location() {
    let source = "declare const v: { size: string };\nconst m: Map<string, number> = v;\n";
    for diagnostic in structured(source) {
        assert!(diagnostic.related.is_empty(), "{:?}", diagnostic.related);
    }
}

#[test]
fn a_property_the_pin_elaborates_into_is_diffed_against_its_type() {
    // The pin reports the literal's property `inner` (at its name): its
    // value against the property's type.
    let source = "interface O { inner: { a: number; b: string } }\ndeclare const v: { a: number };\nconst o: O = { inner: v };\n";
    let helps = one(source, "TS2741");
    assert_eq!(helps[0], "[field_diff] missing: `b: string`");
}

#[test]
fn a_union_values_members_are_merged_once_and_bounded() {
    // Both members lack `b` and differ in `a`: each once.
    let source = "interface P { a: number; b: number }\ndeclare const v: { a: string } | { a: string; c: 1 };\nconst p: P = v;\n";
    let helps = one(source, "TS2322");
    assert_eq!(
        helps[0],
        "[field_diff] missing: `b: number`\n`a`: expected `number`, got `string`"
    );
    // A union of more than 32 members is not diffed.
    let members: Vec<String> = (0..40)
        .map(|i| format!("{{ k: {i}; a: string }}"))
        .collect();
    let source = format!(
        "interface P {{ a: number }}\ndeclare const v: {};\nconst p: P = v;\n",
        members.join(" | ")
    );
    let helps = one(&source, "TS2322");
    assert!(!kinds(&helps).contains(&"field_diff"), "{helps:?}");
}

#[test]
fn each_list_of_the_difference_is_capped() {
    let fields: String = (0..30).map(|i| format!("f{i}: number; ")).collect();
    let source = format!("interface P {{ {fields} }}\nconst p: P = {{}};\n");
    let diagnostic = diagnostic(&source, "TS2740");
    let Some(Help::FieldDiff { missing, .. }) = diagnostic.help.first() else {
        panic!("{:?}", diagnostic.help);
    };
    assert_eq!(missing.len(), super::CANDIDATES);
}

#[test]
fn the_expected_type_is_an_alias_or_a_class_of_the_callers_but_no_nameless_class() {
    let related = |source: &str, code: &str| -> Vec<String> {
        diagnostic(source, code)
            .related
            .iter()
            .map(|related| related.message.clone())
            .filter(|message| message.starts_with("the expected type"))
            .collect()
    };
    let source = "type P = { a: number; b: number };\nconst p: P = { a: 1 };\n";
    assert_eq!(
        related(source, "TS2741"),
        ["the expected type `P` is declared here"]
    );
    let source = "class P { a = 1; b = 2; }\nconst p: P = { a: 1 };\n";
    assert_eq!(
        related(source, "TS2741"),
        ["the expected type `P` is declared here"]
    );
    // A type literal has no declaration to name.
    let source = "const p: { a: number; b: number } = { a: 1 };\n";
    assert!(related(source, "TS2741").is_empty());
    let source = "const C = class { a = 1; b = 2; };\nlet p = new C();\np = { a: 1 };\n";
    assert!(related(source, "TS2741").is_empty());
}

#[test]
fn an_excess_computed_key_and_a_union_member_the_message_names() {
    let source = "interface P { alpha: number }\nconst p: P = { alpha: 1, [\"alpah\"]: 2 };\n";
    let all = structured(source);
    let excess: Vec<&Diagnostic> = all
        .iter()
        .filter(|d| matches!(d.code.to_string().as_str(), "TS2353" | "TS2561"))
        .collect();
    assert_eq!(excess.len(), 1, "{all:?}");
    let helps = shown(excess[0]);
    assert!(has(&helps, "rewrite", "remove `alpah`"), "{helps:?}");
    // The message names the union's member the literal was checked
    // against: its fields only.
    let source = "type U = { kind: \"a\"; x: number } | { kind: \"b\"; y: number };\nconst u: U = { kind: \"a\", x: 1, zz: 2 };\n";
    let diagnostic = diagnostic(source, "TS2353");
    assert!(
        diagnostic.message.contains("'{ kind: \"a\"; x: number; }'"),
        "{}",
        diagnostic.message
    );
    let helps = shown(&diagnostic);
    assert!(has(&helps, "candidates", "members: x, kind"), "{helps:?}");
    assert!(!has(&helps, "candidates", "y"), "{helps:?}");
}

// --- Possibly null or undefined ---------------------------------------

#[test]
fn a_possibly_undefined_name_gets_the_three_repairs() {
    let source = "declare const n: number | undefined;\nconst m = n + 1;\n";
    let helps = one(source, "TS18048");
    assert_eq!(kinds(&helps), ["rewrite", "rewrite", "note"], "{helps:?}");
    let applied = applied(source, "TS18048");
    assert!(applied[0].0.contains("const m = n! + 1;"));
    assert_eq!(
        applied[0].1,
        "assert it is not `undefined` (checked: a `TypeError` at run time where it is)"
    );
    assert!(applied[1].0.contains("const m = (n ?? 0) + 1;"));
    assert_eq!(applied[1].1, "use `0` where it is `undefined`");
    assert_eq!(
        helps[2],
        "[note] or check it first: inside `if (n !== undefined) { … }` the check narrows `n`"
    );
}

#[test]
fn a_property_read_through_a_nullable_receiver_may_be_optional() {
    let source = "interface U { name: string }\ndeclare const u: U | null;\nconst s = u.name;\n";
    let helps = one(source, "TS18047");
    assert_eq!(
        kinds(&helps),
        ["rewrite", "rewrite", "rewrite", "note"],
        "{helps:?}"
    );
    let programs = rewritten(source, "TS18047");
    assert!(programs[0].contains("const s = u?.name;"), "{programs:?}");
    assert!(programs[1].contains("const s = u!.name;"), "{programs:?}");
    assert!(
        programs[2].contains("const s = (u ?? fallback).name;"),
        "{programs:?}"
    );
    assert!(has(&helps, "note", "if (u !== null)"), "{helps:?}");
    let source = "declare const xs: number[] | undefined;\nconst x = xs[0];\n";
    let programs = rewritten(source, "TS18048");
    assert!(programs[0].contains("const x = xs?.[0];"), "{programs:?}");
}

#[test]
fn a_write_and_a_delete_through_a_nullable_receiver_are_not_made_optional() {
    for source in [
        "declare const u: { name: string } | undefined;\nu.name = \"a\";\n",
        "declare const u: { name?: string } | undefined;\ndelete u.name;\n",
        "declare const u: { n: number } | undefined;\nu.n++;\n",
        "declare const u: { n: number } | undefined;\nu[\"n\"] += 1;\n",
        "declare const u: { n: number } | undefined;\n[u.n] = [1];\n",
    ] {
        let helps = one(source, "TS18048");
        // Only `!` and the guard: a `?.` is no target, a `??` fallback
        // would take the write.
        assert_eq!(kinds(&helps), ["rewrite", "note"], "{source}: {helps:?}");
        assert!(has(&helps, "rewrite", "assert it is not"), "{helps:?}");
    }
    // A write further along the chain is a write through it too.
    for source in [
        "declare const u: { n: { m: number } } | undefined;\nu.n.m = 1;\n",
        "declare const u: { n: { m: number } } | undefined;\nu.n.m++;\n",
        "declare const u: { n: { m: number[] } } | undefined;\nu.n.m[0] = 1;\n",
        "declare const u: { n: { m: number } } | undefined;\n({ v: u.n.m } = { v: 1 });\n",
        "declare const u: { n: { m?: number } } | undefined;\ndelete u.n.m;\n",
        "declare const u: { g(): { h: number } } | undefined;\nu.g().h = 2;\n",
    ] {
        let helps = one(source, "TS18048");
        assert_eq!(kinds(&helps), ["rewrite", "note"], "{source}: {helps:?}");
    }
}

#[test]
fn each_nullish_kind_names_what_the_value_may_be() {
    let source = "declare const v: { a: number } | null | undefined;\nv.a;\n";
    let helps = one(source, "TS18049");
    assert!(
        has(&helps, "note", "if (v !== null && v !== undefined)"),
        "{helps:?}"
    );
    assert!(has(&helps, "rewrite", "`null` or `undefined`"), "{helps:?}");
    // An expression of no name: TS2531..TS2533, stored in a `const` first.
    let source = "declare function f(): { a: number } | undefined;\nf().a;\n";
    let helps = one(source, "TS2532");
    assert!(
        has(
            &helps,
            "note",
            "or store it in a `const` and check that first: `const value = f(); if (value !== undefined) { … }`"
        ),
        "{helps:?}"
    );
    let programs = rewritten(source, "TS2532");
    assert!(programs[0].contains("f()?.a;"), "{programs:?}");
    let source = "declare function f(): { a: number } | null;\nf().a;\n";
    assert!(has(&one(source, "TS2531"), "note", "value !== null"));
}

#[test]
fn a_possibly_undefined_callee_is_called_optionally() {
    let source = "declare const cb: (() => void) | undefined;\ncb();\n";
    let helps = one(source, "TS2722");
    assert!(!helps.iter().any(|help| help.contains("??")), "{helps:?}");
    let applied = applied(source, "TS2722");
    assert!(applied.iter().any(|(text, label)| text.contains("cb?.();")
        && label == "call it only where it is not `undefined` (the call gives `undefined` where it is)"),
        "{applied:?}");
    assert!(
        applied.iter().any(|(text, _)| text.contains("cb!();")),
        "{applied:?}"
    );
    let source = "interface O { m?(): void }\ndeclare const o: O;\no.m();\n";
    assert!(
        rewritten(source, "TS2722")
            .iter()
            .any(|text| text.contains("o.m?.();"))
    );
}

#[test]
fn the_fallback_is_the_types_own_where_it_has_one() {
    for (declared, fallback) in [
        ("number", "0"),
        ("string", "\"\""),
        ("boolean", "false"),
        ("1 | 2", "fallback"),
        ("\"a\" | \"b\"", "fallback"),
        ("bigint", "fallback"),
    ] {
        let source = format!("declare const v: {declared} | undefined;\nconst w = [v + v];\n");
        let all = hints(&source, "TS18048");
        assert!(!all.is_empty(), "{declared}");
        assert!(
            all[0]
                .iter()
                .any(|help| help.contains(&format!("(v ?? {fallback})"))),
            "{declared}: {:?}",
            all[0]
        );
    }
}

#[test]
fn a_long_expression_gets_the_repairs_in_words() {
    let long = "a".repeat(80);
    let source = format!("declare const {long}: {{ b: number }} | undefined;\n{long}.b;\n");
    let helps = one(&source, "TS18048");
    assert_eq!(kinds(&helps), ["note"], "{helps:?}");
    assert!(helps[0].contains("with a `!` after it"), "{helps:?}");
}

#[test]
fn a_map_get_says_a_missing_key_gives_undefined() {
    let source = "const m = new Map<string, { n: number }>();\nm.get(\"k\").n;\n";
    let helps = one(source, "TS2532");
    assert_eq!(
        helps[0],
        "[note] `Map.get` gives `undefined` for a key the map has not: check `has(key)` first, or handle the `undefined`"
    );
    // The caller's own `Map` is not the runtime's.
    let source = "class Map { get(k: string): { n: number } | undefined { return undefined; } }\nnew Map().get(\"k\").n;\n";
    assert!(!has(&one(source, "TS2532"), "note", "Map.get"));
}

// --- The budget --------------------------------------------------------

// --- Round 1: the guards' other sides --------------------------------

#[test]
fn an_argument_reported_over_a_span_of_no_node_is_held_by_its_call() {
    // A block arrow over lines is reported to its `=>`: the arrow holds
    // the span, and its call is found above it.
    let source = "function f(cb: (a: string) => void) {}\nf((a: number) => {\n  a;\n});\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `cb` of `f`"), "{helps:?}");
    // An assignment's span of no node other than a `return`'s keyword
    // gets no hint of its own.
    let source = "const fs: Array<(a: number) => void> = [(a: string) => {\n}];\n";
    assert!(is_advice(&one(source, "TS2322"), 2322));
}

#[test]
fn a_tagged_templates_strings_are_its_first_argument_with_or_without_substitutions() {
    let source = "function tag(s: number, ...v: number[]) {}\ntag`a${1}`;\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `s` of `tag`"), "{helps:?}");
    let source = "function tag(s: number) {}\ntag`a`;\n";
    let helps = one(source, "TS2345");
    assert!(has(&helps, "note", "parameter `s` of `tag`"), "{helps:?}");
}

#[test]
fn a_new_that_is_a_callee_belongs_to_the_call_whose_arity_fails() {
    let declare = "declare const K: new (a: number) => (b: number) => void;\n";
    // The outer call's.
    let helps = one(&format!("{declare}new K(1)();\n"), "TS2554");
    assert!(has(&helps, "signature", "(b: number): void"), "{helps:?}");
    assert!(rewritten(&format!("{declare}new K(1)();\n"), "TS2554")[0].contains("new K(1)(b);"));
    // The `new`'s own.
    let helps = one(&format!("{declare}new K()(1);\n"), "TS2554");
    assert!(has(&helps, "signature", "new K(a: number)"), "{helps:?}");
    // Both (the pin reports them once, at the `new`): neither is told
    // apart, and it gets no signature.
    let helps = one(&format!("{declare}new K()();\n"), "TS2554");
    assert!(is_advice(&helps, 2554), "{helps:?}");
}

#[test]
fn a_tagged_template_passed_as_an_excess_argument_is_counted_as_the_check_counts_it() {
    // `t1`'s three arguments (the strings, two substitutions) fit, so the
    // excess argument is `one`'s.
    let source = "function one(a: number) {}\nfunction t1(s: readonly string[], a: number, b: number) {}\none(1, t1`x${1}${2}`);\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "one(a: number)"), "{helps:?}");
    // One argument, the strings, fits a template of no substitution.
    let source =
        "function one(a: number) {}\nfunction t2(s: readonly string[]) {}\none(1, t2`x`);\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "one(a: number)"), "{helps:?}");
    // Too few for the template's own call: its own.
    let source = "function t1(s: readonly string[], a: number, b: number) {}\nt1`x${1}`;\n";
    let helps = one(source, "TS2554");
    assert!(
        has(&helps, "signature", "t1(s: readonly string[]"),
        "{helps:?}"
    );
}

#[test]
fn a_spread_tuple_counts_its_elements_and_ends_the_parameter_note() {
    let source = "function f3(a: number, b: number, c: number) {}\nf3(...[1] as const);\n";
    assert!(rewritten(source, "TS2554")[0].contains("f3(...[1] as const, b, c);"));
    // Past a spread, an argument's position is not its parameter's.
    let source = "function h(a: number, b: number, c: string) {}\nh(...[1, 2] as const, 3);\n";
    let helps = one(source, "TS2345");
    assert_eq!(kinds(&helps), ["signature", "rewrite"], "{helps:?}");
}

#[test]
fn a_super_call_shows_the_base_constructors_overloads() {
    let base = "class B { constructor(a: number); constructor(a: string, b: string); constructor(a: any, b?: any) {} }\n";
    let source = format!("{base}class F extends B {{ constructor() {{ super(1, 2, 3); }} }}\n");
    let helps = one(&source, "TS2554");
    assert_eq!(
        helps,
        [
            "[signature] super(a: number): B",
            "[signature] super(a: string, b: string): B"
        ]
    );
    // A generic base: instantiated by the `extends` clause, which no
    // inference chose.
    let source = "class G<T> { constructor(a: T) {} }\nclass H extends G<number> { constructor() { super(); } }\n";
    let helps = one(source, "TS2554");
    assert_eq!(helps[0], "[signature] super(a: number): G<number>");
}

#[test]
fn a_union_callee_shows_each_members_signature_and_no_parameter() {
    let source = "declare const u: ((a: string) => void) | ((b: string) => number);\nu(1);\n";
    let helps = one(source, "TS2345");
    assert_eq!(
        helps,
        [
            "[signature] u(a: string): void",
            "[signature] u(b: string): number",
            "[rewrite] write the value as the type expected: `\"1\"`",
        ]
    );
}

#[test]
fn an_optional_call_shows_the_declared_return() {
    let source = "declare const o: { f?: (a: number) => string };\no.f?.(\"s\");\n";
    let helps = one(source, "TS2345");
    assert_eq!(helps[0], "[signature] f(a: number): string");
    assert!(has(&helps, "note", "parameter `a` of `f`"), "{helps:?}");
}

#[test]
fn a_rest_tuples_elements_get_no_placeholder() {
    let source = "declare function rest(...a: [x: number, y: string]): void;\nrest();\n";
    let helps = one(source, "TS2554");
    assert_eq!(kinds(&helps), ["signature"], "{helps:?}");
}

#[test]
fn a_near_miss_the_literal_writes_is_no_rename() {
    // The runtime's near miss is none of the literal's keys.
    let source = "type A = { a: number };\nconst e: A = { a: 1, z: 2 };\n";
    let helps = one(source, "TS2353");
    assert!(!kinds(&helps).contains(&"did_you_mean"), "{helps:?}");
    assert!(has(&helps, "rewrite", "remove `z`"), "{helps:?}");
    // The pin's suggestion stays, but renaming to a key written already
    // would write it twice.
    let source = "const x: { name: string } = { name: \"\", nam: \"\" };\n";
    let helps = one(source, "TS2561");
    assert!(has(&helps, "did_you_mean", "`name`"), "{helps:?}");
    assert!(!has(&helps, "rewrite", "rename"), "{helps:?}");
}

#[test]
fn a_shorthand_property_is_renamed_with_its_value() {
    let source = "const nam = \"\";\nconst z: { name: string } = { nam };\n";
    let applied = applied(source, "TS2561");
    assert!(
        applied
            .iter()
            .any(|(text, label)| text.contains("{ name: nam }") && label == "rename `nam`"),
        "{applied:?}"
    );
}

#[test]
fn the_spread_note_needs_a_spread_that_names_the_field() {
    let source = "declare const p: { a?: string };\nconst t: { a: string; b: string } = { ...p, b: \"\" };\n";
    assert!(has(
        &one(source, "TS2322"),
        "note",
        "a spread may leave `a` out"
    ));
    // A union spread's member names it.
    let source = "declare const p: { a: string } | { b: string };\nconst t: { a: string; b: string } = { ...p };\n";
    let helps = hints(source, "TS2322").concat();
    let helps = if helps.is_empty() {
        one(source, "TS2739")
    } else {
        helps
    };
    assert!(has(&helps, "note", "a spread may leave"), "{helps:?}");
    // No spread names `a`.
    let source = "declare const q: { c: string };\nconst t: { a: string; c: string } = { ...q };\n";
    let helps = one(source, "TS2741");
    assert!(
        has(&helps, "field_diff", "missing: `a: string`"),
        "{helps:?}"
    );
    assert!(!kinds(&helps).contains(&"note"), "{helps:?}");
}

#[test]
fn a_logical_assignment_is_checked_against_its_targets_type() {
    for operator in ["??=", "||=", "&&="] {
        let source = format!(
            "declare let w: {{ a: string; b: string }} | null | undefined;\ndeclare const v: {{ a: string }};\nw {operator} v;\n"
        );
        let helps = one(&source, "TS2741");
        assert!(
            has(&helps, "field_diff", "missing: `b: string`"),
            "{operator}: {helps:?}"
        );
    }
    // `+=` is no assignment of the value.
    let source = "declare let s: { a: string };\ns += 1;\n";
    assert!(
        structured(source)
            .iter()
            .all(|d| d.help.iter().all(|h| h.kind() != "field_diff"))
    );
}

#[test]
fn a_binding_patterns_declaration_has_no_symbol_to_diff_against() {
    let source = "declare const v: { b: number };\nconst { a }: { a: string } = v;\n";
    let helps = one(source, "TS2741");
    assert!(!kinds(&helps).contains(&"field_diff"), "{helps:?}");
}

#[test]
fn a_symbol_key_is_written_as_the_pin_names_it() {
    let source = "declare const k: unique symbol;\ninterface I { [k]: number; a: string }\nconst x: I = { a: \"s\" };\n";
    let helps = one(source, "TS2741");
    assert!(
        has(&helps, "field_diff", "missing: `[k]: number`"),
        "{helps:?}"
    );
    // An excess symbol key has no name a near miss or a removal names.
    let source = "declare const k: unique symbol;\nconst y: { a: string } = { a: \"\", [k]: 2 };\n";
    assert!(is_advice(&one(source, "TS2353"), 2353));
}

#[test]
fn the_mismatched_and_extra_lists_are_capped() {
    let fields: String = (0..30).map(|i| format!("f{i}: number; ")).collect();
    let wrong: String = (0..30).map(|i| format!("f{i}?: number; ")).collect();
    let source =
        format!("interface P {{ {fields} }}\ndeclare const v: {{ {wrong} }};\nconst p: P = v;\n");
    let reported = diagnostic(&source, "TS2322");
    let Some(Help::FieldDiff { mismatched, .. }) = reported.help.first() else {
        panic!("{:?}", reported.help);
    };
    assert_eq!(mismatched.len(), super::CANDIDATES);
    let extra: String = (0..30).map(|i| format!("x{i}: 1, ")).collect();
    let source = format!("const p: {{ a: number }} = {{ a: 1, {extra} }};\n");
    let diagnostic = diagnostic(&source, "TS2353");
    let Some(Help::FieldDiff { extra, .. }) = diagnostic
        .help
        .iter()
        .find(|help| matches!(help, Help::FieldDiff { .. }))
    else {
        panic!("{:?}", diagnostic.help);
    };
    // The reported one is the diagnostic's own.
    assert_eq!(extra.len(), super::CANDIDATES - 1, "{extra:?}");
    assert!(!extra.contains(&"x0".to_string()));
}

#[test]
fn an_excess_field_of_a_union_of_more_than_32_members_lists_no_fields() {
    let members: Vec<String> = (0..40).map(|i| format!("{{ k{i}: number }}")).collect();
    let source = format!(
        "type U = {};\nconst u: U = {{ k0: 1, zz: 2 }};\n",
        members.join(" | ")
    );
    let helps = one(&source, "TS2353");
    assert!(has(&helps, "rewrite", "remove `zz`"), "{helps:?}");
    assert!(!kinds(&helps).contains(&"candidates"), "{helps:?}");
}

#[test]
fn a_target_written_itself_gets_no_fallback() {
    for update in ["x++;", "x += 1;"] {
        let source = format!("declare let x: number | undefined;\n{update}\n");
        let rewrites = rewritten(&source, "TS18048");
        assert_eq!(rewrites.len(), 1, "{update}: {rewrites:?}");
        assert!(rewrites[0].contains("x!"), "{rewrites:?}");
    }
}

#[test]
fn no_optional_chain_starts_a_news_callee_or_a_tags_chain() {
    let source = "declare const a: { b: { C: new () => {} } } | undefined;\nnew a.b.C();\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    assert!(
        rewrites
            .iter()
            .any(|text| text.contains("new (a ?? fallback).b.C()"))
    );
    let source = "declare const t: { f: (s: readonly string[]) => void } | undefined;\nt.f`x`;\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    // A callee whose call is a tag: no optional call.
    let source = "declare const o: { f?: () => (s: readonly string[]) => void };\no.f()`x`;\n";
    let rewrites = rewritten(source, "TS2722");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    assert!(
        rewrites.iter().any(|text| text.contains("o.f!()`x`")),
        "{rewrites:?}"
    );
    // Parentheses end the chain, and the `new` still takes its value.
    let source = "declare const a: { b: { C: new () => {} } } | undefined;\nnew (a.b.C)();\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    // `!` continues the chain to the `new`.
    let source =
        "declare const a: { b: { C: new () => {} } | undefined } | undefined;\nnew a.b!.C();\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    // An element access continues it too.
    let source = "declare const e: { b: { C: new () => {} } } | undefined;\nnew e[\"b\"].C();\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("?.")),
        "{rewrites:?}"
    );
    // A `new`'s argument is no callee: its use decides.
    let source = "declare const d: { b: number } | undefined;\ndeclare const K: new (n: number | undefined) => {};\nnew K(d.b);\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().any(|text| text.contains("new K(d?.b)")),
        "{rewrites:?}"
    );
}

#[test]
fn an_operand_other_than_a_left_hand_side_is_parenthesized() {
    let source = "declare const n: number | undefined;\nconst r = <number | undefined>n * 2;\n";
    let rewrites = rewritten(source, "TS2532");
    assert!(
        rewrites
            .iter()
            .any(|text| text.contains("(<number | undefined>n)! * 2")),
        "{rewrites:?}"
    );
    assert!(
        rewrites
            .iter()
            .any(|text| text.contains("((<number | undefined>n) ?? 0) * 2")),
        "{rewrites:?}"
    );
}

#[test]
fn a_type_query_gets_no_repair() {
    let source = "declare const a: { b?: { c: number } };\nlet t: typeof a.b.c;\n";
    let mut helps = hints(source, "TS2532").concat();
    helps.extend(hints(source, "TS18048").concat());
    // (What a type writes for it.)
    assert_eq!(kinds(&helps), ["note"], "{helps:?}");
    assert!(helps[0].contains("NonNullable<"), "{helps:?}");
}

// --- Round 2 -----------------------------------------------------------

#[test]
fn written_type_arguments_choose_the_signatures_an_arity_is_measured_against() {
    // The overload of one type parameter is the one counted.
    let source = "declare const D: { new (a: number): object; new <T>(a: T, b: T): object };\nnew D<number>(1);\n";
    let helps = one(source, "TS2554");
    assert!(
        has(&helps, "signature", "new D<T>(a: T, b: T): object"),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2554")[0].contains("new D<number>(1, b);"));
    let source = "declare function f(a: number): void;\ndeclare function f<T>(a: T, b: T): void;\nf<number>(1);\n";
    let helps = one(source, "TS2554");
    assert_eq!(helps[0], "[signature] f<T>(a: T, b: T): void");
    assert!(rewritten(source, "TS2554")[0].contains("f<number>(1, b);"));
    // A generic rest takes its tuple's count.
    let source =
        "declare const N: new <T extends any[]>(...a: T) => object;\nnew N<[number, number]>(1);\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "new N"), "{helps:?}");
    // A tagged template's type arguments.
    let source = "declare function tg2(s: readonly string[]): void;\ndeclare function tg2<T>(s: readonly string[], a: T): void;\ntg2<number>`x`;\n";
    let helps = one(source, "TS2554");
    assert!(
        has(
            &helps,
            "signature",
            "tg2<T>(s: readonly string[], a: T): void"
        ),
        "{helps:?}"
    );
}

#[test]
fn a_new_that_is_a_plain_argument_keeps_its_own_arity() {
    let class = "class C { constructor(a: number) {} }\n";
    // The outer call's error is at its callee, the `new`'s at itself.
    let source = format!("{class}function take2(c: C, n: number) {{}}\ntake2(new C());\n");
    let all = hints(&source, "TS2554");
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "new C(a: number): C")),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "take2(c: C, n: number)")),
        "{all:?}"
    );
    // Not the last argument: the outer call's excess is elsewhere.
    let source = format!("{class}function take1(c: C) {{}}\ntake1(new C(), 1, 2);\n");
    let all = hints(&source, "TS2554");
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "new C(a: number): C")),
        "{all:?}"
    );
}

#[test]
fn a_rest_parameter_gets_no_placeholder_and_a_tuple_rest_no_parameter_note() {
    let source = "declare function h(...args: [number, ...string[], boolean]): void;\nh();\n";
    let all = structured(source);
    // (`declare` has its own repair, DIA-004.)
    let helps: Vec<String> = all
        .iter()
        .filter(|d| matches!(d.code, crate::diagnostic::Code::Ts(_)))
        .flat_map(shown)
        .collect();
    assert!(has(&helps, "signature", "h("), "{all:#?}");
    assert!(!kinds(&helps).contains(&"rewrite"), "{helps:?}");
    let source = "declare function g(...a: [number, number]): void;\ng(\"x\", \"y\");\n";
    let all = hints(source, "TS2345").concat();
    assert!(
        !all.iter().any(|help| help.contains("parameter `a`")),
        "{all:?}"
    );
    // A rest of an array type is named.
    let source = "declare function r(...a: number[]): void;\nr(\"x\");\n";
    assert!(has(
        &one(source, "TS2345"),
        "note",
        "the rest parameter `a` of `r`"
    ));
}

#[test]
fn no_overload_of_a_union_callee_shows_its_members_signatures() {
    let source = "interface Ov { (a: string): string; (a: number): number }\ndeclare const un: Ov | ((a: boolean) => void);\nun(1);\n";
    let all = structured(source);
    let helps: Vec<String> = all.iter().flat_map(shown).collect();
    assert!(
        has(&helps, "signature", "un(a: string): string"),
        "{all:#?}"
    );
    assert!(
        has(&helps, "signature", "un(a: boolean): void"),
        "{helps:?}"
    );
    assert!(
        !helps.iter().any(|help| help.contains("never")),
        "{helps:?}"
    );
}

#[test]
fn a_branded_primitive_gets_no_field_difference() {
    let source = "type Id = string & { __brand: \"id\" };\nconst i: Id = { __brand: \"id\" };\n";
    let all = structured(source);
    assert!(
        all.iter()
            .all(|d| d.help.iter().all(|h| h.kind() != "field_diff")),
        "{all:#?}"
    );
    // An intersection of objects is diffed.
    let source = "type AB = { a: number } & { b: number };\ndeclare const v: { a: number };\nconst ab: AB = v;\n";
    let helps: Vec<String> = structured(source).iter().flat_map(shown).collect();
    assert!(
        has(&helps, "field_diff", "missing: `b: number`"),
        "{helps:?}"
    );
}

#[test]
fn removing_the_only_property_takes_its_trailing_comma() {
    let source = "interface Opt { name?: string; age?: number }\nconst o: Opt = { nme: \"x\", };\n";
    let removed = applied(source, "TS2561")
        .into_iter()
        .find(|(_, label)| label.starts_with("remove"))
        .unwrap();
    assert!(removed.0.contains("const o: Opt = {  };"), "{removed:?}");
    // Without one, only the property.
    let source = "interface Opt { name?: string; age?: number }\nconst o: Opt = { nme: \"x\" };\n";
    let removed = applied(source, "TS2561")
        .into_iter()
        .find(|(_, label)| label.starts_with("remove"))
        .unwrap();
    assert!(removed.0.contains("const o: Opt = {  };"), "{removed:?}");
}

#[test]
fn a_missing_field_of_a_quoted_name_is_listed_once() {
    let source = "interface P { \"a: b\": number }\ndeclare const v: { x: 1 } | { y: 1 };\nconst p: P = v;\n";
    let all = structured(source);
    let diff = all
        .iter()
        .flat_map(|d| d.help.iter())
        .find_map(|help| match help {
            Help::FieldDiff { missing, .. } => Some(missing.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{all:#?}"));
    assert_eq!(diff.len(), 1, "{diff:?}");
}

#[test]
fn an_optional_read_is_offered_where_its_use_takes_undefined() {
    let declare = "declare const u: { n: number; f(): number } | undefined;\ndeclare function take(n: number | undefined): void;\ndeclare function need(n: number): void;\nfunction ret(): number { return 0; }\n";
    let cases = [
        ("u.n;", true),
        ("const a = u.n;", true),
        ("const b: number | undefined = u.n;", true),
        ("const c: number = u.n;", false),
        ("if (u.n) {}", true),
        ("while (u.n) {}", true),
        ("do {} while (u.n);", true),
        ("for (; u.n; ) {}", true),
        ("const d = u.n ? 1 : 2;", true),
        ("const e = !u.n;", true),
        ("const g = typeof u.n;", true),
        ("const h = void u.n;", true),
        ("const i = u.n === 1;", true),
        ("const j = u.n ?? 1;", true),
        ("const k = u.n || 1;", true),
        ("const l = 1 || u.n;", false),
        ("const m = (u.n, 1);", true),
        ("const o = u.n + 1;", false),
        ("take(u.n);", true),
        ("need(u.n);", false),
        ("const p = (u.n);", true),
        ("const q = { v: u.n };", true),
        ("const r = `${u.n}`;", false),
        ("u.f();", true),
        ("const s: number = u.f();", false),
    ];
    for (statement, offered) in cases {
        let source = format!("{declare}{statement}\n");
        let rewrites = rewritten(&source, "TS18048");
        let optional = rewrites.iter().any(|text| text.contains("u?."));
        assert_eq!(optional, offered, "{statement}: {rewrites:?}");
    }
    // A function's returned value is checked against its return type.
    let source = "declare const u: { n: number } | undefined;\nfunction f(): number { return u.n; }\nfunction g(): number | undefined { return u.n; }\n";
    let all = hints(source, "TS18048");
    assert_eq!(all.len(), 2);
    assert!(!all[0].iter().any(|help| help.contains("u?.")), "{all:?}");
    assert!(all[1].iter().any(|help| help.contains("u?.")), "{all:?}");
    // A callee's optional call, by the same rule.
    let source = "declare const cb: (() => number) | undefined;\nconst n: number = cb();\n";
    assert!(
        !rewritten(source, "TS2722")
            .iter()
            .any(|text| text.contains("?."))
    );
    let source = "declare const cb: (() => number) | undefined;\ncb();\n";
    assert!(
        rewritten(source, "TS2722")
            .iter()
            .any(|text| text.contains("cb?.()"))
    );
}

// --- Round 3 -----------------------------------------------------------

#[test]
fn written_type_arguments_that_fit_several_signatures_show_them_and_add_nothing() {
    let source = "declare function f<T>(a: T, b: T): void;\ndeclare function f<T>(a: T, b: T, c: T): void;\nf<number>(1);\n";
    let helps = one(source, "TS2554");
    assert_eq!(
        helps,
        [
            "[signature] f<T>(a: T, b: T): void",
            "[signature] f<T>(a: T, b: T, c: T): void"
        ]
    );
}

#[test]
fn a_union_callee_of_many_members_shows_eight_signatures_and_counts_the_rest() {
    // No overload matched: each member's overloads.
    let members: Vec<String> = (0..33)
        .map(|i| format!("{{ (a: string): {i}; (a: number, b: number): {i} }}"))
        .collect();
    let source = format!("declare const v: {};\nv(true);\n", members.join(" | "));
    let all = structured(&source);
    let helps: Vec<String> = all.iter().flat_map(shown).collect();
    assert_eq!(
        kinds(&helps)
            .iter()
            .filter(|kind| **kind == "signature")
            .count(),
        8,
        "{helps:?}"
    );
    assert!(
        has(
            &helps,
            "note",
            "58 more signatures of the union's members are not shown"
        ),
        "{helps:?}"
    );
    // One union signature: its members'.
    let members: Vec<String> = (0..40).map(|i| format!("((a: \"k{i}\") => 0)")).collect();
    let source = format!("declare const u: {};\nu(\"z\");\n", members.join(" | "));
    let helps: Vec<String> = structured(&source).iter().flat_map(shown).collect();
    assert!(
        has(
            &helps,
            "note",
            "32 more signatures of the union's members are not shown"
        ),
        "{helps:?}"
    );
    // Overloads are named so.
    let overloads: String = (0..10)
        .map(|i| format!("declare function o(a: {i}): void;\n"))
        .collect();
    let source = format!("{overloads}o(\"x\");\n");
    let helps: Vec<String> = structured(&source).iter().flat_map(shown).collect();
    assert!(
        has(&helps, "note", "2 more overloads are not shown"),
        "{helps:?}"
    );
}

#[test]
fn a_parameter_of_a_nameless_callee_is_named_alone() {
    let source = "((a: number) => a)(\"x\");\n";
    let helps = one(source, "TS2345");
    assert!(
        helps.contains(&"[note] this argument is passed to parameter `a`".to_string()),
        "{helps:?}"
    );
}

#[test]
fn a_private_name_is_no_field_a_literal_writes() {
    let source = "class PN { #x = 1; y = 2 }\nconst pn: PN = { y: 2 };\n";
    let helps: Vec<String> = structured(source).iter().flat_map(shown).collect();
    assert!(!kinds(&helps).contains(&"field_diff"), "{helps:?}");
}

#[test]
fn the_places_around_an_optional_read_that_take_undefined_or_not() {
    let declare = "declare const u: { n: number } | undefined;\ndeclare const c: boolean;\n";
    let cases = [
        ("const a = -u.n;", false),
        ("const b = c ? u.n : 1;", true),
        ("const d: number = c ? 1 : u.n;", false),
        ("const e = (1, u.n);", true),
        ("const g: number = (1, u.n);", false),
        ("for (u.n;;) {}", true),
        ("for (;; u.n) {}", true),
        ("for (; c; u.n) {}", true),
        ("const h = c ? u.n : u.n;", true),
    ];
    for (statement, offered) in cases {
        let source = format!("{declare}{statement}\n");
        let all = hints(&source, "TS18048").concat();
        let optional = all.iter().any(|help| help.contains("u?."));
        assert_eq!(optional, offered, "{statement}: {all:?}");
    }
}

// --- Round 4 -----------------------------------------------------------

#[test]
fn a_parameters_default_and_a_fields_initializer_take_undefined_by_their_annotation() {
    let declare = "declare const u: { n: number } | undefined;\n";
    let cases = [
        ("function f1(a = u.n) {}", true),
        ("function f2(a: number = u.n) {}", false),
        ("function f3(a: number | undefined = u.n) {}", true),
        ("class C1 { p = u.n; }", true),
        ("class C2 { p: number = u.n; }", false),
        ("class C3 { p: number | undefined = u.n; }", true),
    ];
    for (statement, offered) in cases {
        let source = format!("{declare}{statement}\n");
        let all = hints(&source, "TS18048").concat();
        let optional = all.iter().any(|help| help.contains("u?."));
        assert_eq!(optional, offered, "{statement}: {all:?}");
    }
}

#[test]
fn a_callable_target_or_value_gets_no_field_difference() {
    let helps =
        |source: &str| -> Vec<String> { structured(source).iter().flat_map(shown).collect() };
    for source in [
        "interface F { (): void; a: number; b: string }\nconst f: F = { a: 1 };\n",
        "interface K { new (): object; a: number; b: string }\nconst k: K = { a: 1 };\n",
        "declare const fn: { (): void; a: number };\nconst p: { a: number; b: string } = fn;\n",
    ] {
        let all = helps(source);
        assert!(!kinds(&all).contains(&"field_diff"), "{source}: {all:?}");
    }
    // The same value of no signature is diffed.
    let source = "declare const ob: { a: number };\nconst p: { a: number; b: string } = ob;\n";
    assert!(has(&helps(source), "field_diff", "missing: `b: string`"));
}

#[test]
fn an_excess_field_under_satisfies_is_listed_against_the_type_that_reports_it() {
    for source in [
        // The declaration's check reports it; `satisfies` has the field.
        "const p: { a: number } = { a: 1, c: 2 } satisfies { a: number; c: number };\n",
        "const p: { a: number } = ({ a: 1, c: 2 } satisfies { a: number; c: number });\n",
        // `satisfies` reports it.
        "const p = { a: 1, c: 2 } satisfies { a: number };\n",
    ] {
        let helps = one(source, "TS2353");
        assert!(
            helps.contains(&"[candidates] members: a".to_string()),
            "{source}: {helps:?}"
        );
    }
}

// --- The guard-to-test audit before round 5 ---------------------------

/// Every help of every diagnostic of `source`.
fn all_helps(source: &str) -> Vec<String> {
    structured(source).iter().flat_map(shown).collect()
}

#[test]
fn an_outer_callee_of_no_signature_leaves_the_inner_arity_its_own() {
    // The outer call's callee is no function (TS2349): its error
    // signature takes nothing, and measures no arity.
    let source = "declare const K: new (a: number) => {};\nnew K()(1);\n";
    let helps = one(source, "TS2554");
    assert!(
        has(&helps, "signature", "new K(a: number): {}"),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2554")[0].contains("new K(a)(1);"));
    let source = "declare const g: {};\nclass C { constructor(a: number) {} }\ng(1, new C());\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "new C(a: number): C"), "{helps:?}");
}

#[test]
fn no_overload_matched_of_generic_overloads_shows_each() {
    // The pin's candidate is the longest, no combined signature.
    let source = "declare function g<T extends string>(a: T): T;\ndeclare function g(a: number): number;\ng(true);\n";
    assert_eq!(
        one(source, "TS2769"),
        [
            "[signature] g<T extends string>(a: T): T",
            "[signature] g(a: number): number"
        ]
    );
    let source =
        "declare function g<T>(a: T): T;\ndeclare function g<T>(a: T, b: T, c: T): T;\ng(1, 2);\n";
    let helps = one(source, "TS2575");
    assert!(has(&helps, "signature", "g<T>(a: T): T"), "{helps:?}");
    assert!(
        has(&helps, "signature", "g<T>(a: T, b: T, c: T): T"),
        "{helps:?}"
    );
}

#[test]
fn a_new_or_a_tag_passed_as_a_failing_argument_is_the_outer_calls_argument() {
    for source in [
        "class C { constructor() {} }\nfunction take(n: number) {}\ntake(new C());\n",
        "function tag(s: TemplateStringsArray) {}\nfunction take(n: number) {}\ntake(tag`x`);\n",
    ] {
        let helps = one(source, "TS2345");
        assert!(
            has(&helps, "signature", "take(n: number): void"),
            "{source}: {helps:?}"
        );
        assert!(has(&helps, "note", "parameter `n` of `take`"), "{helps:?}");
    }
}

#[test]
fn a_new_that_is_the_callee_of_a_new_or_a_tag_is_its_own() {
    // A `new`'s and a tag's arity is reported at themselves, never at
    // their callee.
    let source = "declare const K: new (a: number) => new (b: number) => object;\nnew new K()();\n";
    let all = hints(source, "TS2554");
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "new K(a: number)")),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "(b: number): object")),
        "{all:?}"
    );
    let source = "declare const K: new (a: number) => (s: TemplateStringsArray, b: number) => void;\nnew K()`x`;\n";
    let all = hints(source, "TS2554");
    assert!(
        all.iter()
            .any(|helps| has(helps, "signature", "new K(a: number)")),
        "{all:?}"
    );
}

#[test]
fn an_outer_rest_takes_an_excess_new_and_a_rest_takes_any_count() {
    let source =
        "class C { constructor(a: number) {} }\nfunction r(...xs: unknown[]) {}\nr(1, new C());\n";
    let helps = one(source, "TS2554");
    assert!(has(&helps, "signature", "new C(a: number): C"), "{helps:?}");
    let source = "declare const K: new (a: number) => (...b: number[]) => void;\nnew K()(1, 2);\n";
    let helps = one(source, "TS2554");
    assert!(
        has(
            &helps,
            "signature",
            "new K(a: number): (...b: number[]) => void"
        ),
        "{helps:?}"
    );
    assert!(rewritten(source, "TS2554")[0].contains("new K(a)(1, 2);"));
}

#[test]
fn a_new_of_a_union_shows_each_members_construct_signatures() {
    let source = "declare const V: { new (a: string): 0; new (a: number, b: number): 0 } | { new (a: string): 1; new (a: number, b: number): 1 };\nnew V(true);\n";
    let helps = all_helps(source);
    for signature in [
        "new V(a: string): 0",
        "new V(a: number, b: number): 0",
        "new V(a: string): 1",
        "new V(a: number, b: number): 1",
    ] {
        assert!(
            has(&helps, "signature", signature),
            "{signature}: {helps:?}"
        );
    }
}

#[test]
fn a_default_constructor_and_a_for_heads_arrow_have_no_doc() {
    let source = "/** Doc C. */\nclass C {}\nnew C(1);\n";
    let reported = diagnostic(source, "TS2554");
    assert!(
        matches!(reported.help.first(), Some(Help::Signature { text, doc: None }) if text == "new C(): C"),
        "{:?}",
        reported.help
    );
    let source = "/** Loop doc. */\nfor (const f = (a: number) => a; ;) { f(); break; }\n";
    let reported = diagnostic(source, "TS2554");
    assert!(
        matches!(reported.help.first(), Some(Help::Signature { text, doc: None }) if text == "f(a: number): number"),
        "{:?}",
        reported.help
    );
}

#[test]
fn a_rest_signatures_earlier_parameters_are_named() {
    let source = "function f(t: [number], ...r: number[]) {}\nf(1);\n";
    assert!(
        one(source, "TS2345")
            .contains(&"[note] this argument is passed to parameter `t` of `f`".to_string())
    );
    // A spread after the argument does not shift it.
    let source = "function f(a: number, ...r: number[]) {}\nf(\"x\", ...[1]);\n";
    assert!(has(&one(source, "TS2345"), "note", "parameter `a` of `f`"));
    // A rest parameter among the missing ones: no placeholder.
    let source = "function f(a: number, ...r: [number]) {}\nf();\n";
    let helps = one(source, "TS2554");
    assert_eq!(kinds(&helps), ["signature"], "{helps:?}");
}

#[test]
fn a_spread_field_optional_in_both_or_required_in_the_value_gets_no_spread_note() {
    for source in [
        "declare const o: { a?: string };\nconst p: { a?: number } = { ...o };\n",
        "declare const o: { a: string };\nconst p: { a: number } = { ...o };\n",
    ] {
        let helps = all_helps(source);
        assert!(
            has(&helps, "field_diff", "`a`: expected `number"),
            "{source}: {helps:?}"
        );
        assert!(
            !has(&helps, "note", "a spread may leave"),
            "{source}: {helps:?}"
        );
    }
}

#[test]
fn a_compound_assignment_and_an_unaliased_intersection_target() {
    // `+=` relates no object: no field.
    let source = "declare let n: number;\nn += \"s\";\n";
    assert!(is_advice(&one(source, "TS2322"), 2322));
    // An intersection has no declaration to name.
    let source = "declare const v: { a: number };\nconst ab: { a: number } & { b: number } = v;\n";
    let reported = structured(source);
    let helps: Vec<String> = reported.iter().flat_map(shown).collect();
    assert!(
        has(&helps, "field_diff", "missing: `b: number`"),
        "{helps:?}"
    );
    assert!(
        reported
            .iter()
            .flat_map(|d| d.related.iter())
            .all(|related| !related.message.starts_with("the expected type"))
    );
}

#[test]
fn an_excess_fields_near_miss_skips_spreads_and_keys_of_no_text() {
    let source = "const p: { a: number } = { ...{ a: 1 }, zz: 2 };\n";
    let helps = one(source, "TS2353");
    assert!(has(&helps, "did_you_mean", "`a`"), "{helps:?}");
    assert!(has(&helps, "rewrite", "rename `zz`"), "{helps:?}");
    assert!(
        helps.contains(&"[candidates] members: a".to_string()),
        "{helps:?}"
    );
    let source = "declare const k: string;\nconst p: { a: number } = { [k]: 1, a: 1, zz: 2 };\n";
    let helps = one(source, "TS2353");
    assert!(has(&helps, "rewrite", "remove `zz`"), "{helps:?}");
    assert!(
        helps.contains(&"[candidates] members: a".to_string()),
        "{helps:?}"
    );
}

#[test]
fn the_fields_listed_skip_private_names_and_list_a_shared_field_once() {
    let source = "class PN { #x = 1; y = 2 }\nconst pn: PN = { y: 2, zz: 1 };\n";
    let helps = one(source, "TS2353");
    assert!(
        helps.contains(&"[candidates] members: y".to_string()),
        "{helps:?}"
    );
    let source = "type U = { a: number; x: number } | { a: string; y: number };\nconst u: U = { a: 1, zz: 1 };\n";
    let helps = one(source, "TS2353");
    assert!(
        helps.contains(&"[candidates] members: a, x, y".to_string()),
        "{helps:?}"
    );
}

#[test]
fn an_element_key_ends_the_chain_and_a_parenthesized_name_is_guarded_by_name() {
    let source =
        "declare const u: { n: number } | undefined;\ndeclare const xs: number[];\nxs[u.n];\n";
    let rewrites = rewritten(source, "TS18048");
    assert!(
        rewrites.iter().all(|text| !text.contains("u?.")),
        "{rewrites:?}"
    );
    assert!(
        rewrites.iter().any(|text| text.contains("xs[u!.n]")),
        "{rewrites:?}"
    );
    let source = "declare const n: number | undefined;\nconst m = (n) + 1;\n";
    let helps = all_helps(source);
    assert!(
        has(&helps, "note", "inside `if ((n) !== undefined)"),
        "{helps:?}"
    );
}

#[test]
fn a_get_of_no_map_gets_no_map_note() {
    for source in [
        "declare const r: { get(): { n: number } | undefined } & { x: number };\nr.get().n;\n",
        "declare const o: { get(k: string): { n: number } | undefined };\no.get(\"k\").n;\n",
    ] {
        let helps = all_helps(source);
        assert!(
            !helps.iter().any(|help| help.contains("Map.get")),
            "{source}: {helps:?}"
        );
        assert!(!helps.is_empty(), "{source}");
    }
}

/// Whether `elapsed` is within three times the check's own `control`
/// time and 300 ms, so that the machine's load scales both.
fn within(elapsed: std::time::Duration, control: std::time::Duration) -> bool {
    elapsed
        < control
            .saturating_mul(3)
            .saturating_add(std::time::Duration::from_millis(300))
}

#[test]
fn the_hints_of_many_calls_and_assignments_share_the_budget() {
    // 600 arity errors on a function of 4,000 parameters and 600
    // assignments to a type of 4,000 fields: each writes the signature or
    // walks the fields, so the budget runs out before the last of each,
    // which gets none. Timed against the check alone (the same program,
    // no hint) in the same run.
    let parameters: String = (0..4000).map(|i| format!("p{i}: number, ")).collect();
    let fields: String = (0..4000).map(|i| format!("f{i}: number; ")).collect();
    let calls: String = (0..600).map(|_| "wide();\n").collect();
    let assignments: String = (0..600)
        .map(|i| format!("const v{i}: Wide = {{ f0: \"\" }} as {{ f0: string }};\n"))
        .collect();
    let program = format!(
        "declare function wide({parameters}): void;\ninterface Wide {{ {fields} }}\n{calls}{assignments}"
    );
    let started = std::time::Instant::now();
    assert_eq!(checked_alone(&program), 1200);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let arity = checked_hints(&program, "TS2554");
    let elapsed = started.elapsed();
    assert_eq!(arity.len(), 600);
    assert!(!arity[0].is_empty());
    assert!(arity[599].is_empty(), "{:?}", arity[599]);
    assert!(
        within(elapsed, control),
        "{elapsed:?} against the check's {control:?}"
    );
    // The assignments come after the calls: the budget is spent.
    let assigned = checked_hints(&program, "TS2740");
    assert_eq!(assigned.len(), 600);
    assert!(assigned[599].is_empty(), "{:?}", assigned[599]);
    // Alone, the assignments' differences spend it too.
    let alone = format!(
        "interface Wide {{ {fields} }}\n{}",
        (0..600)
            .map(|i| format!("const v{i}: Wide = {{ f0: \"\" }} as {{ f0: string }};\n"))
            .collect::<String>()
    );
    let assigned = checked_hints(&alone, "TS2740");
    assert_eq!(assigned.len(), 600);
    assert!(!assigned[0].is_empty());
    assert!(assigned[599].is_empty(), "{:?}", assigned[599]);
}

#[test]
fn many_unmatched_diagnostics_are_located_in_bounded_time() {
    // 3,000 calls of two excess arguments, each a span no node has (one
    // excess argument is a node's span): the enclosing walk is bounded
    // (against the check alone), flat and inside nested blocks.
    for depth in [0, 400] {
        let calls: String = (0..3000).map(|_| "f(1, 2, 3);\n").collect();
        let open = "{\n".repeat(depth);
        let close = "}\n".repeat(depth);
        let program = format!("function f(a: number) {{}}\n{open}{calls}{close}");
        let started = std::time::Instant::now();
        assert_eq!(checked_alone(&program), 3000);
        let control = started.elapsed();
        let started = std::time::Instant::now();
        let all = checked_hints(&program, "TS2554");
        let elapsed = started.elapsed();
        assert_eq!(all.len(), 3000);
        assert_eq!(all[0], ["[signature] f(a: number): void"]);
        assert!(
            within(elapsed, control),
            "{depth}: {elapsed:?} against the check's {control:?}"
        );
    }
}

// --- The golden --------------------------------------------------------

/// One program per code of the three families, and the golden of its
/// diagnostics' structured help (`hints-calls.txt`): the code, the
/// message, each help's kind and text, then each related location's
/// message.
const GOLDEN_PROGRAMS: [(&str, &str); 21] = [
    (
        "TS2554",
        "/** Greets a user. */\nfunction greet(name: string, loud: boolean) {}\ngreet(\"u\");\n",
    ),
    (
        "TS2555",
        "function log(first: string, ...rest: number[]) {}\nlog();\n",
    ),
    (
        "TS2575",
        "declare function pick(a: string): string;\ndeclare function pick(a: number, b: number, c: number): number;\npick(1, 2);\n",
    ),
    (
        "TS2556",
        "function add(a: number, b: number) {}\nconst xs = [1, 2];\nadd(...xs);\n",
    ),
    (
        "TS2345",
        "interface User { name: string; age: number }\nfunction save(user: User) {}\ndeclare const u: { name: string; age: string };\nsave(u);\n",
    ),
    (
        "TS2769",
        "declare function pick(a: string): string;\ndeclare function pick(a: number): number;\npick(true);\n",
    ),
    (
        "TS2322",
        "interface Point { x: number; y: number }\ndeclare const v: { x: number; y: string };\nfunction f(): Point {\n  return v;\n}\n",
    ),
    (
        "TS2741",
        "interface Point { x: number; y: number }\nconst p: Point = { x: 1 };\n",
    ),
    (
        "TS2739",
        "interface Point { x: number; y: number; z: number }\nconst p: Point = { x: 1 };\n",
    ),
    (
        "TS2740",
        "interface Wide { a: number; b: number; c: number; d: number; e: number; f: number; g: number }\nconst w: Wide = { a: 1 };\n",
    ),
    (
        "TS2353",
        "interface Point { x: number; y: number }\nconst p: Point = { x: 1, y: 2, zzzz: 3 };\n",
    ),
    (
        "TS2561",
        "interface Opts { width: number; height?: number }\nconst o: Opts = { width: 1, heigth: 2 };\n",
    ),
    (
        "TS2531",
        "declare function find(): { name: string } | null;\nfind().name;\n",
    ),
    (
        "TS2532",
        "const scores = new Map<string, { best: number }>();\nscores.get(\"ada\").best;\n",
    ),
    (
        "TS2533",
        "declare function find(): { name: string } | null | undefined;\nfind().name;\n",
    ),
    (
        "TS18047",
        "interface User { name: string }\ndeclare const user: User | null;\nuser.name;\n",
    ),
    (
        "TS18048",
        "declare const count: number | undefined;\nconst next = count + 1;\n",
    ),
    (
        "TS18049",
        "declare const label: string | null | undefined;\nlabel.length;\n",
    ),
    (
        "TS2721",
        "declare const done: (() => void) | null;\ndone();\n",
    ),
    (
        "TS2722",
        "interface Hooks { onExit?(): void }\ndeclare const hooks: Hooks;\nhooks.onExit();\n",
    ),
    (
        "TS2723",
        "declare const done: (() => void) | null | undefined;\ndone();\n",
    ),
];

fn golden_text() -> String {
    let mut text = String::new();
    for (code, source) in GOLDEN_PROGRAMS {
        text.push_str(&format!("=== {code}\n{source}"));
        for diagnostic in structured(source) {
            if diagnostic.code.to_string() != code {
                continue;
            }
            text.push_str(&format!("--- {} {}\n", diagnostic.code, diagnostic.message));
            for help in &diagnostic.help {
                text.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
            }
            for related in &diagnostic.related {
                text.push_str(&format!("(related) {}\n", related.message));
            }
        }
    }
    text
}

#[test]
fn each_call_assignment_and_nullable_code_has_its_golden() {
    // Every code of the three families, in order, and each program
    // reports its code with help.
    let listed: Vec<String> = super::CALL_CODES
        .iter()
        .chain(&super::ASSIGN_CODES)
        .chain(&super::NULLABLE_CODES)
        .map(|code| format!("TS{code}"))
        .collect();
    let golden: Vec<&str> = GOLDEN_PROGRAMS.iter().map(|(code, _)| *code).collect();
    assert_eq!(golden, listed);
    for (code, source) in GOLDEN_PROGRAMS {
        let all = hints(source, code);
        assert_eq!(all.len(), 1, "{code}");
        assert!(!all[0].is_empty(), "{code}: no help");
    }
    let text = golden_text();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/goldens/hints-calls.txt");
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(path, &text).unwrap();
        return;
    }
    assert_eq!(text, std::fs::read_to_string(path).unwrap());
}

#[test]
fn a_field_the_profile_rejects_is_a_mismatch_where_the_pin_holds_it() {
    // `e: number` at `E` holds in the pin's relation; row `nominal-enums`
    // rejects it (D-906), so the difference lists it beside `s`.
    let source = "enum E { A = 1 }\ninterface T { e: E; s: string }\nconst v = { e: 1 as number, s: 2 };\nconst w: T = v;\n";
    let reported = diagnostic(source, "TS2322");
    let Some(Help::FieldDiff { mismatched, .. }) = reported.help.first() else {
        panic!("{:?}", reported.help);
    };
    let names: Vec<&str> = mismatched.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["e", "s"], "{mismatched:?}");
}
