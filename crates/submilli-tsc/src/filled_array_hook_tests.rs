//! The element type of a `new Array(n).fill(v)` with no type argument (row
//! `filled-array-element`, O-592; PRF-065, the checker's `filled_arrays`) and
//! of an `Array(n).fill(v)` (row `filled-array-call`, O-885; PRF-321), in
//! both modes: the same script gives the `unknown` that the pin infers from
//! the runtime's signature in `pin` mode, and the widened type of `v` in
//! `submilli` mode. Each script is checked as written and with its arrays
//! made by calls ([`called`]).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::Duration;

use crate::loop_condition_hook_tests::{self as hooks, timed};
use crate::profile_hook_tests::{pin, submilli};

/// `source` with each array it makes made by a call, without `new`.
pub(crate) fn called(source: &str) -> String {
    source
        .replace("new Array", "Array")
        .replace("new (Array", "(Array")
}

/// Asserts that the probe of `source`, however its arrays are made, is
/// `pinned` in `pin` mode and `finished` in `submilli` mode, with no error.
fn changed(source: &str, pinned: &str, finished: &str) {
    hooks::changed(source, pinned, finished);
    hooks::changed(&called(source), pinned, finished);
}

/// [`changed`], of a probe that is `pinned` in both modes.
fn kept(source: &str, pinned: &str) {
    changed(source, pinned, pinned);
}

#[test]
fn an_array_filled_at_once_is_of_the_widened_type_of_the_value() {
    for (declarations, value, element) in [
        ("", "0", "number"),
        ("", "\"a\"", "string"),
        ("", "false", "boolean"),
        ("", "1n", "bigint"),
        ("", "null", "null"),
        ("", "undefined", "undefined"),
        ("", "[]", "never[]"),
        ("", "[1, \"a\"]", "(string | number)[]"),
        ("", "{ v: 1, w: null }", "{ v: number; w: null; }"),
        ("", "(x: number) => x + 1", "((x: number) => number)"),
        ("", "new Set<string>()", "Set<string>"),
        ("", "(0)", "number"),
        // As a `let` that it initializes: a literal type that is written stays.
        ("", "\"a\" as const", "\"a\""),
        ("const k = 1;\n", "k", "number"),
        ("enum E { A, B }\n", "E.A", "E"),
        (
            "function f(): \"a\" | \"b\" { return \"a\"; }\n",
            "f()",
            "(\"a\" | \"b\")",
        ),
        (
            "function id<T>(x: T): T { return x; }\n",
            "id",
            "(<T>(x: T) => T)",
        ),
    ] {
        changed(
            &format!("{declarations}const probe = new Array(3).fill({value});\n"),
            "unknown[]",
            &format!("{element}[]"),
        );
    }
    // An `unknown` tells nothing.
    kept(
        "function f(v: unknown): void { const probe = new Array(3).fill(v); }\n",
        "unknown[]",
    );
    // A type parameter, and a value narrowed there.
    changed(
        "function f<T>(v: T): void { const probe = new Array(3).fill(v); }\n",
        "unknown[]",
        "T[]",
    );
    changed(
        "function f(v: string | null): void { if (v !== null) { const probe = new Array(3).fill(v); } }\n",
        "unknown[]",
        "string[]",
    );
}

#[test]
fn each_way_to_write_the_form_gives_the_element_type() {
    for form in [
        "(new Array(3)).fill(0)",
        "new Array(3)!.fill(0)",
        "new (Array)(3).fill(0)",
        "new Array(3)[\"fill\"](0)",
        "(new Array(3).fill)(0)",
        "new Array(3).fill!(0)",
        "new Array(3)?.fill(0)",
        "Array?.(3).fill(0)",
        "new Array(3).fill(0).slice()",
        "[...new Array(3).fill(0)]",
    ] {
        changed(&format!("const probe = {form};\n"), "unknown[]", "number[]");
    }
    // In one another, and by a callback.
    changed(
        "const probe = new Array(3).fill(new Array(2).fill(0));\n",
        "unknown[]",
        "number[][]",
    );
    changed(
        "const probe = Array.from({ length: 2 }, () => new Array(2).fill(0));\n",
        "unknown[][]",
        "number[][]",
    );
}

