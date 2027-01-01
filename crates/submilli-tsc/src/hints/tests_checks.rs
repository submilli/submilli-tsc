//! Tests of the tuple-bounds, index, definite-assignment and cast hints
//! (DIA-007).

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use super::tests::{checked_alone, checked_hints, is_advice, structured};
use crate::diagnostic::{Diagnostic, Help};
use crate::filled_array_hook_tests::called;

/// The helps of `diagnostic` as `[kind] text`.
fn shown(diagnostic: &Diagnostic) -> Vec<String> {
    diagnostic
        .help
        .iter()
        .map(|help| format!("[{}] {}", help.kind(), help.text()))
        .collect()
}

/// Each diagnostic of `source` of the code `code`, with its helps as
/// `[kind] text`.
fn hints(source: &str, code: &str) -> Vec<Vec<String>> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(shown)
        .collect()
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

/// The helps of the one diagnostic of `code` in `source`.
fn one(source: &str, code: &str) -> Vec<String> {
    shown(&diagnostic(source, code))
}

/// `source` with each rewrite of `diagnostic` applied alone.
fn applied_to(source: &str, diagnostic: &Diagnostic) -> Vec<String> {
    diagnostic
        .help
        .iter()
        .filter_map(|help| match help {
            Help::Rewrite {
                span, replacement, ..
            } => {
                let (start, end) = (span.start as usize, span.end as usize);
                Some(format!(
                    "{}{replacement}{}",
                    &source[..start],
                    &source[end..]
                ))
            }
            _ => None,
        })
        .collect()
}

/// `source` with each rewrite of the one diagnostic of `code` applied
/// alone.
fn applied(source: &str, code: &str) -> Vec<String> {
    applied_to(source, &diagnostic(source, code))
}

/// The codes of the diagnostics of `source`.
fn codes(source: &str) -> Vec<String> {
    structured(source)
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}

const PAIR: &str = "const t: [number, string] = [1, \"a\"];\n";

// --- Tuple bounds (TS2493, TS2514) -------------------------------------

#[test]
fn a_read_past_a_tuples_end_is_rewritten_to_at_where_its_use_takes_it() {
    // A statement, an unannotated variable, a place of a type that holds
    // the elements and `undefined`, an argument of `unknown`.
    for (read, rewritten) in [
        ("t[5];\n", "t.at(5);\n"),
        ("const v = t[5];\n", "const v = t.at(5);\n"),
        (
            "const v: number | string | undefined = t[5];\n",
            "const v: number | string | undefined = t.at(5);\n",
        ),
        (
            "function take(x: unknown) {}\ntake(t[5]);\n",
            "function take(x: unknown) {}\ntake(t.at(5));\n",
        ),
    ] {
        let source = format!("{PAIR}{read}");
        assert_eq!(
            one(&source, "TS2493"),
            [
                "[rewrite] read it with `.at`: it gives `undefined` past the tuple's end, a value of type `string | number | undefined`: `.at(5)`"
            ],
            "{read}"
        );
        assert_eq!(applied(&source, "TS2493"), [format!("{PAIR}{rewritten}")]);
        // The rewritten program has no error.
        assert!(
            codes(&format!("{PAIR}{rewritten}")).is_empty(),
            "{rewritten}"
        );
    }
}

#[test]
fn a_read_past_a_tuples_end_whose_use_takes_no_undefined_gets_the_at_in_words() {
    for read in [
        "const n: number = t[3];\n",
        "const n = t[3] + 1;\n",
        "const n = t[3].toString();\n",
    ] {
        let source = format!("{PAIR}{read}");
        assert_eq!(
            hints(&source, "TS2493"),
            [[
                "[note] a read with `.at(3)` is of type `string | number | undefined` (it gives `undefined` past the tuple's end), which the use here must take"
            ]],
            "{read}"
        );
    }
}

#[test]
fn an_optional_chains_read_past_a_tuples_end_keeps_its_question_dot() {
    let source = "declare const t: [number, string] | undefined;\nconst v = t?.[4];\n";
    assert_eq!(
        applied(source, "TS2493"),
        ["declare const t: [number, string] | undefined;\nconst v = t?.at(4);\n"]
    );
}

#[test]
fn a_negative_index_is_rewritten_to_at_which_counts_from_the_end() {
    let source = format!("{PAIR}const last = t[-1];\n");
    assert_eq!(
        one(&source, "TS2514"),
        [
            "[rewrite] read it with `.at`: it counts a negative index from the end (`-1` is the last element), a value of type `string | number | undefined`: `.at(-1)`"
        ]
    );
    assert_eq!(
        applied(&source, "TS2514"),
        [format!("{PAIR}const last = t.at(-1);\n")]
    );
    let chained = "declare const t: [number, string] | undefined;\nconst v = t?.[-2];\n";
    assert_eq!(
        applied(chained, "TS2514"),
        ["declare const t: [number, string] | undefined;\nconst v = t?.at(-2);\n"]
    );
    let typed = format!("{PAIR}const last: number = t[-1];\n");
    assert_eq!(
        one(&typed, "TS2514"),
        [
            "[note] a read with `.at(-1)` is of type `string | number | undefined` (it counts a negative index from the end (`-1` is the last element)), which the use here must take"
        ]
    );
}

#[test]
fn a_write_past_a_tuples_end_gets_no_at() {
    // `.at(i)` is no target: an assignment, an update, a `delete`.
    for write in [
        "t[5] = 1;\n",
        "t[5]++;\n",
        "delete t[5];\n",
        "[t[5]] = [1];\n",
    ] {
        let source = format!("{PAIR}{write}");
        let all = hints(&source, "TS2493");
        assert!(!all.is_empty(), "{write}");
        assert!(
            all.iter().all(|helps| is_advice(helps, 2493)),
            "{write}: {all:?}"
        );
    }
}

#[test]
fn an_index_too_long_to_quote_gets_no_at() {
    // An index of more than 60 bytes, or of more than one line.
    let name = "k".repeat(61);
    let long = format!("{PAIR}const {name} = 5;\nconst v = t[{name}];\n");
    assert!(is_advice(&one(&long, "TS2493"), 2493));
    let lines = format!("{PAIR}const v = t[(\n  5)];\n");
    assert!(is_advice(&one(&lines, "TS2493"), 2493));
    // At 60 bytes, it is quoted.
    let name = "k".repeat(60);
    let fits = format!("{PAIR}const {name} = 5;\nconst v = t[{name}];\n");
    assert_eq!(
        applied(&fits, "TS2493"),
        [format!(
            "{PAIR}const {name} = 5;\nconst v = t.at({name});\n"
        )]
    );
}

#[test]
fn a_tuple_of_a_type_parameter_reads_its_constraints_elements() {
    let source = "function first<T extends [number]>(v: T) { return v[2]; }\n";
    assert_eq!(
        one(source, "TS2493"),
        [
            "[rewrite] read it with `.at`: it gives `undefined` past the tuple's end, a value of type `number | undefined`: `.at(2)`"
        ]
    );
}

#[test]
fn an_index_past_a_tuples_end_in_a_type_gets_no_edit() {
    let source = "type Fifth = [number][5];\ntype Last = [number][-1];\n";
    assert!(is_advice(&one(source, "TS2493"), 2493));
    assert!(is_advice(&one(source, "TS2514"), 2514));
}

#[test]
fn a_patterns_element_past_a_tuples_end_gets_a_default() {
    // A binding element by its name (a name, a nested pattern), by an
    // index of an object pattern, in a parameter and a `for` head; an
    // assignment pattern's element (parenthesized too) and property.
    let label = "[rewrite] give it a default, which it takes where the tuple has no element at the index (replace `fallback` with the value): ` = fallback`";
    let assigned = "let x1 = 0, x2 = 0, x3 = 0;\ndeclare const two: [number, number];\n";
    for (pattern, defaulted) in [
        (
            format!("{PAIR}const [x, y, z] = t;\n"),
            "const [x, y, z = fallback] = t;",
        ),
        (
            format!("{PAIR}const [m, n, [o]] = t;\n"),
            "const [m, n, [o] = fallback] = t;",
        ),
        (
            format!("{PAIR}const {{ 0: zero, 2: two }} = t;\n"),
            "const { 0: zero, 2: two = fallback } = t;",
        ),
        (
            "declare function each(f: (x: [number, number]) => void): void;\neach(([p, q, r]) => {});\n".to_string(),
            "each(([p, q, r = fallback]) => {});",
        ),
        (
            format!("{PAIR}for (const [a, b, c] of [t]) {{}}\n"),
            "for (const [a, b, c = fallback] of [t]) {}",
        ),
        (
            format!("{assigned}[x1, x2, x3] = two;\n"),
            "[x1, x2, x3 = fallback] = two;",
        ),
        (
            format!("{assigned}[x1, x2, (x3)] = two;\n"),
            "[x1, x2, (x3) = fallback] = two;",
        ),
        (
            format!("{assigned}({{ 2: x3 }} = two);\n"),
            "({ 2: x3 = fallback } = two);",
        ),
        // A computed key reports at its expression.
        (
            format!("{PAIR}const {{ [2]: a }} = t;\n"),
            "const { [2]: a = fallback } = t;",
        ),
        (
            format!("{assigned}({{ [2]: x3 }} = two);\n"),
            "({ [2]: x3 = fallback } = two);",
        ),
    ] {
        let found: Vec<Diagnostic> = structured(&pattern)
            .into_iter()
            .filter(|d| d.code.to_string() == "TS2493")
            .collect();
        assert_eq!(found.len(), 1, "{pattern}");
        assert_eq!(shown(&found[0]), [label], "{pattern}");
        let rewritten = applied_to(&pattern, &found[0]);
        assert_eq!(rewritten.len(), 1);
        assert!(rewritten[0].contains(defaulted), "{pattern}: {rewritten:?}");
        // The default, once written, compiles (an iterable for a nested
        // pattern).
        let value = if defaulted.contains("[o]") { "[0]" } else { "0" };
        let written = rewritten[0].replace("fallback", value);
        let checked: Vec<String> = codes(&written)
            .into_iter()
            .filter(|code| code.starts_with("TS"))
            .collect();
        assert!(checked.is_empty(), "{written}: {checked:?}");
    }
}

