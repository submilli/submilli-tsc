//! The checker's hooks of PRF-027 in both modes: the same script gives the
//! pin's types in `pin` mode, and in `submilli` mode those of rows
//! `nan-literal-truthiness` (O-191, D-985), a number literal type of value
//! `NaN` has `number`'s type facts; `evolving-variable-fallback` (O-186,
//! D-986), a variable typed by its assignments is `unknown` where the flow
//! walk cannot type it; and `brand-member` (O-135, D-987), a member of a
//! branded primitive's other part that the primitive lacks is `undefined`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::profile_hook_tests::{has, pin, submilli};

/// Asserts the types of the declarations named `probe` of `source`, which
/// has no error in either mode: in `pin` mode, then in `submilli` mode.
fn probed(source: &str, pinned: &[&str], ours: &[&str]) {
    for (checked, expected) in [(pin(source), pinned), (submilli(source), ours)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(checked.probes, expected, "{source}");
    }
}

/// [`probed`] of a script whose reads the two modes type alike.
fn unchanged(source: &str, types: &[&str]) {
    probed(source, types, types);
}

/// Asserts that `source` has no error in `pin` mode, and those of
/// `expected` alone in `submilli` mode.
fn rejected(source: &str, expected: &[&str]) {
    assert_eq!(
        pin(source).diagnostics,
        Vec::<String>::new(),
        "pin: {source}"
    );
    assert_eq!(submilli(source).diagnostics, expected, "submilli: {source}");
}

// ---------------------------------------------------------------------
// O-191: a number literal type of value `NaN`

const NAN_ENUM: &str = "enum E { A = 0 / 0, B = 1 }\n";

#[test]
fn a_nan_literal_has_numbers_truthiness_in_submilli_mode() {
    // The row's programs: `!e`, `e && y` and `e || d` of a literal of `NaN`.
    let source = format!(
        "{NAN_ENUM}function f(e: E.A, y: string): void {{\n  {{ const probe = !e; }}\n  {{ const probe = e && y; }}\n  {{ const probe = e || y; }}\n}}\n"
    );
    probed(
        &source,
        &["false", "string", "E.A"],
        &["boolean", "string | E.A", "string | E.A"],
    );
    // A condition narrows it away on neither side.
    let source = format!(
        "{NAN_ENUM}function f(e: E.A): void {{\n  if (e) {{ const probe = e; }} else {{ const probe = e; }}\n}}\n"
    );
    probed(&source, &["E.A", "never"], &["E.A", "E.A"]);
    // Beside another member of the enum: `B` is truthy, `A` may be neither.
    let source = format!(
        "{NAN_ENUM}function f(e: E): void {{\n  if (e) {{ const probe = e; }} else {{ const probe = e; }}\n}}\n"
    );
    probed(&source, &["E", "never"], &["E", "E.A"]);
}

#[test]
fn the_other_number_literals_keep_the_pins_truthiness() {
    // `0` is falsy, and any other number truthy, the infinities too.
    unchanged(
        "enum E { Z = 0, N = -1, I = 1 / 0 }\nfunction f(z: E.Z, n: E.N, i: E.I, one: 1): void {\n  { const probe = !z; }\n  { const probe = !n; }\n  { const probe = !i; }\n  { const probe = !one; }\n}\n",
        &["true", "false", "false", "false"],
    );
}

#[test]
fn a_nan_literal_is_a_number_to_typeof_and_never_nullish() {
    // `number`'s other facts are the literal's.
    let source = format!(
        "{NAN_ENUM}function f(e: E.A | string | undefined): void {{\n  if (typeof e === \"number\") {{ const probe = e; }} else {{ const probe = e; }}\n  {{ const probe = e ?? null; }}\n}}\n"
    );
    unchanged(
        &source,
        &["E.A", "string | undefined", "string | E.A | null"],
    );
}

// ---------------------------------------------------------------------
// O-186: a variable typed by its assignments that the walk cannot type

#[test]
fn a_read_in_another_function_is_unknown_in_submilli_mode() {
    // `pin` mode here has no `noImplicitAny` errors to compare: the row's
    // program is one, and `submilli` mode's read is `unknown`.
    for declared in ["let b;", "let b = null;", "let b = undefined;"] {
        let source =
            format!("{declared}\nb = 1;\nfunction g(): void {{\n  const probe = b;\n}}\ng();\n");
        assert!(has(&pin(&source), "TS7005"), "{source}");
        let checked = submilli(&source);
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(checked.probes, ["unknown"], "{source}");
    }
}