/// The value's own type: a literal's `this` is the literal, and a function's
/// result is told by no type of the array's.
#[test]
fn the_value_is_checked_as_that_of_a_variable() {
    changed(
        "const probe = new Array(3).fill({ n: 1, f: (x: number) => ({ y: x }) });\n",
        "unknown[]",
        "{ n: number; f: (x: number) => { y: number; }; }[]",
    );
    // A parameter of no written type is TypeScript's error, once.
    let source = "const a = new Array(3).fill((x) => 1);\n";
    for source in [source.to_owned(), called(source)] {
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(
                checked.diagnostics,
                ["TS7006: Parameter 'x' implicitly has an 'any' type."]
            );
        }
    }
    // The call around it infers nothing for the value.
    changed(
        "function wrap<T>(x: T[], f: (x: T) => void): T { return x[0]!; }\nconst probe = wrap(new Array(3).fill(\"a\"), (x) => {});\n",
        "unknown",
        "string",
    );
}

#[test]
fn a_form_that_states_its_element_type_keeps_it() {
    for (form, array) in [
        ("new Array<number | null>(3).fill(0)", "(number | null)[]"),
        ("new (Array<number | null>)(3).fill(0)", "(number | null)[]"),
        (
            "(new Array(3) as (number | null)[]).fill(0)",
            "(number | null)[]",
        ),
        ("(new Array(3) as unknown[]).fill(0)", "unknown[]"),
        ("(new Array(3) satisfies unknown[]).fill(0)", "unknown[]"),
        (
            "(new Array(3) satisfies (number | null)[]).fill(0)",
            "(number | null)[]",
        ),
        (
            "(new Array(3) as ((x: number) => number)[]).fill((x) => x + 1)",
            "((x: number) => number)[]",
        ),
        // The element form: the elements'.
        ("new Array(1, 2).fill(0)", "number[]"),
        ("new Array(\"a\").fill(\"b\")", "string[]"),
    ] {
        kept(&format!("const probe = {form};\n"), array);
    }
}

/// A length form that is no `fill` of one value, which the rule after the
/// check refuses (row `array-length-constructor`): the pin's type.
#[test]
fn another_length_form_keeps_the_pins_type() {
    for form in [
        "new Array(3)",
        "new Array(3).slice()",
        "new Array(3).fill(0, 1)",
        "new Array(3).fill(...([0] as [number]))",
        "new Array(3).concat(0)",
        "new A(3).fill(0)",
        "A(3).fill(0)",
        "Array!(3).fill(0)",
        "(Array as ArrayConstructor)(3).fill(0)",
    ] {
        kept(
            &format!("const A = Array;\nconst probe = {form};\n"),
            "unknown[]",
        );
    }
    kept(
        "function f(Array: ArrayConstructor): void { const probe = new Array(3).fill(0); }\n",
        "unknown[]",
    );
    // A class and a function of the program's of the name.
    hooks::kept(
        "function f(): void { class Array { constructor(readonly n: number) {} fill(v: number): string { return \"\"; } } const probe = new Array(3).fill(0); }\n",
        "string",
    );
    hooks::kept(
        "function f(): void { function Array<T>(n: number): T[] { return []; } const probe = Array(3).fill(0); }\n",
        "unknown[]",
    );
}