#[test]
fn a_patterns_element_under_a_written_type_gets_the_repairs_in_words() {
    // The element is of type `never` there: no default compiles.
    let note = "[note] the pattern's written type has no element at the index, so no default compiles here: drop the element, or give the written type an optional element there and the element a default";
    for (pattern, element) in [
        (
            "declare const t: [number, number];\nconst [a, b, c]: [number, number] = t;\n",
            "c]:",
        ),
        (
            "declare const t: [number, number];\nconst { 2: d }: [number, number] = t;\n",
            "d }",
        ),
        (
            "declare const t: [number, number];\nconst { [2]: d }: [number, number] = t;\n",
            "d }",
        ),
        ("function g([p, q, r]: [number, number]) {}\n", "r]:"),
        ("function h([[p, q, r]]: [[number, number]]) {}\n", "r]]:"),
    ] {
        assert_eq!(one(pattern, "TS2493"), [note], "{pattern}");
        let (name, rest) = element.split_at(1);
        let defaulted = pattern.replace(element, &format!("{name} = 0{rest}"));
        assert_ne!(defaulted, pattern);
        assert!(
            codes(&defaulted).contains(&"TS2322".to_string()),
            "{defaulted}"
        );
    }
}

#[test]
fn a_patterns_element_at_a_negative_key_gets_a_default() {
    let label = "[rewrite] give it a default, which it takes where the tuple has no element at the index (replace `fallback` with the value): ` = fallback`";
    for (pattern, defaulted) in [
        (
            format!("{PAIR}const {{ \"-1\": a }} = t;\n"),
            "const { \"-1\": a = fallback } = t;",
        ),
        (
            format!("{PAIR}const {{ [-1]: b }} = t;\n"),
            "const { [-1]: b = fallback } = t;",
        ),
    ] {
        let found = diagnostic(&pattern, "TS2514");
        assert_eq!(shown(&found), [label], "{pattern}");
        let rewritten = applied_to(&pattern, &found);
        assert!(rewritten[0].contains(defaulted), "{pattern}: {rewritten:?}");
        // The default, once written, silences it.
        let written = rewritten[0].replace("fallback", "0");
        assert!(codes(&written).is_empty(), "{written}");
    }
}

#[test]
fn a_string_literal_index_is_written_as_its_number_in_at() {
    for (index, at) in [("\"5\"", "5"), ("`5`", "5"), ("\"-1\"", "-1")] {
        let source = format!("{PAIR}const b = t[{index}];\n");
        let code = if at == "-1" { "TS2514" } else { "TS2493" };
        assert_eq!(
            applied(&source, code),
            [format!("{PAIR}const b = t.at({at});\n")],
            "{index}"
        );
        assert!(
            codes(&format!("{PAIR}const b = t.at({at});\n")).is_empty(),
            "{index}"
        );
    }
    // `.at` truncates its argument: a number index of no integer form
    // gets none (`t[1.5]` is `undefined`, `t.at(1.5)` the element 1), nor
    // a string of a variable (`.at` takes no string).
    for index in ["1.5", "-1.5"] {
        let source = format!("{PAIR}const b = t[{index}];\n");
        let helps: Vec<String> = hints(&source, "TS2493")
            .into_iter()
            .chain(hints(&source, "TS2514"))
            .flatten()
            .collect();
        assert!(
            !helps.iter().any(|help| help.contains(".at(")),
            "{index}: {helps:?}"
        );
    }
    let named = format!("{PAIR}const s = \"5\";\nconst b = t[s];\n");
    assert!(
        !hints(&named, "TS2493")
            .concat()
            .iter()
            .any(|help| help.contains(".at("))
    );
    let integer =
        format!("{PAIR}const i = 5;\nenum E {{ A = 4 }}\nconst b = t[i];\nconst c = t[E.A];\n");
    let rewritten = structured(&integer)
        .iter()
        .filter(|d| d.code.to_string() == "TS2493")
        .map(|d| applied_to(&integer, d))
        .collect::<Vec<_>>();
    assert_eq!(rewritten.len(), 2, "{rewritten:?}");
    assert!(rewritten[0][0].contains("t.at(i)"), "{rewritten:?}");
    assert!(rewritten[1][0].contains("t.at(E.A)"), "{rewritten:?}");
    // A numeric name of no integer form gets no `.at`.
    for index in ["\"05\"", "\"1.5\"", "\"-0\""] {
        let source = format!("{PAIR}const b = t[{index}];\n");
        let helps: Vec<String> = hints(&source, "TS2493")
            .into_iter()
            .chain(hints(&source, "TS2514"))
            .flatten()
            .collect();
        assert!(
            !helps.iter().any(|help| help.contains(".at(")),
            "{index}: {helps:?}"
        );
    }
}

#[test]
fn a_patterns_element_with_a_default_or_a_rest_is_no_error_past_the_end() {
    // The sides `default_point` leaves out: the pin reports none there.
    for pattern in [
        format!("{PAIR}const [a, b, c = 2] = t;\n"),
        format!("{PAIR}const [d, ...rest] = t;\n"),
        format!("{PAIR}const {{ 3: three = 0 }} = t;\n"),
        "let x1 = 0, x2 = 0, x3 = 0;\nlet x4: number[] = [];\ndeclare const two: [number, number];\n[x1, x2, x3 = 3] = two;\n[x1, x2, ...x4] = two;\n({ 2: x3 = 4 } = two);\n".to_string(),
    ] {
        assert!(!codes(&pattern).contains(&"TS2493".to_string()), "{pattern}");
    }
}

// --- Index types and keys (TS7015, TS7053) ------------------------------

#[test]
fn an_index_of_no_number_type_names_its_type_and_the_receivers() {
    for (source, note) in [
        (
            "const xs: number[] = [];\ndeclare const k: string;\nconst v = xs[k];\n",
            "[note] the index is of type `string`, and `number[]` is indexed by a `number`",
        ),
        (
            "const xs: number[] = [];\nconst v = xs[\"x\"];\n",
            "[note] the index is of type `\"x\"`, and `number[]` is indexed by a `number`",
        ),
        // A write, and a receiver of number keys.
        (
            "const r: Record<number, boolean> = {};\ndeclare const k: string;\nr[k] = true;\n",
            "[note] the index is of type `string`, and `Record<number, boolean>` is indexed by a `number`",
        ),
        // An optional chain's receiver, without its `undefined`.
        (
            "declare const xs: number[] | undefined;\ndeclare const k: string;\nconst v = xs?.[k];\n",
            "[note] the index is of type `string`, and `number[]` is indexed by a `number`",
        ),
    ] {
        assert_eq!(one(source, "TS7015"), [note], "{source}");
    }
}

#[test]
fn a_dynamic_key_of_an_object_of_no_index_signature_lists_its_keys() {
    let source = "const limits = { low: 1, high: 9 };\ndeclare const name: string;\nconst limit = limits[name];\n";
    assert_eq!(
        one(source, "TS7053"),
        [
            "[candidates] members: low, high",
            "[note] the key may name a key it does not have, and it has no index signature: index it by one of its keys, or give it a type of arbitrary keys (`Record<string, V>`, or a `Map<string, V>`)",
        ]
    );
    // A class's private member is no key a program may read outside it.
    let class = "class K { private s = 1; v = 2; m() {} }\ndeclare const c: K;\ndeclare const k: string;\nconst r = c[k];\n";
    assert_eq!(one(class, "TS7053")[0], "[candidates] members: v, m");
    // More than 20 keys: the first 20 and the total.
    let keys: String = (0..22).map(|i| format!("k{i}: {i}, ")).collect();
    let many = format!("const big = {{ {keys}}};\ndeclare const k: string;\nconst r = big[k];\n");
    let helps = one(&many, "TS7053");
    assert!(helps[0].ends_with("k19 (22)"), "{helps:?}");
    // A union of object types has no key in common: the note alone.
    let union = "declare const u: { a: number } | { b: string };\ndeclare const k: string;\nconst r = u[k];\n";
    let helps = one(union, "TS7053");
    assert_eq!(helps.len(), 1);
    assert!(
        helps[0].starts_with("[note] the key may name a key it does not have"),
        "{helps:?}"
    );
}

#[test]
fn a_dynamic_key_outside_the_keys_of_an_index_signature_names_them() {
    let source = "declare const attributes: { [key: `data-${string}`]: string };\ndeclare const name: string;\nconst value = attributes[name];\n";
    assert_eq!(
        one(source, "TS7053"),
        ["[note] its index signatures take keys of type `` `data-${string}` ``"]
    );
}

#[test]
fn a_dynamic_key_outside_two_index_signatures_names_both_key_types() {
    let source = "declare const o: { [t: `x${string}`]: number; [u: `y${string}`]: number };\ndeclare const k: string;\nconst v = o[k];\n";
    assert_eq!(
        one(source, "TS7053"),
        ["[note] its index signatures take keys of type `` `x${string}` ``, `` `y${string}` ``"]
    );
}