#[test]
fn a_read_is_narrowed_by_its_own_functions_tests_and_assignments() {
    let body = |statements: &str| {
        format!(
            "let b = null;\nb = 1;\nfunction g(): void {{\n{statements}\n}}\nfunction h(): void {{}}\ng();\n"
        )
    };
    for (statements, types) in [
        (
            "  if (typeof b === \"string\") { const probe = b; } else { const probe = b; }",
            &["string", "unknown"] as &[&str],
        ),
        ("  if (b) { const probe = b; }", &["{}"]),
        ("  if (b === null) { const probe = b; }", &["null"]),
        ("  if (b instanceof Error) { const probe = b; }", &["Error"]),
        ("  { const probe = b!; }", &["{}"]),
    ] {
        let checked = submilli(&body(statements));
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{statements}");
        assert_eq!(checked.probes, types, "{statements}");
    }
}

#[test]
fn a_read_past_the_functions_own_assignment_has_its_type() {
    // Only `g` assigns `b`, and no call may run it again: the walk types
    // every way to the read, in either mode.
    unchanged(
        "let b = null;\nfunction g(): void {\n  b = 1;\n  const probe = b;\n}\ng();\n",
        &["number"],
    );
    // One way with no assignment: the start's `unknown` takes the join.
    let source = "let b = null;\nfunction g(c: boolean): void {\n  if (c) { b = 1; }\n  const probe = b;\n}\ng(true);\n";
    assert!(has(&pin(source), "TS7005"));
    let checked = submilli(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert_eq!(checked.probes, ["unknown"]);
    // The assigned value's own error is no undetermined read.
    let source =
        "let b = null;\nfunction g(): void {\n  b = missing;\n  const probe = b;\n}\ng();\n";
    let checked = submilli(source);
    assert_eq!(checked.diagnostics, ["TS2304: Cannot find name 'missing'."]);
    assert_eq!(checked.probes, ["any"]);
    // An assigned `any`'s own error is the ban's, in the layer after the
    // check: in the variable's own function its read is that `any`, in
    // another one `unknown`.
    for (source, read) in [
        (
            "function g(): void {\n  let b;\n  b = 1 as any;\n  const probe = b;\n}\ng();\n",
            "any",
        ),
        (
            "let b;\nb = 1;\nfunction g(): void {\n  b = 1 as any;\n  const probe = b;\n}\ng();\n",
            "unknown",
        ),
    ] {
        let checked = submilli(source);
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(checked.probes, [read], "{source}");
    }
}

#[test]
fn a_silent_any_of_an_array_operation_is_unknown_in_submilli_mode() {
    // At `x.length`, `x.push(…)` and `x[k] = …` the pin reads an `any` with
    // no error, whatever `x` holds.
    for used in ["b.length;", "b.push(1);", "b.unshift(1);", "b[0] = 1;"] {
        let source = format!("let b;\nb = 1;\nfunction g(): void {{\n  {used}\n}}\ng();\n");
        rejected(&source, &["TS18046: 'b' is of type 'unknown'."]);
    }
}

#[test]
fn a_non_null_read_no_assignment_reaches_is_unknown_in_submilli_mode() {
    // In another function than the variable's, the pin's walk of `b!`
    // starts at `undefined`: a silent `any`, or the types assigned on some
    // ways alone.
    probed(
        "let b;\nb = \"a\";\nfunction g(c: boolean): void {\n  { const probe = b!; }\n  if (c) { b = 1; }\n  { const probe = b!; }\n}\ng(false);\n",
        &["any", "number"],
        &["{}", "{}"],
    );
    // In its own the walk starts at the declaration: the pin's.
    unchanged(
        "function g(c: boolean): void {\n  let b;\n  if (c) { b = 1; }\n  const probe = b!;\n}\ng(true);\n",
        &["number"],
    );
}

#[test]
fn a_variable_the_row_does_not_own_keeps_its_type() {
    // One that nothing assigns after its declaration holds its one value
    // (row `no-evolving-any`, D-881).
    let checked = submilli("let b = null;\nfunction g(): void {\n  const probe = b;\n}\ng();\n");
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert_eq!(checked.probes, ["null"]);
    // A declared variable's read is the walk's.
    unchanged(
        "let b: number | null = null;\nb = 1;\nfunction g(): void {\n  const probe = b;\n}\ng();\n",
        &["number | null"],
    );
    // A `var` keeps TypeScript's errors: the pin marks no assignment of it.
    let source = "var b = null;\nb = 1;\nfunction g(): void {\n  const probe = b;\n}\ng();\n";
    assert!(has(&pin(source), "TS7005"));
    assert!(has(&submilli(source), "TS7005"));
}

// ---------------------------------------------------------------------
// O-135: a branded primitive's phantom members

/// The brands of the tests and an object type beside them.
const BRANDS: &str = "type Id = string & { __brand: \"id\"; tag: number };\ntype N = number & { readonly [k: string]: boolean };\ntype O = { tag: string };\ninterface M { m(): number }\n";

/// The types of the reads `reads` of the parameters `parameters`, in `pin`
/// mode and in `submilli` mode.
fn read_types(parameters: &str, reads: &[(&str, &str, &str)]) {
    let mut source = format!("{BRANDS}function f{parameters}: void {{\n");
    for (read, ..) in reads {
        writeln!(source, "  {{ const probe = {read}; }}").unwrap();
    }
    source.push_str("}\n");
    let pinned: Vec<&str> = reads.iter().map(|(_, pinned, _)| *pinned).collect();
    let ours: Vec<&str> = reads.iter().map(|(.., ours)| *ours).collect();
    probed(&source, &pinned, &ours);
}

#[test]
fn a_brands_phantom_member_is_undefined_in_submilli_mode() {
    read_types(
        "(x: Id, n: N, m: string & M)",
        &[
            ("x.__brand", "\"id\"", "undefined"),
            ("x.tag", "number", "undefined"),
            ("x[\"tag\"]", "number", "undefined"),
            ("(x).tag", "number", "undefined"),
            // By the object part's index signature.
            ("n.any", "boolean", "undefined"),
            ("n[\"any\"]", "boolean", "undefined"),
            // A method too.
            ("m.m", "() => number", "undefined"),
            ("x?.tag", "number", "undefined"),
        ],
    );
}

#[test]
fn a_brands_other_members_keep_their_types() {
    read_types(
        "(x: Id, y: string & { tag?: number }, z: string & { u: unknown; w: number | undefined; v: void }, o: { a: 1 } & { b: 2 })",
        &[
            // The primitive's own, by name and by its index signature.
            ("x.length", "number", "number"),
            ("x[0]", "string", "string"),
            ("x[\"0\"]", "string", "string"),
            // A stated type that holds `undefined`.
            ("y.tag", "number | undefined", "number | undefined"),
            ("z.u", "unknown", "unknown"),
            ("z.w", "number | undefined", "number | undefined"),
            ("z.v", "void", "void"),
            // An intersection of object types is no brand.
            ("o.a", "1", "1"),
        ],
    );
    // A private name is of a class's instances alone.
    probed(
        "class C { #p = 1; read(x: string & C): void { const probe = x.#p; } }\n",
        &["number"],
        &["number"],
    );
    // A member that a type parameter's primitive bound has.
    read_types(
        "<T extends string>(x: T & { length: number; k: 1 })",
        &[("x.length", "number", "number"), ("x.k", "1", "undefined")],
    );
}

#[test]
fn each_value_of_a_receiver_reads_its_own_part() {
    read_types(
        "<T extends Id>(x: Id | O, t: T, u: string & O | (number & { tag: \"n\" }), g: T | O)",
        &[
            ("x.tag", "string | number", "string | undefined"),
            ("t.tag", "number", "undefined"),
            ("t[\"__brand\"]", "\"id\"", "undefined"),
            ("u.tag", "string", "undefined"),
            ("g.tag", "string | number", "string | undefined"),
        ],
    );
    // A key of several members, and one of a type parameter.
    read_types(
        "<K extends \"tag\" | \"length\">(x: Id, k: \"tag\" | \"length\", b: K, o: Id | O, t: \"tag\")",
        &[
            ("x[k]", "number", "number | undefined"),
            ("x[b]", "Id[K]", "number | undefined"),
            ("o[t]", "string | number", "string | undefined"),
        ],
    );
}

#[test]
fn a_key_of_a_type_parameters_keys_may_name_a_phantom_member() {
    // `keyof T`'s own constraint is `string | number | symbol`: the key is
    // any of the keys of `T`'s constraint that it takes.
    for (parameters, key) in [
        ("<T extends Id, K extends keyof T>(t: T, k: K)", "T[K]"),
        (
            "<T extends Id, K extends keyof T & string>(t: T, k: K)",
            "T[K]",
        ),
        ("<T extends Id>(t: T, k: keyof T)", "T[keyof T]"),
    ] {
        let source = format!("{BRANDS}function f{parameters}: {key} {{\n  return t[k];\n}}\n");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        let checked = submilli(&source).diagnostics;
        assert_eq!(checked.len(), 1, "{source}: {checked:?}");
        assert!(
            checked[0].starts_with("TS2322") && checked[0].contains("| undefined' is not"),
            "{checked:?}"
        );
    }
    // Of no brand, and by a key that takes no phantom member, the pin's.
    unchanged(
        "function f<T extends { a: number } | string[], K extends keyof T>(t: T, k: K): void {\n  const probe = t[k];\n}\n",
        &["T[K]"],
    );
    unchanged(
        &format!(
            "{BRANDS}function f<T extends Id, K extends keyof T & number>(t: T, k: K): void {{\n  const probe = t[k];\n}}\n"
        ),
        &["T[K]"],
    );
}

#[test]
fn a_brand_whose_member_type_reads_the_brand_is_checked() {
    // The stated type is an error's `any` where it is circular, which holds
    // `undefined`: the pin's, however often it is asked.
    let source = "const make = (x: B) => ({ k: x.k });\ntype B = string & ReturnType<typeof make>;\nfunction f(x: B): void { const probe = x.k; const again = x.k; }\n";
    let (pinned, ours) = (pin(source), submilli(source));
    assert!(!pinned.diagnostics.is_empty());
    for diagnostic in &pinned.diagnostics {
        assert!(ours.diagnostics.contains(diagnostic), "{ours:?}");
    }
}

#[test]
fn a_pattern_reads_a_brands_phantom_member() {
    read_types(
        "({ tag: a, length: b }: Id, x: Id)",
        &[("a", "number", "undefined"), ("b", "number", "number")],
    );
    // A default replaces `undefined`; a parameter's is TypeScript's own
    // error, as at any member of the type `undefined`.
    let source = |member: &str| {
        format!(
            "type Id = string & {{ tag: number }};\nfunction f(x: {{ tag: undefined }} | Id): void {{}}\nfunction g({{ tag = 5 }}: {member}): number {{ return tag; }}\nfunction h(x: {member}): number {{ const {{ tag = 5 }} = x; return tag; }}\n"
        )
    };
    let never = ["TS2322: Type '5' is not assignable to type 'never'."];
    assert_eq!(submilli(&source("Id")).diagnostics, never);
    assert_eq!(pin(&source("Id")).diagnostics, Vec::<String>::new());
    assert_eq!(pin(&source("{ tag: undefined }")).diagnostics, never);
    // An assignment's target takes the read's type.
    let source = format!(
        "{BRANDS}function f(x: Id): void {{\n  let a: number | undefined;\n  ({{ tag: a }} = x);\n  {{ const probe = a; }}\n  let b: number | undefined;\n  ({{ [\"tag\"]: b }} = x);\n  {{ const probe = b; }}\n}}\n"
    );
    probed(&source, &["number", "number"], &["undefined", "undefined"]);
    // An index signature's.
    let source = format!(
        "{BRANDS}function f(x: N): void {{\n  let a: boolean | undefined;\n  ({{ any: a }} = x);\n  const probe = a;\n}}\n"
    );
    probed(&source, &["boolean"], &["undefined"]);
}

#[test]
fn a_brand_is_not_narrowed_away_by_its_phantom_discriminant() {
    let source = |test: &str| {
        format!(
            "type B = string & {{ k: \"b\" }};\nfunction f(x: B | {{ k: \"a\"; v: number }} | {{ k: \"c\" }}): void {{\n  if ({test}) {{ const probe = x; }} else {{ const probe = x; }}\n}}\n"
        )
    };
    let rest = "{ k: \"a\"; v: number; } | { k: \"c\"; }";
    // `x.k` of a string is `undefined`: neither equal to `"b"` nor the
    // others', and falsy.
    for (test, pinned, ours) in [
        (
            "x.k === \"b\"",
            ["B".to_string(), rest.to_string()],
            ["never".to_string(), format!("{rest} | B")],
        ),
        (
            "x.k !== \"a\"",
            [
                "{ k: \"c\"; } | B".to_string(),
                "{ k: \"a\"; v: number; }".to_string(),
            ],
            [
                "{ k: \"c\"; } | B".to_string(),
                "{ k: \"a\"; v: number; }".to_string(),
            ],
        ),
        (
            "x.k",
            [format!("{rest} | B"), "never".to_string()],
            [rest.to_string(), "B".to_string()],
        ),
        (
            "x.k === undefined",
            ["never".to_string(), format!("{rest} | B")],
            ["B".to_string(), rest.to_string()],
        ),
    ] {
        let source = source(test);
        assert_eq!(pin(&source).probes, pinned, "pin: {test}");
        assert_eq!(submilli(&source).probes, ours, "submilli: {test}");
    }
}

#[test]
fn a_brand_is_not_removed_by_the_key_property_of_a_large_union() {
    // Ten members or more: the pin's map of a union's members by their key
    // property (`getKeyPropertyName`).
    let mut source = "type B = string & { k: \"b\" };\ntype U = B".to_string();
    for i in 0..12 {
        write!(source, " | {{ k: \"k{i}\"; v: {i} }}").unwrap();
    }
    source.push_str(
        ";\nfunction f(x: U): void {\n  if (x.k !== \"b\") { if (typeof x === \"string\") { const probe = x; } }\n  if (x.k !== \"k0\") { if (typeof x === \"object\") { const probe = x.v; } }\n}\n",
    );
    // A member whose key is `undefined` is one a brand's value reads too.
    let undefined_key = source.replace("type U = B", "type U = B | { k: undefined; v: -1 }");
    let undefined_key = format!(
        "{}function f(x: U): void {{\n  if (x.k === undefined) {{ const probe = x; }}\n  if (x.k !== undefined) {{}} else {{ const probe = x; }}\n  switch (x.k) {{ case undefined: {{ const probe = x; }} }}\n  if (x.k === \"b\") {{ const probe = x; }}\n  switch (x.k) {{ case \"k0\": {{ const probe = x; }} }}\n}}\n",
        undefined_key.split("function f").next().unwrap()
    );
    let (stated, read) = ("{ k: undefined; v: -1; }", "{ k: undefined; v: -1; } | B");
    let first = "{ k: \"k0\"; v: 0; }";
    assert_eq!(
        pin(&undefined_key).probes,
        [stated, stated, stated, "B", first]
    );
    assert_eq!(
        submilli(&undefined_key).probes,
        [read, read, read, "never", first]
    );
    let others = "1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11";
    assert_eq!(pin(&source).probes, ["never", others]);
    assert_eq!(submilli(&source).probes, ["B", others]);
}

#[test]
fn an_intersection_with_an_array_or_a_tuple_is_no_brand() {
    // `Array.isArray` narrows each primitive of a `string | readonly
    // string[]` to `string & any[]`, whose values are arrays: its members
    // keep TypeScript's types.
    unchanged(
        "function f(x: number | readonly string[]): void {\n  if (Array.isArray(x)) { const probe = x.length; }\n  if (Array.isArray(x)) { x.map((s) => s); }\n}\n",
        &["number"],
    );
    read_types(
        "(a: number & string[], t: number & [boolean, string], b: Id & string[])",
        &[
            ("a.length", "number", "number"),
            ("a[0]", "string", "string"),
            ("t[0]", "boolean", "boolean"),
            ("t.length", "2", "2"),
            ("b.tag", "number", "number"),
        ],
    );
}

#[test]
fn a_brand_is_read_from_the_type_as_typescript_reads_it() {
    // The type's own member, and the relation of a brand, are the pin's.
    let source = format!(
        "{BRANDS}type TagOf<T> = T extends {{ tag: infer X }} ? X : never;\nfunction f(x: Id, a: Id[\"tag\"], b: TagOf<Id>, c: typeof x.tag, y: string & {{ __brand: \"other\"; tag: number }}): void {{\n  {{ const probe = a; }}\n  {{ const probe = b; }}\n  {{ const probe = c; }}\n}}\n"
    );
    unchanged(&source, &["number", "number", "number"]);
    let source = format!(
        "{BRANDS}function f(y: string & {{ __brand: \"other\"; tag: number }}): Id {{ return y; }}\n"
    );
    assert!(has(&pin(&source), "TS2322"));
    assert!(has(&submilli(&source), "TS2322"));
}

#[test]
fn a_read_that_needs_the_brands_type_is_rejected_in_submilli_mode() {
    // The row's programs.
    rejected(
        "interface I { a: number }\nfunction f(x: string & I): number { return x.a; }\n",
        &["TS2322: Type 'undefined' is not assignable to type 'number'."],
    );
    rejected(
        "type Id = string & { __brand: \"id\" };\nfunction f(x: Id): \"id\" { return x[\"__brand\"]; }\n",
        &["TS2322: Type 'undefined' is not assignable to type '\"id\"'."],
    );
    rejected(
        "interface I { m(): number }\nfunction f(x: string & I): number { return x.m(); }\n",
        &["TS2722: Cannot invoke an object which is possibly 'undefined'."],
    );
}

// ---------------------------------------------------------------------
// Bounds

#[test]
fn many_reads_of_a_large_union_with_a_brand_are_bounded() {
    // 5,000 reads of a member of a union of 2,000 objects and a brand: the
    // read's type is kept by receiver and name.
    let mut source = "type U = (string & { k: \"b\" })".to_string();
    for i in 0..2_000 {
        write!(source, " | {{ k: \"k{i}\"; v{i}: number }}").unwrap();
    }
    source.push_str(";\nfunction use(s: string | undefined): void {}\nfunction f(x: U): void {\n");
    for _ in 0..5_000 {
        source.push_str("  use(x.k);\n");
    }
    source.push_str("}\n");
    let start = Instant::now();
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn many_undetermined_reads_are_bounded() {
    // A read's second walk types no assignment's right side.
    let mut source = "let b = null;\nb = 1;\nfunction g(): string {\n  let s = \"\";\n".to_string();
    for _ in 0..600 {
        source.push_str("  if (typeof b === \"string\") { s += b; }\n");
    }
    source.push_str("  return s;\n}\ng();\n");
    let start = Instant::now();
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn undetermined_reads_in_nested_loops_are_bounded() {
    // Two variables of an outer function assigned from one another in
    // loops nested 40 deep: exponential where a read's second walk types
    // the assignments' right sides, each of a read with its own.
    let depth = 40;
    let mut source =
        "function o(): void {\n  let a; let b;\n  function g(c: boolean): void {\n".to_string();
    for _ in 0..depth {
        source.push_str("while (c) { if (a) { b = [a]; } if (b) { a = [b]; }\n");
    }
    source.push_str(&"}".repeat(depth));
    source.push_str("\n  }\n  g(true);\n}\no();\n");
    // And 400 variables assigned one from the next in one loop.
    source.push_str("function p(): void {\n");
    for i in 0..400 {
        writeln!(source, "  let v{i};").unwrap();
    }
    source.push_str("  function g(c: boolean): void {\n    while (c) {\n");
    for i in 0..399 {
        writeln!(source, "      if (v{i}) {{ v{} = v{i}; }}", i + 1).unwrap();
    }
    source.push_str("      if (v399) { v0 = v399; }\n    }\n  }\n  g(false);\n}\np();\n");
    let start = Instant::now();
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn many_reads_of_a_brand_by_a_key_of_many_members_are_bounded() {
    // 2,000 reads by a key of 300 members of a union of 300 brands: the
    // read's type is kept by receiver and key.
    let mut source = "type K = \"k0\"".to_string();
    for i in 1..300 {
        write!(source, " | \"k{i}\"").unwrap();
    }
    source.push_str(";\ntype R = K & { [P in K]: 1 };\nfunction use(v: undefined): void {}\nfunction f(r: R, k: K): void {\n");
    for _ in 0..2_000 {
        source.push_str("  use(r[k]);\n");
    }
    source.push_str("}\n");
    let start = Instant::now();
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------
// O-18: a member narrowed twice to `Function` (I-778)

#[test]
fn a_member_narrowed_to_function_twice_keeps_it_in_submilli_mode() {
    // Narrowed inside its indexed access, then as a whole; of a type
    // parameter's value, the intersection. (These tests' global scope is
    // the runtime's in both modes, whose `Function` has no `bind`: the
    // pin's second narrowing by it gives `never`, as with a library that
    // declares none.)
    let source = "function f<T>(o: { p: unknown; q: T }, t: [unknown]): void {
  if (typeof o[\"p\"] === \"function\") { const probe = o[\"p\"]; }
  if (typeof t[0] === \"function\") { const probe = t[0]; }
  if (typeof o[\"q\"] === \"function\") { const probe = o[\"q\"]; }
}
";
    probed(
        source,
        &["never", "never", "never"],
        &["Function", "Function", "T & Function"],
    );
    // Another test of it is the pin's, and no predicate is inferred.
    unchanged(
        "function f(x: unknown): void { if (typeof x === \"function\") { if (typeof x === \"string\") { const probe = x; } } }\nconst probe = (x: unknown) => typeof x === \"function\";\n",
        &["never", "(x: unknown) => boolean"],
    );
}