/// The uses of I-3056, which TypeScript accepts, of an `Array(n).fill(v)`.
#[test]
fn the_uses_of_an_array_called_and_filled_type_check() {
    for source in [
        "const xs: number[] = Array(3).fill(0);\n",
        "const dp = Array(4).fill(0);\ndp[1] = dp[0] + 1;\n",
        "function f(xs: number[]): void {}\nf(Array(3).fill(0));\n",
        "const xs: number[] = [...Array(3).fill(0)];\n",
        "const a = Array(3).fill(0);\nconst xs: number[] = a.slice(1);\nconst ys: number[] = a.map((x) => x);\nfor (const x of a) { const n: number = x; }\n",
        "const xs: number[] = [9].concat(Array(2).fill(0));\n",
        "function f(b: boolean): number[] { return b ? Array(3).fill(0) : []; }\n",
        "const xs: number[] = Array(3).fill(0).fill(1);\n",
        // At a wider element type, which no other place holds.
        "const xs: unknown[] = Array(3).fill(0);\n",
        "const xs: (number | string)[] = Array(3).fill(0);\nxs[0] = \"x\";\n",
    ] {
        assert_eq!(
            submilli(source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
}

/// A later store of another type is an error, whose repair is the type
/// argument (D-1448, D-1800).
#[test]
fn a_later_store_of_another_type_is_an_error() {
    for (store, code) in [
        ("a[0] = 1;", "TS2322:"),
        ("a.push(1);", "TS2345:"),
        ("a = new Array(3).fill(0);", "TS2322:"),
    ] {
        let source = format!("let a = new Array(3).fill(null);\n{store}\n");
        for source in [called(&source), source] {
            assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
            let found = submilli(&source).diagnostics;
            assert_eq!(found.len(), 1, "{source}: {found:?}");
            assert!(found[0].starts_with(code), "{source}: {found:?}");
            let repaired = source.replacen("Array(", "Array<number | null>(", 1);
            assert_eq!(
                submilli(&repaired).diagnostics,
                Vec::<String>::new(),
                "{repaired}"
            );
        }
    }
}

/// Where the value depends on the array itself, no type of it tells the
/// elements': the pin's stays, whichever of the two is asked for first.
#[test]
fn a_value_that_depends_on_its_own_array_keeps_the_pins_type() {
    for source in [
        "function f(): void { let x: number | string = 0; for (let i = 0; i < 3; i++) { const probe = new Array(2).fill(x); x = typeof probe[0] === \"number\" ? \"s\" : 1; } }\n",
        "function f(n: number) { if (n > 2) return new Array<unknown>(1); const probe = new Array(2).fill(f(n + 1)); return probe; }\n",
    ] {
        kept(&source.replace("(1);", "(1).fill(0);"), "unknown[]");
    }
    // The condition of a loop that tests the call itself.
    let looped = "function f(): void { let x: number | string = \"a\"; let i = 0; while (new Array(2).fill(x) && i++ < 3) { x = i; } const probe = x; }\n";
    kept(looped, "string | number");
    // A variable of one type does not.
    changed(
        "function f(): void { let x = 0; for (let i = 0; i < 3; i++) { const probe = new Array(2).fill(new Array(1).fill(x)); x = probe[0] === undefined ? 1 : 2; } }\n",
        "unknown[]",
        "number[][]",
    );
}

/// Of two arrays each filled with the other, both keep the pin's type, in either
/// order of asking.
#[test]
fn arrays_filled_with_each_other_keep_the_pins_type_whoever_asks_first() {
    let functions = "function f(n: number) { if (n > 2) return [1].slice(); const p = new Array(2).fill(g(n + 1)); return p; }\nfunction g(n: number) { if (n > 2) return [\"a\"].slice(); const q = new Array(2).fill(f(n + 1)); return q; }\n";
    // (`[1].slice()` goes into the `unknown[]` it is returned beside.)
    for calls in [
        "const probe = f(0); const b = g(0);",
        "const b = g(0); const probe = f(0);",
        "const probe = g(0); const b = f(0);",
        "const b = f(0); const probe = g(0);",
    ] {
        kept(&format!("{calls}\n{functions}"), "unknown[]");
        kept(&format!("{functions}{calls}\n"), "unknown[]");
        // (One of the two made by a `new`, the other by a call.)
        let (of_f, of_g) = ("p = new Array(2)", "q = new Array(2)");
        for one in [of_f, of_g] {
            let mixed = functions.replace(one, &called(one));
            hooks::kept(&format!("{calls}\n{mixed}"), "unknown[]");
            hooks::kept(&format!("{mixed}{calls}\n"), "unknown[]");
        }
    }
}

/// A value is checked once for its array's element type, in a loop's analysis
/// too, and the deepest nesting that the parser reads fits the compiler's stack.
#[test]
fn filled_arrays_are_typed_in_bounded_time_and_stack() {
    let nested = |depth: usize, value: &str| {
        format!(
            "{}{value}{}",
            "new Array(1).fill(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let looped = format!(
        "function f(): number {{ let x: number | string = 0; for (let i = 0; i < 2; i++) {{ const a = {}; x = a.length > 1 ? \"a\" : 1; }} return 1; }}\n",
        nested(150, "x")
    );
    for looped in [called(&looped), looped] {
        let (checked, elapsed) = timed(looped);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    }
    // (Its check ends: no overflow of the compiler's stack.)
    let deepest = format!("const a = {};\n", nested(3000, "0"));
    timed(called(&deepest));
    timed(deepest);

    let many = |count: usize| {
        let mut source = String::new();
        for at in 0..count {
            writeln!(source, "const a{at} = new Array(2).fill({{ v: {at} }});").unwrap();
        }
        source
    };
    // (The best of three: another program may run beside one.)
    let best = |count: usize, made: fn(&str) -> String| {
        let runs = (0..3).map(|_| {
            let (checked, elapsed) = timed(made(&many(count)));
            assert_eq!(checked.diagnostics, Vec::<String>::new());
            elapsed
        });
        runs.min().unwrap_or_default()
    };
    for made in [str::to_owned, called] {
        let (small, large) = (best(500, made), best(2000, made));
        // (Four times the program: at a square's growth, sixteen times.)
        let small = small.max(Duration::from_millis(20));
        assert!(large < small * 10, "{small:?} then {large:?}");
    }
}