#[test]
fn a_dynamic_symbol_key_is_offered_a_type_of_every_property_key() {
    let source = "const obj = { alpha: 1 };\ndeclare const sym: symbol;\nconst v = obj[sym];\n";
    let helps = one(source, "TS7053");
    assert_eq!(
        helps.last().map(String::as_str),
        Some(
            "[note] the key may name a key it does not have, and it has no index signature: index it by one of its keys, or give it a type of arbitrary keys (`Record<string | number | symbol, V>`, or a `Map<string | number | symbol, V>`)"
        ),
        "{helps:?}"
    );
    // The repair compiles: the prelude has no `PropertyKey`.
    let repaired = "declare const sym: symbol;\nconst r: Record<string | number | symbol, number> = {};\nconst m: Map<string | number | symbol, number> = new Map();\nconst a = r[sym];\nconst b = m.get(sym);\n";
    let checked: Vec<String> = codes(repaired)
        .into_iter()
        .filter(|code| code.starts_with("TS"))
        .collect();
    assert!(checked.is_empty(), "{checked:?}");
    let number = "const obj = { alpha: 1 };\ndeclare const n: number;\nconst v = obj[n];\n";
    assert!(
        one(number, "TS7053")
            .last()
            .is_some_and(|help| help.contains("`Record<string, V>`"))
    );
}

#[test]
fn a_static_member_read_by_a_dynamic_key_keeps_its_member_hints() {
    // TS2576 at an element access by a key of no literal is the static
    // member's, not TS7053's list of keys.
    let source = "class K { static s = 1; m() { return 0; } }\nconst k = \"s\";\ndeclare const c: K;\nconst v = c[k];\n";
    let helps = one(source, "TS2576");
    assert!(
        !helps.iter().any(|help| help.contains("no index signature")),
        "{helps:?}"
    );
    assert!(
        !helps.iter().any(|help| help.starts_with("[candidates]")),
        "{helps:?}"
    );
}

#[test]
fn a_dynamic_key_of_a_receiver_only_the_checker_names_gets_no_members() {
    // `Function` is STC0027's: it has no members to offer.
    let source = "declare const f: Function;\ndeclare const k: string;\nconst r = f[k];\n";
    let all = hints(source, "TS7053");
    assert!(all.iter().all(|helps| is_advice(helps, 7053)), "{all:?}");
}

#[test]
fn a_literal_key_of_ts7053_keeps_the_member_hints() {
    let source = "const point = { x: 1, y: 2 };\nconst z = point[\"z\"];\n";
    let helps = one(source, "TS7053");
    assert!(
        helps.contains(&"[candidates] members: x, y".to_string()),
        "{helps:?}"
    );
}

// --- Definite assignment (TS2454, TS2564) -------------------------------

#[test]
fn a_variable_read_before_it_is_assigned_gets_a_value_and_undefined_at_its_declaration() {
    let source = "let total: number;\nconsole.log(total);\n";
    let found = diagnostic(source, "TS2454");
    assert_eq!(
        shown(&found),
        [
            "[note] assign `total` on every path before reading it, or declare it with `| undefined`",
            "[rewrite] give it the initial value `0`: ` = 0`",
            "[rewrite] declare it with `| undefined`: each read of `total` then handles `undefined`: ` | undefined`",
        ]
    );
    assert_eq!(
        applied(source, "TS2454"),
        [
            "let total: number = 0;\nconsole.log(total);\n",
            "let total: number | undefined;\nconsole.log(total);\n",
        ]
    );
    for rewritten in applied(source, "TS2454") {
        assert!(codes(&rewritten).is_empty(), "{rewritten}");
    }
    assert_eq!(found.related.len(), 1);
    assert_eq!(
        found.related[0].message,
        "`total` is declared here, with no value"
    );
    assert_eq!(
        &source[found.related[0].span.start as usize..found.related[0].span.end as usize],
        "total"
    );
}

#[test]
fn an_initial_value_is_the_runtimes_for_the_declared_type() {
    for (declared, value) in [
        ("number", "` = 0`"),
        ("string", "` = \"\"`"),
        ("boolean", "` = false`"),
        ("bigint", "` = 0n`"),
        ("string | number", "` = 0`"),
        ("string | boolean", "` = \"\"`"),
        ("5", "` = value`"),
        ("number[]", "` = value`"),
        // An enum takes no number in `submilli` mode, `0` not even by a
        // member of 0 (row `nominal-enums`, D-906).
        ("E", "` = value`"),
        ("E.A", "` = value`"),
        ("Z", "` = value`"),
        ("\"\" | \"a\"", "` = \"\"`"),
        ("true", "` = value`"),
    ] {
        let source = format!(
            "enum E {{ A = 1, B = 2 }}\nenum Z {{ O, P }}\nlet v: {declared};\nconsole.log(v);\n"
        );
        let helps = one(&source, "TS2454");
        assert!(helps[1].ends_with(value), "{declared}: {helps:?}");
        if value != "` = value`" {
            // The value compiles.
            assert!(
                codes(&applied(&source, "TS2454")[0]).is_empty(),
                "{declared}"
            );
        }
        if value == "` = value`" {
            assert_eq!(
                helps[1],
                "[rewrite] give it an initial value (replace `value` with it): ` = value`"
            );
        }
    }
}

#[test]
fn an_exported_variable_is_hinted_at_its_declaration() {
    let source = "export let ex: string;\nconsole.log(ex);\n";
    let found = diagnostic(source, "TS2454");
    assert_eq!(
        applied_to(source, &found),
        [
            "export let ex: string = \"\";\nconsole.log(ex);\n",
            "export let ex: string | undefined;\nconsole.log(ex);\n",
        ]
    );
    assert_eq!(found.related.len(), 1);
}

#[test]
fn a_const_read_before_its_value_gets_only_an_initial_value() {
    let source = "const c1: number;\nconsole.log(c1);\n";
    let found = diagnostic(source, "TS2454");
    assert_eq!(
        shown(&found),
        [
            "[note] give `c1` its value where it is declared: a `const` is assigned nowhere else",
            "[rewrite] give it the initial value `0`: ` = 0`",
        ]
    );
    assert!(codes(&applied_to(source, &found)[0]).is_empty());
    // A `const` of a pattern: the same words, no declaration to rewrite.
    let pattern = "const [a]: [number];\nconsole.log(a);\n";
    assert_eq!(
        one(pattern, "TS2454"),
        ["[note] give `a` its value where it is declared: a `const` is assigned nowhere else"]
    );
}

#[test]
fn a_variable_of_a_pattern_or_an_initializer_gets_the_words_only() {
    // A pattern's variable has no declaration to rewrite (and TS1182
    // reports the pattern), a `var` with a value is read before it.
    for source in [
        "let [a]: [number];\nconsole.log(a);\n",
        "function h() { console.log(y); var y: number = 1; }\n",
    ] {
        let found = diagnostic(source, "TS2454");
        assert_eq!(found.help.len(), 1, "{source}: {:?}", shown(&found));
        assert!(shown(&found)[0].starts_with("[note] assign `"), "{source}");
        assert!(found.related.is_empty(), "{source}");
    }
}

#[test]
fn a_function_constructor_or_conditional_type_gets_no_undefined_after_it() {
    // `| undefined` after them would be their own result's.
    for declared in ["() => void", "new () => object", "T extends string ? 1 : 2"] {
        let source = format!("function f<T>() {{\n  let v: {declared};\n  console.log(v);\n}}\n");
        let helps = one(&source, "TS2454");
        assert_eq!(helps.len(), 2, "{declared}: {helps:?}");
        assert!(
            !helps.iter().any(|help| help.contains("| undefined`:")),
            "{declared}"
        );
    }
    // A type operator binds tighter than `|`.
    let source = "let v: keyof { x: 1 };\nconsole.log(v);\n";
    assert!(
        applied(source, "TS2454")
            .contains(&"let v: keyof { x: 1 } | undefined;\nconsole.log(v);\n".to_string())
    );
}

#[test]
fn a_shorthand_property_and_a_for_heads_variable_are_hinted_at_their_declaration() {
    let short = "let sh: number;\nconst o = { sh };\n";
    assert_eq!(
        applied(short, "TS2454")[0],
        "let sh: number = 0;\nconst o = { sh };\n"
    );
    let head = "for (let z: number; ; ) { z; break; }\n";
    assert_eq!(
        applied(head, "TS2454")[0],
        "for (let z: number = 0; ; ) { z; break; }\n"
    );
    // A `var` declared again with a value: its first declaration.
    let again = "function h() { var x: number; console.log(x); var x: number = 1; }\n";
    assert_eq!(
        applied(again, "TS2454")[0],
        "function h() { var x: number = 0; console.log(x); var x: number = 1; }\n"
    );
}

#[test]
fn an_uninitialized_property_gets_a_value_and_the_constructors_assignment() {
    let source = "class Broken {\n  count: number;\n  constructor() {}\n}\n";
    assert_eq!(
        one(source, "TS2564"),
        [
            "[rewrite] give it the initial value `0`: ` = 0`",
            "[note] or assign `this.count` on every path through the constructor",
        ]
    );
    assert_eq!(
        applied(source, "TS2564"),
        ["class Broken {\n  count: number = 0;\n  constructor() {}\n}\n"]
    );
    assert!(codes(&applied(source, "TS2564")[0]).is_empty());
}

/// An object type each of whose members a primitive has takes a literal; one
/// of another member takes none, nor one the profile refuses a primitive at
/// (row `primitive-object-view`).
#[test]
fn an_object_type_a_primitive_is_of_gets_a_literal() {
    for (ty, value) in [
        ("{}", "0"),
        ("{ toString(): string }", "0"),
        ("{ length: number }", "value"),
        ("string & {}", "\"\""),
        ("{ size?: number } | string", "\"\""),
        ("{ size: number }", "value"),
        ("number[]", "value"),
    ] {
        let source = format!("class A {{\n  x: {ty};\n  constructor() {{}}\n}}\n");
        assert!(
            one(&source, "TS2564")[0].ends_with(&format!(": ` = {value}`")),
            "{ty}: {:?}",
            one(&source, "TS2564")
        );
    }
}

#[test]
fn a_class_of_no_constructor_body_is_told_to_assign_in_a_constructor() {
    for source in [
        "class Q { a: number; }\n",
        "class Q { a: number; constructor(); }\n",
        "const Q = class { a: number; };\n",
        "class B { }\nclass Q extends B { a: number; }\n",
    ] {
        let found = hints(source, "TS2564");
        assert_eq!(found.len(), 1, "{source}");
        assert_eq!(
            found[0][1], "[note] or assign `this.a` in a constructor",
            "{source}"
        );
    }
}

#[test]
fn an_uninitialized_propertys_target_is_written_as_the_class_names_it() {
    let source = "class P {\n  #priv: number;\n  [\"comp\"]: string;\n  constructor() {}\n}\n";
    let found = hints(source, "TS2564");
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0][1],
        "[note] or assign `this.#priv` on every path through the constructor"
    );
    assert_eq!(
        found[1][1],
        "[note] or assign `this[\"comp\"]` on every path through the constructor"
    );
    // A computed name too long to quote is "it".
    let key = "k".repeat(60);
    let long = format!("class P {{\n  [\"{key}\"]: number;\n  constructor() {{}}\n}}\n");
    assert_eq!(
        one(&long, "TS2564")[1],
        "[note] or assign it on every path through the constructor"
    );
}

#[test]
fn a_property_the_pin_holds_initialized_has_no_ts2564() {
    // The sides `uninitialized` leaves out: an initializer, `?`, `!`, no
    // type (`any`), `abstract`, `declare`, a string or numeric name.
    let source = "class P {\n  a: number = 1;\n  b?: number;\n  c!: number;\n  d;\n  \"e-f\": number;\n  0: number;\n}\nabstract class S { abstract a: number; }\ndeclare class R { a: number; }\n";
    assert!(
        !codes(source).contains(&"TS2564".to_string()),
        "{:?}",
        codes(source)
    );
}

// --- Casts (TS2352) ------------------------------------------------------

#[test]
fn a_cast_of_no_overlap_is_cast_through_unknown() {
    let note =
        "[note] re-check the target type: a value of a type is usually used as it is, with no cast";
    let rewrite = "[rewrite] for a deliberate reinterpretation, cast through `unknown` (checked: a `TypeError` at run time where the value is not of the target type)";
    for (source, rewritten) in [
        (
            "const s: string = \"hi\";\nconst n: number = s as number;\n",
            "const s: string = \"hi\";\nconst n: number = s as unknown as number;\n",
        ),
        (
            "const n = <number>\"abc\";\n",
            "const n = <number><unknown>\"abc\";\n",
        ),
        // `as` binds looser than `+`: the operand is the sum.
        (
            "const a = 1, b = 2;\nconst s = a + b as string;\n",
            "const a = 1, b = 2;\nconst s = a + b as unknown as string;\n",
        ),
    ] {
        let helps = one(source, "TS2352");
        assert_eq!(helps[0], note);
        assert!(helps[1].starts_with(rewrite), "{helps:?}");
        assert_eq!(applied(source, "TS2352"), [rewritten]);
        assert!(codes(rewritten).is_empty(), "{rewritten}");
    }
}

#[test]
fn a_cast_a_relation_hook_rejects_gets_its_rows_repair_not_unknown() {
    // Row `cast-call-missing-argument` (O-172, D-907): its note, no cast
    // through `unknown`, which steers around the row.
    let source = "function n(x: number): number {\n  return x;\n}\nexport const f = n as (...x: number[]) => number;\n";
    let found = diagnostic(source, "TS2352");
    assert_eq!(found.rule.as_deref(), Some("cast-call-missing-argument"));
    assert_eq!(
        shown(&found),
        [
            "[note] pass every argument the function requires: cast to a function type whose parameters it requires too, or call the function where it is named"
        ]
    );
    // Row `cast-call-absent-argument` (O-189, D-935): the same note.
    let source =
        "function n(x: number): number {\n  return x;\n}\nexport const f = n as () => number;\n";
    let found = diagnostic(source, "TS2352");
    assert_eq!(found.rule.as_deref(), Some("cast-call-absent-argument"));
    assert_eq!(
        shown(&found),
        [
            "[note] pass every argument the function requires: cast to a function type whose parameters it requires too, or call the function where it is named"
        ]
    );
    // Row `relation-depth` (O-121): neither that note nor `unknown`.
    let mut deep = String::new();
    for level in 0..150 {
        if level == 0 {
            deep.push_str("interface A0 { a: number }\ninterface B0 { a: number }\n");
        } else {
            let below = level - 1;
            deep.push_str(&format!(
                "interface A{level} {{ a: A{below} }}\ninterface B{level} {{ a: B{below} }}\n"
            ));
        }
    }
    deep.push_str("export function f(x: A149): B149 {\n  return x as B149;\n}\n");
    let found = diagnostic(&deep, "TS2352");
    assert_eq!(found.rule.as_deref(), Some("relation-depth"));
    assert_eq!(
        shown(&found),
        [
            "[note] the types nest deeper than 100 levels, past which TypeScript does not compare them: name a level with an interface, or nest less"
        ]
    );
}

// --- Bounds ---------------------------------------------------------------

/// Whether `elapsed` is within three times the check's own `control`
/// time and 300 ms, so that the machine's load scales both.
fn within(elapsed: std::time::Duration, control: std::time::Duration) -> bool {
    elapsed
        < control
            .saturating_mul(3)
            .saturating_add(std::time::Duration::from_millis(300))
}

#[test]
fn many_checks_are_hinted_in_bounded_time() {
    // 3,000 of each: properties of one class (its constructor looked up
    // once), reads before assignment, reads past a tuple's end, dynamic
    // keys and casts. Against the check alone (the same program, no
    // hint); the budget holds every family's last one.
    let fields: String = (0..3000).map(|i| format!("f{i}: number;\n")).collect();
    let reads: String = (0..3000)
        .map(|i| {
            format!(
                "let v{i}: number;\nconsole.log(v{i});\nt[5];\nlimits[k];\nconst c{i} = \"s\" as number;\n"
            )
        })
        .collect();
    let program = format!(
        "class Wide {{\n{fields}constructor() {{}}\n}}\nconst t: [number] = [1];\nconst limits = {{ low: 1, high: 9 }};\ndeclare const k: string;\nfunction f() {{\n{reads}}}\n"
    );
    let started = std::time::Instant::now();
    assert_eq!(checked_alone(&program), 15_000);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let fields = checked_hints(&program, "TS2564");
    let elapsed = started.elapsed();
    assert_eq!(fields.len(), 3000);
    assert!(!fields[2999].is_empty());
    assert!(
        within(elapsed, control),
        "{elapsed:?} against the check's {control:?}"
    );
    for code in ["TS2454", "TS2493", "TS7053", "TS2352"] {
        let all = checked_hints(&program, code);
        assert_eq!(all.len(), 3000, "{code}");
        assert!(!all[2999].is_empty(), "{code}");
    }
}

#[test]
fn many_dynamic_keys_of_a_wide_object_spend_the_budget_in_bounded_time() {
    // 3,000 dynamic keys of an object of 3,000 keys: each reads its keys
    // (the member family's priced read), so the budget runs out before
    // the last, which gets none. Against the check alone.
    let keys: String = (0..3000).map(|i| format!("k{i}: {i}, ")).collect();
    let reads: String = (0..3000).map(|_| "big[k];\n").collect();
    let program = format!("const big = {{ {keys}}};\ndeclare const k: string;\n{reads}");
    let started = std::time::Instant::now();
    assert_eq!(checked_alone(&program), 3000);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let all = checked_hints(&program, "TS7053");
    let elapsed = started.elapsed();
    assert_eq!(all.len(), 3000);
    assert!(!all[0].is_empty());
    assert!(all[2999].is_empty(), "{:?}", all[2999]);
    assert!(
        within(elapsed, control),
        "{elapsed:?} against the check's {control:?}"
    );
}

// --- The golden ------------------------------------------------------------

/// One program per code of the families, and the golden of its
/// diagnostics' structured help (`hints-checks.txt`).
const GOLDEN_PROGRAMS: [(&str, &str); 7] = [
    (
        "TS2493",
        "const pair: [number, string] = [1, \"a\"];\nconst third = pair[2];\nconst [x, y, z] = pair;\n",
    ),
    (
        "TS2514",
        "const pair: [number, string] = [1, \"a\"];\nconst last = pair[-1];\n",
    ),
    (
        "TS7015",
        "const xs: number[] = [1];\ndeclare const key: string;\nconst v = xs[key];\n",
    ),
    ("TS2454", "let total: number;\nconsole.log(total);\n"),
    (
        "TS2564",
        "class Counter {\n  count: number;\n  constructor() {}\n}\n",
    ),
    (
        "TS2352",
        "const s: string = \"hi\";\nconst n = s as number;\n",
    ),
    (
        "TS7053",
        "const limits = { low: 1, high: 9 };\ndeclare const name: string;\nconst limit = limits[name];\n",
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
fn each_bounds_index_definite_and_cast_code_has_its_golden() {
    // Every listed code, in order, then a dynamic key's TS7053 (the
    // member family's code), and each program reports its code with help.
    let listed: Vec<String> = super::BOUNDS_CODES
        .iter()
        .chain(std::iter::once(&super::INDEX_TYPE_CODE))
        .chain(&super::DEFINITE_CODES)
        .chain(std::iter::once(&super::CAST_CODE))
        .map(|code| format!("TS{code}"))
        .chain(std::iter::once("TS7053".to_string()))
        .collect();
    let golden: Vec<&str> = GOLDEN_PROGRAMS.iter().map(|(code, _)| *code).collect();
    assert_eq!(golden, listed);
    for (code, source) in GOLDEN_PROGRAMS {
        let all = hints(source, code);
        assert!(!all.is_empty(), "{code}");
        assert!(all.iter().all(|helps| !helps.is_empty()), "{code}: no help");
    }
    let text = golden_text();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/goldens/hints-checks.txt"
    );
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(path, &text).unwrap();
        return;
    }
    assert_eq!(text, std::fs::read_to_string(path).unwrap());
}

#[test]
fn a_read_past_a_tuples_end_at_a_place_the_profile_rejects_gets_the_at_in_words() {
    // `number | undefined` at `E | undefined` holds in the pin's relation;
    // row `nominal-enums` rejects it (D-906): no rewrite to `.at`.
    let source =
        "enum E { A = 1 }\nconst t: [number, number] = [1, 2];\nconst e: E | undefined = t[5];\n";
    assert_eq!(
        hints(source, "TS2493"),
        [[
            "[note] a read with `.at(5)` is of type `number | undefined` (it gives `undefined` past the tuple's end), which the use here must take"
        ]]
    );
}

// --- A returned value of another class (row `nominal-classes`) -----------

/// Where a function's returns are of a class and of an object, the error is at
/// the object, and the type of both is declared.
#[test]
fn a_returned_value_that_is_not_of_the_class_has_its_type_declared() {
    let class = "class K { x = 1; }\nconst c = \"a\".length;\n";
    let label = "declare the function's return type";
    for function in [
        "function f() { if (c > 0) { return new K(); } return { x: 1 }; }\nf();\n",
        "f();\nfunction f() { if (c > 0) { return new K(); } return ({ x: 1 }); }\n",
        "const f = () => { if (c > 0) { return new K(); } return { x: 1 }; };\nf();\n",
        // A callback, whose place takes what it returns.
        "[1].map((n) => { if (n > 0) { return new K(); } return { x: 1 }; });\n",
    ] {
        let source = format!("{class}{function}");
        let helps = one(&source, "TS2322");
        let expected = format!("[rewrite] {label}: `: K | {{ x: number; }}`");
        assert!(helps.contains(&expected), "{source}: {helps:?}");
        for rewritten in applied(&source, "TS2322") {
            assert!(codes(&rewritten).is_empty(), "{rewritten}");
        }
    }
    // One written away from its `return`, which the note then quotes.
    for (function, returned, own) in [
        (
            "f();\nfunction f() { const o = { x: 1 }; if (c > 0) { return new K(); } return o; }\n",
            "o",
            "{ x: number; }",
        ),
        (
            "f();\nfunction f() { const g = () => { return { x: 1 }; }; if (c > 0) { return new K(); } return g(); }\n",
            "g()",
            "{ x: number; }",
        ),
        (
            "f();\nfunction f() { if (c > 0) { return new K(); } return { x: 1 } satisfies { x: number }; }\n",
            "{ x: 1 } satisfies { x: number }",
            "{ x: number; }",
        ),
        (
            "f();\nfunction f() { if (c > 0) { return new K(); } return c > 1 ? { x: 1 } : null; }\n",
            "c > 1 ? { x: 1 } : null",
            "null | { x: number; } | null",
        ),
    ] {
        let source = format!("{class}{function}");
        let helps = one(&source, "TS2322");
        let expected = format!("[rewrite] {label}: `: K | {own}`");
        assert!(helps.contains(&expected), "{source}: {helps:?}");
        let quoted = format!("[note] the value is the function's `return {returned}`: ");
        assert!(
            helps.iter().any(|help| help.starts_with(&quoted)),
            "{source}: {helps:?}"
        );
        assert!(
            helps.iter().all(|help| !help.contains("the conditional")),
            "{source}: {helps:?}"
        );
        for rewritten in applied(&source, "TS2322") {
            assert!(codes(&rewritten).is_empty(), "{rewritten}");
        }
    }
    // One whose place states the class.
    for function in [
        "const f: () => K = () => { if (c > 0) { return new K(); } return { x: 1 }; };\nf();\n",
        "const o: { f(): K } = { f() { if (c > 0) { return new K(); } return { x: 1 }; } };\no.f();\n",
    ] {
        let source = format!("{class}{function}");
        let helps = one(&source, "TS2322");
        assert!(
            helps.iter().all(|help| !help.contains(label)),
            "{source}: {helps:?}"
        );
    }
}

/// The parameters' text is not read again without end for each `return`.
#[test]
fn the_returns_of_one_function_are_repaired_in_bounded_time() {
    let comment = format!("/*{}*/", " ".repeat(1_000_000));
    let returns: String = (0..4000)
        .map(|at| format!("if (c > {at}) {{ return {{ x: 1 }}; }}\n"))
        .collect();
    let source = format!(
        "class K {{ x = 1; }}\nconst c = \"a\".length;\nfunction f({comment}) {{\n{returns}return new K(); }}\nf();\n"
    );
    // Each literal written away from its `return`, whose function is searched.
    let locals: String = (0..2000)
        .map(|at| format!("const o{at} = {{ x: {at} }}; if (c > {at}) {{ return o{at}; }}\n"))
        .collect();
    let away = format!(
        "class K {{ x = 1; }}\nconst c = \"a\".length;\nfunction f() {{\n{locals}return new K(); }}\nf();\n"
    );
    let start = Instant::now();
    assert!(!codes(&source).is_empty());
    assert!(!codes(&away).is_empty());
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "{:?}",
        start.elapsed()
    );
}

// --- Arrays made and filled (row `filled-array-element`) ----------------

/// What the rewrite of a `new Array(n)` of no type argument says.
const NO_ELEMENT_TYPE: &str = "`new Array(n).fill(v)` with no type argument is an array of the type of `v`; write the type of its elements";

/// Checks that the one error of `code` in `source`, and in that with its
/// arrays made by calls (row `filled-array-call`), has the rewrite to the
/// type argument `argument`, once, and that no error is left with it nor with
/// another rewrite the error has (a row's copy).
#[track_caller]
fn is_given(source: &str, code: &str, argument: &str) {
    let rewrite = format!("{NO_ELEMENT_TYPE}: `<{argument}>`");
    for (source, label, rewrite) in [
        (called(source), called(NO_ELEMENT_TYPE), called(&rewrite)),
        (source.to_owned(), NO_ELEMENT_TYPE.to_owned(), rewrite),
    ] {
        let helps = one(&source, code);
        let expected = format!("[rewrite] {rewrite}");
        assert!(helps.contains(&expected), "{source}: {helps:?}");
        let given = helps.iter().filter(|help| help.contains(&label));
        assert_eq!(given.count(), 1, "{source}: {helps:?}");
        for rewritten in applied(&source, code) {
            assert!(codes(&rewritten).is_empty(), "{rewritten}");
        }
    }
}

#[test]
fn a_store_of_another_type_in_a_filled_array_gives_it_both_types() {
    for (source, code, argument) in [
        (
            "const a = new Array(3).fill(null);\na[0] = 1;\n",
            "TS2322",
            "number | null",
        ),
        (
            "const a = new Array(3).fill(undefined);\na[0] = (\"x\");\n",
            "TS2322",
            "string | undefined",
        ),
        (
            "const a = new Array(3).fill(0);\na[0] = \"x\";\n",
            "TS2322",
            "string | number",
        ),
        (
            "type V = { v: number };\nconst v: V = { v: 1 };\nlet a = new (Array)(3)[\"fill\"](null);\na[1] = v;\n",
            "TS2322",
            "V | null",
        ),
        (
            "enum E { A, B }\nconst a = new Array(3).fill(null);\na[1] = E.A;\n",
            "TS2322",
            "E | null",
        ),
        // By a method.
        (
            "const a = new Array(3).fill(null);\na.push(1);\n",
            "TS2345",
            "number | null",
        ),
        (
            "const a = new Array(3).fill(0);\na.unshift(1, \"x\");\n",
            "TS2345",
            "string | number",
        ),
        (
            "const a = new Array(3).fill(0);\na.fill(null, 1);\n",
            "TS2345",
            "number | null",
        ),
        (
            "const a = new Array(3).fill(0);\na.splice(0, 1, null);\n",
            "TS2345",
            "number | null",
        ),
        // In a field, and in a literal's member.
        (
            "class G {\n  cells = new Array(9).fill(null);\n  play(i: number): void {\n    this.cells[i] = \"X\";\n  }\n}\n",
            "TS2322",
            "string | null",
        ),
        (
            "const g = { cells: new Array(9).fill(null) };\ng.cells[0] = \"X\";\n",
            "TS2322",
            "string | null",
        ),
        // In a grid: its rows' elements, or a row.
        (
            "const g = new Array(3).fill(new Array(2).fill(0));\ng[0]![1] = null;\n",
            "TS2322",
            "(number | null)[]>(3).fill(new Array<number | null",
        ),
        (
            "const row: (number | null)[] = [null];\nconst g = new Array(3).fill((new Array(2).fill(0)));\ng[0] = row;\n",
            "TS2322",
            "(number | null)[]>(3).fill((new Array<number | null",
        ),
        (
            "const g = Array.from({ length: 2 }, () => new Array(2).fill(null));\ng[0]![1] = 1;\n",
            "TS2322",
            "number | null",
        ),
        // In the value itself.
        (
            "const g = new Array(3).fill([]);\ng[0]!.push(1);\n",
            "TS2345",
            "number[]",
        ),
    ] {
        is_given(source, code, argument);
    }
}

#[test]
fn a_filled_array_is_given_the_element_type_of_its_place() {
    for (source, code, argument) in [
        (
            "const xs: (\"a\" | \"b\")[] = new Array(3).fill(\"a\");\n",
            "TS2322",
            "\"a\" | \"b\"",
        ),
        (
            "function f(xs: readonly (\"a\" | \"b\")[] | null): void {}\nf(new Array(3).fill(\"a\"));\n",
            "TS2345",
            "\"a\" | \"b\"",
        ),
        (
            "function f(): { k: \"a\" }[] {\n  return new Array(3).fill({ k: \"a\" });\n}\n",
            "TS2322",
            "{ k: \"a\"; }",
        ),
        // A variable that holds it, an element of it, and a spread.
        (
            "const a = new Array(3).fill(0);\nconst xs: (number | string)[] = a;\na.length;\n",
            "TS2322",
            "string | number",
        ),
        (
            "const x0 = new Array(3).fill(\"a\");\nconst x1 = x0;\nconst x2 = x1;\nconst xs: \"a\"[] = x2;\n",
            "TS2322",
            "\"a\"",
        ),
        (
            "const a = new Array(3).fill(\"a\");\nconst x: \"a\" | \"b\" = a[0]!;\n",
            "TS2322",
            "\"a\" | \"b\"",
        ),
        (
            "function f(...xs: (\"a\" | \"b\")[]): void {}\nconst a = new Array(3).fill(\"a\");\nf(...a);\n",
            "TS2345",
            "\"a\" | \"b\"",
        ),
        // A value whose type is the place's.
        (
            "const xs: [number, string][] = new Array(3).fill([0, \"a\"]);\n",
            "TS2322",
            "[number, string]",
        ),
        // The rows of a grid.
        (
            "const g: \"a\"[][] = new Array(3).fill(new Array(2).fill(\"a\"));\n",
            "TS2322",
            "\"a\"[]>(3).fill(new Array<\"a\"",
        ),
    ] {
        is_given(source, code, argument);
    }
}

/// An array whose value depends on the array itself is an `unknown[]`, whose
/// repair is the type argument too.
#[test]
fn an_array_filled_with_a_value_that_depends_on_it_is_given_the_type_of_its_place() {
    let label = "nothing tells the type of an array filled with a value that depends on the array itself; write the type of its elements";
    let looped = |uses: &str| {
        format!(
            "function f(): void {{\n  let x: number | string = 0;\n  for (let i = 0; i < 3; i++) {{\n    const a = new Array(2).fill(x);\n    {uses}\n    x = typeof a[0] === \"number\" ? \"s\" : 1;\n  }}\n}}\n"
        )
    };
    for source in [
        looped("const xs: (number | string)[] = a;"),
        looped("const y: number | string = a[1];"),
    ] {
        for source in [called(&source), source] {
            let helps = one(&source, "TS2322");
            let expected = format!("[rewrite] {label}: `<string | number>`");
            assert!(helps.contains(&expected), "{source}: {helps:?}");
            for rewritten in applied(&source, "TS2322") {
                assert!(codes(&rewritten).is_empty(), "{rewritten}");
            }
        }
    }
    // One that a function's own call fills.
    let source = "function f(n: number) { if (n > 2) return new Array(1).fill(0); const p = new Array(2).fill(f(n + 1)); const q: number[][] = p; return p; }\n";
    for (source, form) in [
        (called(source), "Array<T>(n).fill(v)"),
        (source.to_owned(), "new Array<T>(n).fill(v)"),
    ] {
        let helps = one(&source, "TS2322");
        let expected =
            format!("[note] {label}, with each type that is stored there later: `{form}`");
        assert!(helps.contains(&expected), "{source}: {helps:?}");
    }
}

/// The repair of a grid is that of its outer array, whichever way each of the
/// two is made.
#[test]
fn a_filled_array_of_arrays_made_the_other_way_is_given_both_types() {
    for (source, label, argument) in [
        (
            "const g: \"a\"[][] = Array(3).fill(new Array(2).fill(\"a\"));\n",
            called(NO_ELEMENT_TYPE),
            "\"a\"[]>(3).fill(new Array<\"a\"",
        ),
        (
            "const g: \"a\"[][] = new Array(3).fill(Array(2).fill(\"a\"));\n",
            NO_ELEMENT_TYPE.to_owned(),
            "\"a\"[]>(3).fill(Array<\"a\"",
        ),
    ] {
        let helps = one(source, "TS2322");
        let expected = format!("[rewrite] {label}: `<{argument}>`");
        assert!(helps.contains(&expected), "{source}: {helps:?}");
        for rewritten in applied(source, "TS2322") {
            assert!(codes(&rewritten).is_empty(), "{rewritten}");
        }
    }
}

/// One repair takes each value that a call, a literal or an operator stores at
/// once, and an array that another array takes the place of.
#[test]
fn a_filled_array_is_given_the_type_of_all_that_is_stored_there_at_once() {
    for (source, code, argument) in [
        (
            "const a = new Array(3).fill(null);\na.push(1, \"x\");\n",
            "TS2345",
            "string | number | null",
        ),
        (
            "const a = new Array(3).fill(0);\na.splice(0, 1, \"x\", null);\n",
            "TS2345",
            "string | number | null",
        ),
        (
            "const a = new Array(3).fill(null);\na[0] ??= \"x\";\n",
            "TS2322",
            "string | null",
        ),
        (
            "let a = new Array(3).fill(0);\na = a.map((x) => String(x));\n",
            "TS2322",
            "string | number",
        ),
        (
            "class G {\n  cells = new Array(9).fill(null);\n  reset(): void {\n    this.cells = new Array(9).fill(0);\n  }\n}\n",
            "TS2322",
            "number | null",
        ),
        (
            "const a = new Array(3).fill([]);\na[0] = [1];\n",
            "TS2322",
            "number[]",
        ),
        // Of two arrays, one of what either's elements are.
        (
            "const a = new Array(3).fill([0]);\na[0] = [\"x\"].slice();\na[1]!.push(1);\n",
            "TS2322",
            "(string | number)[]",
        ),
        // The array that is stored in, where the value's own tells nothing.
        (
            "const xs = new Array(3).fill(0);\nconst b = new Array(3).fill(null);\nxs[0] = b[0];\nb.length;\n",
            "TS2322",
            "number | null",
        ),
    ] {
        is_given(source, code, argument);
    }
    // Each element of the literal has an error, and each the same repair.
    let source = "let a = new Array(3).fill(null);\na = [1, \"x\"];\n";
    let errors = structured(source);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    for error in &errors {
        let rewritten = applied_to(source, error);
        assert_eq!(rewritten.len(), 1, "{error:#?}");
        assert!(codes(&rewritten[0]).is_empty(), "{}", rewritten[0]);
    }
}

#[test]
fn an_array_filled_with_a_value_that_tells_no_type_is_given_its_repair_in_words() {
    for source in [
        // A value that another place holds at its own type, and an object that
        // takes no write beside the array's own.
        "const a = new Array(3).fill(new Array(2).fill(0));\nconst r = new Array(2).fill(\"\");\na[0] = r;\nr.length;\n",
        "const a = new Array(3).fill([0]);\nconst r = [\"x\"];\na[0] = r;\nr.length;\n",
        "const a = new Array(3).fill({ v: 1, w: null });\nconst o = { v: 1, w: \"s\" };\na[0] = o;\na[1]!.v = 2;\no.v;\n",
        "const xs: number[] = new Array(3).fill(null);\n",
        "const xs: number[] = new Array(3).fill(undefined);\n",
        "function f(v: unknown): void {\n  const xs: number[] = new Array(3).fill(v);\n}\n",
        // A literal that is not of the place's type.
        "const xs: [number, string][] = new Array(3).fill([0]);\n",
        // (An enum takes no number here, row `nominal-enums`.)
        "enum E { A, B }\nconst xs: { e: E }[] = new Array(3).fill({ e: 0 });\n",
        // A value whose type is the place's.
        "const xs: Set<number>[] = new Array(3).fill(new Set());\n",
        // A type whose name is not in scope there, or is another's.
        "const a = new Array(3).fill(null);\nfunction f(): void {\n  class Q { x = 1; }\n  a[0] = new Q();\n}\n",
        "type A = { v: string };\nfunction h(): (A | null)[] {\n  type A = { w: number };\n  const a = new Array(3).fill(null);\n  a[0] = g();\n  return [];\n}\nfunction g(): A {\n  return { v: \"\" };\n}\n",
        // A type that is none to write.
        "const a = new Array(3).fill(null);\na[0] = (x: number) => x;\n",
        "const a = new Array(3).fill(null);\nconst v = [Symbol.iterator] as const;\na[0] = v;\n",
        // One longer than the repair writes.
        "const a = new Array(3).fill(null);\na[0] = { aaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2, cccccccccccccccccccccc: 3 };\n",
    ] {
        let note = format!(
            "[note] {NO_ELEMENT_TYPE}, with each type that is stored there later: `new Array<T>(n).fill(v)`"
        );
        for (source, note) in [(called(source), called(&note)), (source.to_owned(), note)] {
            let helps = one(&source, "TS2322");
            assert!(helps.contains(&note), "{source}: {helps:?}");
        }
    }
}

#[test]
fn an_error_of_another_array_or_value_gets_no_type_argument() {
    for (source, code) in [
        // One that has its type, by an argument or a cast, or is written.
        (
            "const a = new Array<null>(3).fill(null);\na[0] = 1;\n",
            "TS2322",
        ),
        (
            "const a = new (Array<null>)(3).fill(null);\na[0] = 1;\n",
            "TS2322",
        ),
        (
            "const a = (new Array(3) as null[]).fill(null);\na[0] = 1;\n",
            "TS2322",
        ),
        (
            "const a: null[] = new Array(3).fill(null);\na[0] = 1;\n",
            "TS2322",
        ),
        (
            "class G {\n  cells: null[] = new Array(9).fill(null);\n  play(): void {\n    this.cells[0] = 1;\n  }\n}\n",
            "TS2322",
        ),
        // A place that takes no such value: its error stays.
        ("const xs: string[] = new Array(3).fill(0);\n", "TS2322"),
        (
            "enum E { A, B }\nconst xs: E[] = new Array(3).fill(1);\n",
            "TS2322",
        ),
        (
            "const t: [number, number] = new Array(2).fill(0);\n",
            "TS2322",
        ),
        (
            "const a = new Array(3).fill(0);\nconst s: string = a[0]!;\n",
            "TS2322",
        ),
        (
            "function f(s: string): void {}\nconst a = new Array(3).fill(0);\nf(a);\n",
            "TS2345",
        ),
        // A value that another place holds at a narrower type (O-21).
        (
            "type V = { v: string | null };\nconst o = { v: \"a\" };\nconst vs: V[] = new Array(3).fill(o);\no.v;\n",
            "TS2322",
        ),
        (
            "const row = [0];\nconst g = new Array(3).fill(row);\ng[0]!.push(\"x\");\n",
            "TS2345",
        ),
        // A member and an argument that are no element.
        (
            "const a = new Array(3).fill(null);\na.length = \"x\";\n",
            "TS2322",
        ),
        (
            "const a = new Array(3).fill(null);\na.fill(null, \"x\");\n",
            "TS2345",
        ),
        (
            "const a = new Array(3).fill(null);\na.splice(\"x\");\n",
            "TS2345",
        ),
        (
            "const o = { push(n: null): void {} };\no.push(1);\n",
            "TS2345",
        ),
        // One more name away than the repair follows.
        (
            "const x0 = new Array(3).fill(null);\nconst x1 = x0;\nconst x2 = x1;\nconst x3 = x2;\nconst x4 = x3;\nconst x5 = x4;\nconst x6 = x5;\nconst x7 = x6;\nx7[0] = 1;\n",
            "TS2322",
        ),
        // The element form, and a call whose value is no such array.
        (
            "const xs: number[] = new Array(\"a\").fill(\"b\");\n",
            "TS2322",
        ),
        (
            "function n(f: () => number[]): number[][] { return []; }\nconst s = n(() => new Array(3).fill(0));\ns[0]![0] = \"x\";\n",
            "TS2322",
        ),
    ] {
        for source in [called(source), source.to_owned()] {
            let helps = one(&source, code);
            assert!(
                helps.iter().all(|help| !help.contains("Array(n)")),
                "{source}: {helps:?}"
            );
        }
    }
}

/// A type of four levels, each of 30 members of the one before, is not read
/// at each path; nor is a chain of arrays one in another.
#[test]
fn the_type_of_a_filled_value_is_read_in_bounded_time() {
    let mut source = "const l0 = { v: 1 };\n".to_owned();
    for level in 1..4 {
        let members: Vec<String> = (0..30)
            .map(|member| format!("m{member}: l{}", level - 1))
            .collect();
        writeln!(source, "const l{level} = {{ {} }};", members.join(", ")).unwrap();
    }
    source.push_str("const a = new Array(3).fill(l3);\na[0] = null;\n");
    let start = Instant::now();
    assert_eq!(
        one(&source, "TS2322")
            .iter()
            .filter(|help| help.contains(NO_ELEMENT_TYPE))
            .count(),
        1
    );
    let chain = format!(
        "const g = {}0{};\ng[0] = null;\n",
        "new Array(2).fill(".repeat(200),
        ")".repeat(200)
    );
    assert!(one(&chain, "TS2322").len() <= 1);
    // (An error at each element of a literal reads a bounded part of it.)
    let wide = format!(
        "let a = new Array(3).fill(null);\na = [{}];\n",
        "1, ".repeat(5000)
    );
    assert!(!codes(&wide).is_empty());
    assert!(
        start.elapsed() < crate::time_limits::time_limit(Duration::from_secs(5)),
        "{:?}",
        start.elapsed()
    );
}

// --- Members that `Object.values` and `Object.entries` list as `undefined`

/// An object with an optional member, and a use of it in a function.
fn with_an_option(body: &str) -> String {
    format!(
        "type O = {{ a?: number; b: number }};\nfunction f(o: O): {body}\nconsole.log(f({{ b: 1 }}));\n"
    )
}

/// The rewrites of an error that leave the optional member out.
fn leaving_out(source: &str, code: &str) -> Vec<String> {
    let mut diagnostic = diagnostic(source, code);
    diagnostic.help.retain(|help| {
        matches!(help, Help::Rewrite { label, .. } if label.contains("row `optional-member-values`"))
    });
    applied_to(source, &diagnostic)
}

#[test]
fn an_error_of_a_listed_option_is_repaired_at_the_call() {
    const VALUES: &str = "Object.values(o)";
    const KEPT: &str = "Object.values(o).filter((v) => v !== undefined)";
    const ENTRIES: &str = "Object.entries(o)";
    const PAIRS: &str =
        "Object.entries(o).filter((e): e is [string, number] => e[1] !== undefined)";
    for (body, code, call, repaired) in [
        // A callback's parameter, and a value read at once.
        (
            "number { return Object.values(o).reduce((t, n) => t + n, 0); }",
            "TS18048",
            VALUES,
            KEPT,
        ),
        (
            "string[] { return Object.values(o).slice().map((n) => n.toFixed(1)); }",
            "TS18048",
            VALUES,
            KEPT,
        ),
        (
            "string { return Object.values(o)[0].toFixed(1); }",
            "TS2532",
            VALUES,
            KEPT,
        ),
        // A name, a loop's variable, a pattern, a spread.
        (
            "number[] { const vs = Object.values(o); return vs; }",
            "TS2322",
            VALUES,
            KEPT,
        ),
        (
            "number { let t = 0; for (const v of Object.values(o)) { t += v; } return t; }",
            "TS18048",
            VALUES,
            KEPT,
        ),
        (
            "number { const [first] = Object.values(o); return first * 2; }",
            "TS18048",
            VALUES,
            KEPT,
        ),
        (
            "number { return Math.max(...Object.values(o)); }",
            "TS2345",
            VALUES,
            KEPT,
        ),
        (
            "number[] { return [...Object.values(o)]; }",
            "TS2322",
            VALUES,
            KEPT,
        ),
        // With its type argument written.
        (
            "number[] { return Object.values<number>(o); }",
            "TS2345",
            "Object.values<number>(o)",
            "Object.values<number | undefined>(o).filter((v) => v !== undefined)",
        ),
        (
            "(number | string)[] { return Object.values<number | string>(o); }",
            "TS2345",
            "Object.values<number | string>(o)",
            "Object.values<number | string | undefined>(o).filter((v) => v !== undefined)",
        ),
        (
            "[string, number][] { return Object.entries<number>(o); }",
            "TS2345",
            "Object.entries<number>(o)",
            "Object.entries<number | undefined>(o).filter((e): e is [string, number] => e[1] !== undefined)",
        ),
        // Pairs.
        (
            "[string, number][] { return Object.entries(o); }",
            "TS2322",
            ENTRIES,
            PAIRS,
        ),
        (
            "number { let t = 0; for (const [, v] of Object.entries(o)) { t += v; } return t; }",
            "TS18048",
            ENTRIES,
            PAIRS,
        ),
        (
            "string[] { return Object.entries(o).map((e) => e[1].toFixed(1)); }",
            "TS2532",
            ENTRIES,
            PAIRS,
        ),
        (
            "Record<string, number> { return Object.fromEntries(Object.entries(o)); }",
            "TS2322",
            ENTRIES,
            PAIRS,
        ),
        // A test of a part of the pair, which narrows nothing, is made one that does.
        (
            "string[] { return Object.entries(o).filter(([, v]) => v !== undefined).map(([k, v]) => k + v.toFixed(1)); }",
            "TS18048",
            "([, v]) => v !== undefined",
            "(e): e is [string, number] => e[1] !== undefined",
        ),
        (
            "number { return Object.entries(o).filter((e) => e[1] !== undefined).map((e) => e[1]).reduce((t, n) => t + n, 0); }",
            "TS18048",
            "(e) => e[1] !== undefined",
            "(e): e is [string, number] => e[1] !== undefined",
        ),
        (
            "number[] { return Object.entries(o).map((e) => e[1]); }",
            "TS2322",
            ENTRIES,
            PAIRS,
        ),
        // A filter of another thing stays as it is written.
        (
            "string[] { const allowed: Record<string, number | undefined> = {}; return Object.entries(o).filter(([k]) => allowed[k] !== undefined).map(([k, v]) => k + v.toFixed(1)); }",
            "TS18048",
            ENTRIES,
            PAIRS,
        ),
        (
            "string[] { const ids: (number | undefined)[] = []; return Object.entries(o).filter(([, v], i) => ids[i] !== undefined).map(([k, v]) => k + v.toFixed(1)); }",
            "TS18048",
            ENTRIES,
            PAIRS,
        ),
    ] {
        let source = with_an_option(body);
        let expected = source.replacen(call, repaired, 1);
        assert_eq!(leaving_out(&source, code), [expected.as_str()], "{source}");
        assert!(
            codes(&expected).is_empty(),
            "{expected}: {:?}",
            codes(&expected)
        );
    }
}

#[test]
fn an_error_of_a_listed_option_of_another_object_is_repaired_at_the_call() {
    for (source, code, call, repaired) in [
        // The members of a listed object, by a pattern.
        (
            "function f(o: { a?: { n: number }; b: { n: number } }): number[] { return Object.values(o).map(({ n }) => n); }\nconsole.log(f);\n",
            "TS2339",
            "Object.values(o)",
            "Object.values(o).filter((v) => v !== undefined)",
        ),
        (
            "type V = { n: number };\nfunction f(o: { a?: V; b: V }): number { let t = 0; for (const [, { n: m }] of Object.entries(o)) { t += m; } return t; }\nconsole.log(f);\n",
            "TS2339",
            "Object.entries(o)",
            "Object.entries(o).filter((e): e is [string, V] => e[1] !== undefined)",
        ),
        // A generic object: a bound that no `undefined` is of.
        (
            "function f<T extends string>(o: { a?: T; b: T }): [string, T][] { return Object.entries(o); }\nconsole.log(f);\n",
            "TS2322",
            "Object.entries(o)",
            "Object.entries(o).filter((e): e is [string, T] => e[1] !== undefined)",
        ),
        // Values that are pairs are values.
        (
            "function f(o: { p?: [string, number]; q: [string, number] }): [string, number][] { return Object.values(o); }\nconsole.log(f);\n",
            "TS2322",
            "Object.values(o)",
            "Object.values(o).filter((v) => v !== undefined)",
        ),
        (
            "function f(o: { p?: [string, number]; q: [string, number] }): [string, number][] { return Object.values<[string, number]>(o); }\nconsole.log(f);\n",
            "TS2345",
            "Object.values<[string, number]>(o)",
            "Object.values<[string, number] | undefined>(o).filter((v) => v !== undefined)",
        ),
    ] {
        let expected = source.replacen(call, repaired, 1);
        assert_eq!(leaving_out(source, code), [expected.as_str()], "{source}");
        assert!(
            codes(&expected).is_empty(),
            "{expected}: {:?}",
            codes(&expected)
        );
    }
    // A `T` that may be `undefined` itself has no predicate: the repair is in words.
    let helps = one(
        "function f<T>(o: { a?: T; b: T }): [string, T][] { return Object.entries(o); }\nconsole.log(f);\n",
        "TS2322",
    );
    assert!(
        helps[0].starts_with("[note] `Object.entries` lists"),
        "{helps:?}"
    );
}

/// Each error tells a bounded part of a member's name, and follows its value a
/// bounded way.
#[test]
fn many_errors_of_listed_options_are_told_in_bounded_room_and_time() {
    let start = Instant::now();
    let name = "n".repeat(50_000);
    let mut source =
        format!("type O = {{ {name}?: number; b: number }};\nfunction f(o: O): void {{\n");
    for _ in 0..2_000 {
        source.push_str("  Object.values(o)[0].toFixed();\n");
    }
    source.push_str("}\nconsole.log(f);\n");
    let told: usize = structured(&source)
        .iter()
        .flat_map(|diagnostic| &diagnostic.help)
        .map(|help| format!("{help:?}").len())
        .sum();
    assert!(told > 0 && told < 4_000_000, "{told}");
    // (A chain longer than the steps that are followed: an element, nine names, the
    // first of them and the call.)
    let mut chain =
        "type O = { a?: number; b: number };\nfunction f(o: O): void {\n  const x0 = Object.values(o);\n"
            .to_owned();
    for name in 1..3_000 {
        writeln!(
            chain,
            "  const x{name} = x{}; x{name}[0].toFixed();",
            name - 1
        )
        .unwrap();
    }
    chain.push_str("}\nconsole.log(f);\n");
    let followed = structured(&chain)
        .iter()
        .filter(|diagnostic| format!("{:?}", diagnostic.help).contains("optional-member-values"))
        .count();
    assert_eq!(followed, 9);
    assert!(
        start.elapsed() < crate::time_limits::time_limit(Duration::from_secs(5)),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn an_error_of_a_listed_option_names_the_member_and_the_value_to_give_it() {
    let source = with_an_option("number[] { return Object.values(o); }");
    assert_eq!(
        one(&source, "TS2322"),
        [
            "[rewrite] `Object.values` lists the `undefined` that a member that may be left out, such as `a`, may hold (row `optional-member-values`); leave it out: `Object.values(o).filter((v) => v !== undefined)`",
            "[note] or give it a value first: `Object.values({ ...o, a: o.a ?? fallback })` (replace `fallback` with the value)"
        ]
    );
    // More than one such member, and an object of a union.
    for object in [
        "{ a?: number; b: number; c?: number }",
        "{ a?: number; b: number } | { c: number }",
    ] {
        let source = format!(
            "function f(o: {object}): number[] {{ return Object.values(o); }}\nconsole.log(f);\n"
        );
        let helps = one(&source, "TS2322");
        assert!(!helps[1].contains("fallback"), "{helps:?}");
        assert!(
            helps[1].contains("a value where the object is made"),
            "{helps:?}"
        );
    }
    // An object that no name reads, and a call too long to write again.
    let source = with_an_option("number[] { return Object.values({ ...o }); }");
    assert!(
        one(&source, "TS2322")
            .contains(&"[note] or give `a` a value where the object is made".to_string())
    );
    let long = "{ ...o, aVeryLongNameOfAMember: 1, anotherVeryLongNameOfAMember: 2 }";
    for (body, told) in [
        (
            format!("number[] {{ return Object.values({long}); }}"),
            "leave it out by `.filter((v) => v !== undefined)` after the call",
        ),
        (
            format!("[string, number][] {{ return Object.entries({long}); }}"),
            "leave such a pair out before its value is used, in a loop by `if (value === undefined) { continue; }`",
        ),
    ] {
        let helps = one(&with_an_option(&body), "TS2322");
        assert!(helps.iter().any(|help| help.contains(told)), "{helps:?}");
    }
}

#[test]
fn an_undefined_of_another_cause_has_no_repair_of_a_listed_option() {
    for (body, code) in [
        // What `find` finds none of, a member that is declared with it, and a
        // value that no removal of `undefined` makes fit.
        (
            "number { const v = Object.values(o).find((n) => n !== undefined); return v + 1; }",
            "TS18048",
        ),
        (
            "number[] { const r: { c: number | undefined } = { c: o.b }; return Object.values(r); }",
            "TS2322",
        ),
        ("string[] { return Object.values(o); }", "TS2322"),
        (
            "number { const xs: (number | undefined)[] = Object.values(o); return xs[0] + 1; }",
            "TS2532",
        ),
        ("number { return o.a + 1; }", "TS18048"),
        // What `reduce` has gathered, a name that another value is assigned to, and
        // an array with more in it.
        (
            "string | undefined { return Object.values(o).filter((v) => v !== undefined).reduce((best, n) => best.slice(1) + n, undefined as string | undefined); }",
            "TS18048",
        ),
        (
            "number[] { let vs = Object.values(o); vs = [undefined]; return vs; }",
            "TS2322",
        ),
        (
            "number[] { const more: (number | undefined)[] = []; return Object.values(o).concat(more); }",
            "TS2322",
        ),
        // A `null` that is left.
        (
            "number { const p: { a?: number; b: number | null } = { b: 1 }; let t = 0; for (const v of Object.values(p).filter((v) => v !== undefined)) { t += v; } return t; }",
            "TS18047",
        ),
        (
            "number { const p: { a?: number | null } = {}; let t = 0; for (const v of Object.values(p)) { t += v; } return t; }",
            "TS18049",
        ),
        // A written type argument that another member is not of, and an interface,
        // which no index signature takes.
        (
            "number[] { const p: { a?: string; b: number } = { b: 1 }; return Object.values<number>(p); }",
            "TS2345",
        ),
        (
            "number[] { interface P { a?: number; b: number } const p: P = { b: 1 }; return Object.values<number>(p); }",
            "TS2345",
        ),
    ] {
        let source = with_an_option(body);
        let helps = one(&source, code);
        assert!(
            !helps
                .iter()
                .any(|help| help.contains("optional-member-values")),
            "{source}: {helps:?}"
        );
    }
}

#[test]
fn a_spread_argument_has_no_operator_written_at_it() {
    for (source, note) in [
        (
            "function f(xs: (number | undefined)[]): number { return Math.max(...xs); }\nconsole.log(f([1]));\n",
            "[note] test it first: inside `if (value !== undefined)",
        ),
        (
            "function f(xs: unknown[]): number { return Math.max(...xs); }\nconsole.log(f([1]));\n",
            "[note] narrow the value first",
        ),
    ] {
        let helps = one(source, "TS2345");
        assert!(
            !helps.iter().any(|help| help.starts_with("[rewrite]")),
            "{helps:?}"
        );
        assert!(helps.iter().any(|help| help.starts_with(note)), "{helps:?}");
    }
}
