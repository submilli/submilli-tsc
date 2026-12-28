//! The rules after the check of the copies TypeScript types as more than
//! JavaScript makes (PRF-061, `copy_rules`): spreads into an object literal,
//! object rests and `Object.assign`, through the API. TypeScript accepts each
//! rejected program (`rules_in_both_modes`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};

const FILE: FileId = FileId(4);

/// An error: the text it is at, its code, its row and its message.
type Found = (String, String, String, String);

/// Each diagnostic of `source`: of the front end, with the code and the row
/// the check gives it (none: the lowering's).
fn found(source: &str) -> Vec<Found> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let checked = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let checked = checked
                .iter()
                .find(|checked| checked.message == diagnostic.message);
            (
                source[start..end].to_string(),
                checked.map(|one| one.code.to_string()).unwrap_or_default(),
                checked
                    .and_then(|one| one.rule)
                    .unwrap_or_default()
                    .to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

/// That `source` compiles.
fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
}

/// That `source` has one error, of the code `code` and the row `row`, at
/// `at`, whose message holds each of `parts`.
fn rejected(source: &str, (code, row): (&str, &str), at: &str, parts: &[&str]) {
    let found = found(source);
    assert!(
        matches!(found.as_slice(), [one] if one.0 == at && one.1 == code && one.2 == row
            && parts.iter().all(|part| one.3.contains(part))),
        "{source}\n{found:#?}"
    );
}

/// The declarations the programs share: a class of a method, one of an
/// accessor, one of fields alone, and interfaces of each.
const DECLARED: &str = "class Q { x = 1; m(): number { return this.x; } }
class G { x = 1; get y(): number { return 2; } }
class F { x = 1; }
interface Named { x: number; m(): number; }
interface Sub extends Named { z: number; }
interface Fields { x: number; }
interface Optional { x: number; m?(): number; }
interface Held { x: number; f: () => void; }
interface OfClass extends Q { z: number; }
";

const BUILT_IN: (&str, &str) = ("STC0173", "spread-built-in");
const BUILT_IN_INSTANCE: (&str, &str) = ("STC0173", "spread-built-in-instance");
const GENERIC_SPREAD: (&str, &str) = ("STC0174", "generic-spread");
const GENERIC_REST: (&str, &str) = ("STC0174", "generic-rest");
const GENERIC_INSTANCE: (&str, &str) = ("STC0037", "generic-instance-spread");
const INTERFACE: (&str, &str) = ("STC0037", "interface-instance-spread");
const OBJECT_INSTANCE: (&str, &str) = ("STC0037", "object-instance-spread");
const THIS_REST: (&str, &str) = ("STC0037", "this-mapped-rest");
const ASSIGN: (&str, &str) = ("STC0175", "object-assign-member-type");

/// A program that spreads a value of the parameter `v`, of `generics` and
/// the type `ty`.
fn spreading(generics: &str, ty: &str) -> String {
    format!(
        "{DECLARED}function f{generics}(v: {ty}): void {{ const o = {{ a: 1, ...v }}; console.log(o); }}\n"
    )
}

#[test]
fn a_spread_of_an_array_or_a_built_in_value_is_rejected() {
    for (row, generics, ty, named) in [
        (BUILT_IN, "", "number[]", "number[]"),
        (BUILT_IN, "", "readonly number[]", "readonly number[]"),
        (BUILT_IN, "", "[number, string]", "[number, string]"),
        // A tuple of a type parameter's elements is one, whatever they are.
        (
            BUILT_IN,
            "<T extends unknown[]>",
            "[string, ...T]",
            "[string, ...T]",
        ),
        (BUILT_IN, "", "Map<string, number>", "Map<string, number>"),
        (BUILT_IN, "", "Set<string>", "Set<string>"),
        (BUILT_IN, "", "RegExp", "RegExp"),
        (BUILT_IN, "", "string[] | { b: number }", "string[]"),
        (BUILT_IN, "", "string[] | undefined", "string[]"),
        (BUILT_IN_INSTANCE, "", "Error", "Error"),
        (BUILT_IN_INSTANCE, "", "TypeError | undefined", "TypeError"),
    ] {
        rejected(
            &spreading(generics, ty),
            row,
            "...v",
            &[&format!("cannot spread `{named}`")],
        );
    }
    // Into an array, a call or a `Set`, and by its elements' own objects.
    accepted(
        "function f(xs: number[], m: Map<string, number>, r: Record<string, number>): void {
  console.log([...xs], { ...r }, new Set([...m.keys()]), { ...{ a: xs } }, Math.max(...xs));
}\n",
    );
    // `console` is a plain object, whose methods are its own.
    accepted("console.log({ ...console }.log === console.log, Object.assign({}, console).log);\n");
    // Every object has the methods of `Object`.
    accepted("function f(v: Object): string { return { ...v }.toString(); }\nconsole.log(f);\n");
    // The literal of a pattern copies nothing.
    accepted(
        "function f(xs: number[]): void { let a = 0; ({ length: a } = xs); console.log(a); }\n",
    );
}

#[test]
fn a_spread_or_a_rest_of_a_generic_value_that_may_be_no_plain_object_is_rejected() {
    let all = "`T` may be a primitive, an array or a function";
    for (generics, ty, admitted) in [
        ("<T>", "T", all),
        ("<T extends {}>", "T", all),
        ("<T>", "NonNullable<T>", all),
        (
            "<T extends object>",
            "T",
            "`T` may be an array or a function",
        ),
        ("<T extends { length: number }>", "T", "`T` may be an array"),
        (
            "<T extends { toString(): string }>",
            "T",
            "`T` may be a primitive",
        ),
        ("<T extends { 0: number }>", "T", "`T` may be an array"),
        ("<T extends { 15: number }>", "T", "`T` may be an array"),
        (
            "<T extends { [n: number]: string }>",
            "T",
            "`T` may be an array",
        ),
        (
            "<T extends { x: number } | string[]>",
            "T",
            "`T` may be an array",
        ),
        (
            "<T extends { x: number } | undefined>",
            "T",
            "`T` may be `undefined` or `null`",
        ),
        // A bound that is a type parameter's.
        ("<U, T extends U>", "T", all),
    ] {
        rejected(
            &spreading(generics, ty),
            GENERIC_SPREAD,
            "...v",
            &["this spread", admitted],
        );
        for rest in [
            "const { ...r } = v; return r;",
            "let r: unknown; ({ ...r } = v); return r;",
        ] {
            // (TypeScript reads a value of a union's bound at the bound, and
            // takes no rest of `unknown`.)
            if generics.contains('|') || ty == "T" && matches!(generics, "<T>" | "<U, T extends U>")
            {
                continue;
            }
            let source = format!("function f{generics}(v: {ty}): unknown {{ {rest} }}\n");
            rejected(&source, GENERIC_REST, "...r", &["this rest", admitted]);
        }
    }
    // (The lowering has no type of a function with a property yet.)
    let of_function = found(&spreading("<T extends { (): number; x: number }>", "T"));
    assert!(
        of_function
            .iter()
            .any(|one| one.2 == GENERIC_SPREAD.1 && one.3.contains("`T` may be a function")),
        "{of_function:#?}"
    );
    // Bounds of named fields, a value tested, and no type parameter.
    for (generics, ty) in [
        ("<T extends { x: number }>", "T"),
        ("<T extends Fields>", "T"),
        ("<T extends { x?: number }>", "T"),
        // (By a status code: no array is that long.)
        ("<T extends { 200: number }>", "T"),
        ("<T extends { 16: number }>", "T"),
        ("<T extends Record<string, unknown>>", "T"),
        ("<T extends { x: number } | { y: string }>", "T"),
        ("<T extends { x: number } | undefined>", "NonNullable<T>"),
        ("<T extends Fields, U extends T>", "U"),
        ("", "{ x: number }"),
    ] {
        accepted(&spreading(generics, ty));
        accepted(&format!(
            "{DECLARED}function f{generics}(v: {ty}): unknown {{ const {{ ...r }} = v; return r; }}\n"
        ));
    }
}

#[test]
fn an_object_rest_is_found_in_each_form_of_a_pattern() {
    for source in [
        "function f<T extends object>({ ...r }: T): void { console.log(r); }\n",
        "function f<T extends object | undefined>(t: T): void { const { ...r } = t; console.log(r); }\n",
        "function f<T extends object>(ts: T[]): void { for (const { ...r } of ts) console.log(r); }\n",
        "function f<T extends object>(o: { v: T }): void { const { v: { ...r } } = o; console.log(r); }\n",
        "function f<T extends object>([{ ...r }]: [T]): void { console.log(r); }\n",
        "function f<T extends object>(o: { v: T }): void { let r: unknown; ({ v: { ...r } } = o); console.log(r); }\n",
    ] {
        rejected(
            source,
            GENERIC_REST,
            "...r",
            &["`T` may be an array or a function"],
        );
    }
    // The default of a pattern in an assignment's.
    rejected(
        "function f<T extends object>(o: { v?: T }, d: T): void { let r: unknown; ({ v: { ...r } = d } = o); console.log(r); }\n",
        GENERIC_REST,
        "...r",
        &["`T` may be an array or a function"],
    );
    // The rest of a bound that is an array too; one of `undefined` or `null`
    // throws, and gives no copy.
    rejected(
        "function f<T extends number[] | null>(t: T): T { const { ...r } = t; return r; }\n",
        GENERIC_REST,
        "...r",
        &["`T` may be an array"],
    );
    accepted(
        "function f<T extends { x: number } | undefined>(t: T): T { const { ...r } = t; return r; }\nconsole.log(f({ x: 1 }));\n",
    );
    // An array's rest and a rest parameter are none.
    accepted(
        "function f<T extends object>([a, ...r]: T[], ...s: T[]): void { console.log(a, r, s); }\n",
    );
}

#[test]
fn a_spread_of_a_generic_value_bounded_by_an_instance_is_rejected() {
    for (generics, ty, bound) in [
        ("<T extends Q>", "T", "is no `Q`"),
        ("<T extends F>", "T", "is no `F`"),
        ("<T extends Q | { y: number }>", "T", "is no `Q`"),
        ("<T extends Q>", "T & {}", "is no `Q`"),
        (
            "<K extends \"a\" | \"b\">",
            "{ a: Q; b: Q }[K]",
            "is no `Q`",
        ),
        ("<T extends Q>", "Readonly<T>", "is no `"),
        ("<T extends object>", "Partial<T> & Q", "is no `Q`"),
    ] {
        rejected(
            &spreading(generics, ty),
            GENERIC_INSTANCE,
            "...v",
            &["copies its own fields only", bound],
        );
    }
    // Its class's own type, which TypeScript copies the fields of; a mapped
    // type that makes each member optional; and one of a field alone.
    for (generics, ty) in [
        ("", "Q"),
        ("<T extends Q>", "Partial<T>"),
        ("<T extends Q>", "Pick<T, \"x\">"),
    ] {
        accepted(&spreading(generics, ty));
    }
    // A type parameter bounded by a mapped type over `this` that keeps a
    // method (I-570).
    let within = |generics: &str, ty: &str| {
        format!(
            "class P {{ x = 1; m(): number {{ return 1; }}\n  c{generics}(v: {ty}): void {{ console.log({{ ...v }}); }}\n}}\n"
        )
    };
    rejected(
        &within("<T extends Readonly<this>>", "T"),
        GENERIC_INSTANCE,
        "...v",
        &["Readonly<this>"],
    );
    accepted(&within("<T extends Pick<this, \"x\">>", "T"));
}

#[test]
fn a_spread_of_an_interface_that_declares_a_method_is_rejected() {
    for (generics, ty, interface, member) in [
        ("", "Named", "Named", "m"),
        ("", "Sub", "Sub", "m"),
        ("", "Named | undefined", "Named", "m"),
        ("", "Named & { q: number }", "Named", "m"),
        ("<T extends Named>", "T", "Named", "m"),
        ("<T extends Fields>", "T & Named", "Named", "m"),
    ] {
        rejected(
            &spreading(generics, ty),
            INTERFACE,
            "...v",
            &[&format!("interface `{interface}`"), &format!("`{member}`")],
        );
    }
    // Fields alone, an optional method (the copy may lack it), a property of
    // a function type, and a class's methods that TypeScript drops.
    for ty in ["Fields", "Optional", "Held", "OfClass"] {
        accepted(&spreading("", ty));
    }
}

#[test]
fn a_spread_of_an_object_type_that_may_hold_an_instance_is_rejected() {
    for (ty, class, member) in [
        ("{ x: number; m: () => number }", "Q", "m"),
        ("{ x: number; m(): number }", "Q", "m"),
        ("{ readonly y: number }", "G", "y"),
        ("Pick<Q, \"m\">", "Q", "m"),
        ("{ m: () => number } | undefined", "Q", "m"),
        // (Of a type parameter's fixed key, which is no generic type.)
        ("Pick<T, \"m\">", "Q", "m"),
    ] {
        rejected(
            &spreading("<T extends Q>", ty),
            OBJECT_INSTANCE,
            "...v",
            &[&format!("may be a `{class}`"), &format!("`{member}`")],
        );
    }
    // A property the member is merely assignable to, of `this` (I-571).
    rejected(
        "interface Box<T> {}\nclass P { v = 1; m(): number { return 2; }\n  c(s: { readonly [K in \"m\"]: Box<this> }): void { console.log({ ...s }); }\n}\n",
        OBJECT_INSTANCE,
        "...s",
        &["may be a `P`", "`m`"],
    );
    for ty in [
        // No class's method is assignable to the property, or it may be
        // absent.
        "{ x: number; m: () => string }",
        "{ x: number; m?: () => number }",
        "{ x: number; other: () => number }",
        "{ x: number }",
        // The accessor of no setter is no mutable property (O-7's relation).
        "{ y: number }",
        // Only a value of the property's own is.
        "{ x: number; m: () => number; missing: number }",
    ] {
        accepted(&spreading("", ty));
    }
    // A value an object literal makes is no instance.
    accepted(&format!(
        "{DECLARED}type T = {{ m(): number }};
const t: T = {{ m() {{ return 1; }} }};
console.log({{ ...t }}, {{ ...(t as T) }}, {{ ...{{ m: () => 1 }} }});\n"
    ));
}

#[test]
fn an_object_rest_of_a_mapped_type_over_this_that_keeps_a_method_is_rejected() {
    let within = |body: &str| {
        format!(
            "class P {{ x = 1; m(): number {{ return 1; }}\n  static of(p: P): number {{ return p.x; }}\n  c(v: Readonly<this>, f: Pick<this, \"x\">): void {{ {body} }}\n}}\n"
        )
    };
    for body in [
        "const { x, ...r } = v; console.log(x, r);",
        "let r: unknown; ({ ...r } = v); console.log(r);",
    ] {
        rejected(
            &within(body),
            THIS_REST,
            "...r",
            &["an object rest of `this`"],
        );
    }
    // The methods the pattern reads are none of the rest's; `this` itself is
    // dropped by TypeScript; a mapped type of a field.
    for body in [
        "const { m, c, ...r } = v; console.log(m.call(v), c, r);",
        "const { ...r } = f; console.log(r);",
    ] {
        assert!(
            found(&within(body)).iter().all(|one| one.2 != THIS_REST.1),
            "{body}\n{:#?}",
            found(&within(body))
        );
    }
}

#[test]
fn an_object_assign_of_a_property_the_targets_member_does_not_take_is_rejected() {
    let assign = |call: &str| {
        format!(
            "{DECLARED}type User = {{ name: string; age?: number; role: \"admin\" | \"guest\" }};
function f(user: User, text: {{ name: string }}, count: {{ name: number }}, q: Q, map: Record<string, number>, some: {{ name?: string }}, wide: {{ role: string }}, xs: number[], ys: string[], gap: {{ b: undefined }}, lists: {{ xs: (number | string)[] }}): void {{ {call}; }}\n"
        )
    };
    for (call, at, parts) in [
        (
            "Object.assign(user, count)",
            "count",
            &[
                "writes `name` of `count`, of type `number`, onto `user`",
                "as `string`",
            ][..],
        ),
        // (The source that gave the member, past the target.)
        (
            "Object.assign({}, text, count)",
            "count",
            &["onto `text`, whose `name`", "as `string`"],
        ),
        (
            "Object.assign(user, { name: 1 })",
            "{ name: 1 }",
            &["`name`", "`number`"],
        ),
        (
            "Object.assign(user, { role: \"other\" })",
            "{ role: \"other\" }",
            &["`role`"],
        ),
        ("Object.assign(user, wide)", "wide", &["`role`", "`string`"]),
        (
            "Object.assign({ name: \"a\" }, text, count)",
            "count",
            &["`name`"],
        ),
        (
            "Object.assign(user, flag() ? text : count)",
            "flag() ? text : count",
            &["`name`"],
        ),
        ("Object.assign(q, { m: 1 })", "{ m: 1 }", &["`m`"]),
        (
            "Object.assign(map, text)",
            "text",
            &["`name`", "as `number`"],
        ),
        ("Object.assign(xs, ys)", "ys", &["`[key: number]`"]),
        (
            "Object.assign(map, { a: 1 }, gap)",
            "gap",
            &["`b`", "`undefined`"],
        ),
        // By the profile's relation, as `lists.xs = xs` is checked (O-20).
        (
            "Object.assign(lists, { xs })",
            "{ xs }",
            &["`xs`", "`number[]`"],
        ),
    ] {
        let source = assign(call).replace("flag()", "(text.name === \"\")");
        let at = at.replace("flag()", "(text.name === \"\")");
        rejected(&source, ASSIGN, &at, parts);
    }
    for call in [
        "Object.assign(user, text)",
        "Object.assign(user, some)",
        "Object.assign(user, { role: \"guest\", age: 3 })",
        "Object.assign(user, { role: \"admin\" }, { extra: 1 })",
        "Object.assign({}, count)",
        "Object.assign(user, undefined)",
        "Object.assign(q, { x: 2 })",
        "Object.assign(map, { a: 1 })",
        "Object.assign(xs, [1, 2])",
        "Object.assign(xs, [])",
        "Object.assign(lists, { xs: [1, \"a\"] })",
        "Object.assign(lists, { xs: [] })",
        "Object.assign(lists, { xs: [1] })",
        // Methods of a class are not copied, nor an array's.
        "Object.assign({ m: \"a\" }, q)",
        "Object.assign({ length: \"a\" }, xs)",
    ] {
        accepted(&assign(call));
    }
    // A member's write type, the target's constraint, and `this`.
    accepted(
        "class C { v = 1; constructor(init: Partial<C>) { Object.assign(this, init); }
  with(o: { v: number }): this { return Object.assign(this, o); } }
function f<T extends { a: number }>(t: T): T { return Object.assign(t, { a: 2 }); }
console.log(new C({ v: 2 }).with({ v: 3 }).v, f({ a: 1 }).a);\n",
    );
    rejected(
        "class C { v = 1; constructor(init: { v: string }) { Object.assign(this, init); } }\n",
        ASSIGN,
        "init",
        &["`v`"],
    );
    // Another `assign` is no `Object.assign`.
    accepted(
        "const own = { assign: (a: { x: number }, b: { x: string }) => [a, b] };\nconsole.log(own.assign({ x: 1 }, { x: \"a\" }));\n",
    );
}

#[test]
fn an_object_assign_of_an_interface_with_a_method_is_rejected_where_its_value_is_used() {
    let assign = |body: &str| {
        format!("{DECLARED}function f(n: Named, o: Optional, q: Q): void {{ {body} }}\n")
    };
    rejected(
        &assign("const r = Object.assign({ a: 1 }, n); console.log(r.m());"),
        INTERFACE,
        "n",
        &["interface `Named`", "`m`"],
    );
    for body in [
        "Object.assign({ a: 1 }, n);",
        "console.log(Object.assign({ a: 1 }, o).x);",
        "console.log(Object.assign(q, n).m());",
    ] {
        accepted(&assign(body));
    }
}

#[test]
fn a_copy_beside_an_error_of_typescripts_within_it_has_that_error_alone() {
    let found = found("function f<T>(t: T): unknown { return { ...(t, missing) }; }\n");
    assert!(
        found.iter().all(|one| !one.1.starts_with("STC")),
        "{found:#?}"
    );
    let found = self::found("function f<T>(t: T): unknown { return { a: missing, ...t }; }\n");
    assert_eq!(
        found.iter().map(|one| one.0.as_str()).collect::<Vec<_>>(),
        ["missing", "...t"],
    );
}

#[test]
fn the_value_of_an_object_assign_is_of_what_it_is() {
    // O-215 to O-217, by the errors of its uses.
    let assign = |body: &str| {
        format!(
            "{DECLARED}function f(q: Q, xs: number[], flag: boolean, text: string, o: {{ b: number }} | undefined, e: Error): void {{ {body} }}\n"
        )
    };
    for (body, message) in [
        (
            "console.log(Object.assign({}, q).m());",
            "Property 'm' does not exist",
        ),
        (
            "const p: Q = Object.assign({}, q); console.log(p);",
            "Property 'm' is missing",
        ),
        (
            "console.log(Object.assign({}, xs).length);",
            "Property 'length' does not exist",
        ),
        (
            "console.log(Object.assign({}, e).message);",
            "Property 'message' does not exist",
        ),
        (
            "const b: number = Object.assign({ a: 1 }, o).b; console.log(b);",
            "Type 'number | undefined' is not assignable",
        ),
        (
            "const r: { b: number } = Object.assign({}, o); console.log(r);",
            "is not assignable to type '{ b: number; }'",
        ),
        (
            "const s: string = Object.assign({ a: 1 }, text);",
            "is not assignable to type 'string'",
        ),
    ] {
        let found = found(&assign(body));
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(message)),
            "{body}\n{found:#?}"
        );
    }
    for body in [
        "console.log(Object.assign({}, q).x);",
        "console.log(Object.assign(q, { x: 2, y: 1 }).m());",
        "console.log(Object.assign({}, xs)[0]);",
        "console.log(Object.assign({ a: 1 }, flag && { b: 2 }).a);",
        "console.log(Object.assign({ a: 1 }, text).a);",
        "console.log(Object.assign({ a: 1 }, o).a, Object.assign({ a: 1 }, o).b ?? 0);",
        // (The type of the spread `{ a: 1, ...o }`: one object type.)
        "const r: { a: number; b?: number } = Object.assign({ a: 1 }, o); r.a = 2; console.log(r);",
        "const r: { b: number } = Object.assign({}, o, { b: 1 }); console.log(r);",
        "const s: { a: number } = Object.assign({ a: 1 }, null, undefined); console.log(s);",
    ] {
        accepted(&assign(body));
    }
}

#[test]
fn an_element_of_a_tuple_that_may_add_nothing_is_read_off_the_value() {
    // Each of the tuple's elements is optional (I-1359), as an array's is
    // by its index.
    let of = |body: &str| {
        format!(
            "function f(t: [number, string] | undefined, o: [number, string?] | null, d: readonly [number, string] | undefined, e: [] | undefined, xs: number[] | undefined, i: number): void {{ {body} }}\n"
        )
    };
    for body in [
        "const r = Object.assign({ z: 1 }, t); const a: number | undefined = r[0]; const b: string | undefined = r[1]; console.log(a, b, r.z);",
        "const r = Object.assign({ z: 1 }, t); if (r[1] !== undefined) { console.log(r[1].toUpperCase()); }",
        "console.log(Object.assign({ z: 1 }, o)[1] ?? \"\");",
        "console.log(Object.assign({ z: 1 }, d)[i] ?? \"\");",
        "console.log(Object.assign({ z: 1 }, e).z);",
        "console.log(Object.assign({ z: 1 }, xs)[0] ?? 0);",
        "const r = Object.assign({ z: 1 }, t, { q: 2 }); console.log(r[0] ?? r.q);",
    ] {
        accepted(&of(body));
    }
    for (body, message) in [
        (
            "const a: number = Object.assign({ z: 1 }, t)[0]; console.log(a);",
            "Type 'number | undefined' is not assignable to type 'number'",
        ),
        (
            "console.log(Object.assign({ z: 1 }, t)[1].length);",
            "possibly 'undefined'",
        ),
        (
            "console.log(Object.assign({ z: 1 }, t)[\"2x\"]);",
            "implicitly has an 'any' type",
        ),
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(message)),
            "{body}\n{found:#?}"
        );
    }
}

#[test]
fn an_element_read_by_an_index_is_the_arrays_or_the_members_so_named() {
    // The value keeps the target's own element, or an earlier source's, where
    // the array has none (I-1736).
    let of = |body: &str| {
        format!(
            "class P {{ x = 1; 7(): string {{ return \"\"; }} }}\nfunction f(xs: number[] | undefined, ys: number[], t: [number, number] | undefined, m: Record<string, number>, i: number, k: string, p: P): void {{ {body} }}\n"
        )
    };
    for body in [
        "const a: number | boolean | undefined = Object.assign({ 0: true, z: \"a\" }, xs)[i]; console.log(a);",
        "const a: number | boolean | undefined = Object.assign({ 0: true }, ys)[i]; console.log(a);",
        "const a: number | boolean | undefined = Object.assign({ 5: true }, t)[i]; console.log(a);",
        "const a: number | string | undefined = Object.assign({}, { 1: \"s\" }, ys)[i]; console.log(a);",
        // An element of the target that may be absent adds its type alone.
        "const o: { 0?: string } = {}; const a: number | string | undefined = Object.assign(o, ys)[i]; console.log(a);",
        // Names no index reads, a member of the same type, a method, which
        // is no own property: the array's type alone.
        "const a: number | undefined = Object.assign({ z: \"a\", \"1x\": \"b\" }, xs)[i]; console.log(a);",
        "const a: number | undefined = Object.assign({ 0: 1 }, xs)[i]; console.log(a);",
        "const a: number | undefined = Object.assign({}, p, xs)[i]; console.log(a);",
        // (What a `Record` gives by a key is TypeScript's, whose value may be
        // the target's: row `object-assign-record-source`.)
        "const a: number | undefined = Object.assign({ z: \"a\" }, m)[k]; console.log(a);",
    ] {
        accepted(&of(body));
    }
    for (body, held) in [
        (
            "const a: number | undefined = Object.assign({ 0: true, z: 1 }, xs)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({ 0: true, z: 1 }, ys)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({ 5: true }, t)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({}, { 1: \"s\" }, ys)[i]; console.log(a);",
            "Type 'string | number'",
        ),
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(held)),
            "{body}\n{found:#?}"
        );
    }
    // A member that a mapped type gives, or whose first value is a literal,
    // is told while the call's own type is, with nothing before it.
    for (target, parameter) in [
        ("Object.assign({}, m, xs)", "m: Readonly<{ 0: boolean }>"),
        ("Object.assign({}, m, xs)", "m: Partial<{ 0: boolean }>"),
        (
            "Object.assign({}, m, xs)",
            "m: Pick<{ 0: boolean; z: string }, 0>",
        ),
        ("Object.assign(new Q(), xs)", "m: Q"),
    ] {
        let source = format!(
            "class Q {{ 5 = true; }}\nfunction f(xs: number[], i: number, {parameter}): void {{ const r = {target}; const a: number | undefined = r[i]; console.log(a, m); }}\n"
        );
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains("Type 'number | boolean'")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_member_that_a_source_may_not_write_keeps_the_type_it_has() {
    // O-216: what may add nothing leaves the member as it is, so the type of
    // the source's is not the value's. (Of the first two TypeScript has the
    // error too.)
    let of = |body: &str| {
        format!(
            "interface S {{ user: {{ name: string }} | null; n: number }}
function f(s: S, flag: boolean, o: {{ last: string }} | undefined, m: Record<string, string>): void {{ {body} }}\n"
        )
    };
    for (body, message) in [
        (
            "console.log(Object.assign({}, s, flag && { user: { name: \"x\" } }).user.name);",
            "possibly 'null'",
        ),
        (
            "const t: { k: \"a\" | \"b\" } = { k: \"a\" }; const k: \"b\" = Object.assign(t, flag && { k: \"b\" as const }).k; console.log(k);",
            "is not assignable to type '\"b\"'",
        ),
        (
            "console.log(Object.assign({ last: null as string | null }, o).last.length);",
            "possibly 'null'",
        ),
        (
            "console.log(Object.assign({}, { last: null as string | null }, o, { z: 1 }).last.length);",
            "possibly 'null'",
        ),
        (
            "const r = Object.assign({} as Record<string, number | string>, o); console.log(r.last.length);",
            "'length' does not exist",
        ),
    ] {
        let source = of(body);
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(message)),
            "{body}\n{found:#?}"
        );
    }
    for body in [
        "const r: S = Object.assign({}, s, flag && { user: { name: \"x\" } }); console.log(r);",
        "console.log(Object.assign({ last: null as string | null }, o).last ?? \"none\");",
        // One object type, which is written to.
        "const r = Object.assign({ last: \"a\", n: 1 }, o); r.n = 2; console.log(r.last.length);",
        "const r = Object.assign({}, { last: null as string | null }, { last: \"a\", n: 1 }, o); r.n = 2; console.log(r);",
        "const r = Object.assign({} as { last?: string; n: number }, o); r.n = 2; console.log(r.last ?? \"\");",
        "const r = Object.assign({ last: null as string | null, n: 1 }, o); r.n = 2; console.log(r.last ?? \"\");",
    ] {
        accepted(&of(body));
    }
}

#[test]
fn options_merged_onto_their_defaults_are_of_the_options_type() {
    // The value, returned and written to, of members of each kind; a
    // function of no written result, whose type is inferred from the call.
    for source in [
        "interface C { pos: { x: number }; done: () => void; xs: { id: number }[]; b?: string }
function f(o?: Partial<C>): C { return Object.assign({ pos: { x: 0 }, done: () => {}, xs: [{ id: 1 }] }, o); }
function g(o?: Partial<C>) { const r = Object.assign({ pos: { x: 0 }, done: () => {}, xs: [{ id: 1 }] }, o); r.pos = { x: 1 }; return r; }
const c: C = g(); console.log(f(), c);\n",
        "class C { retries = 3; name = \"x\"; m(): number { return this.retries; } }
function f(o?: Partial<C>, p?: { retries: number }): C { const c = Object.assign(new C(), p); c.name += \"k\"; console.log(o); return c; }
console.log(f().m());\n",
        "type Opt<T> = { [K in keyof T]?: T[K] };
interface C { a: number; d: { z: number } }
function f(o?: Opt<C>) { const r = Object.assign({ a: 1, d: { z: 1 } }, o); r.a = 9; return r; }
const c: C = f(); console.log(c);\n",
    ] {
        accepted(source);
    }
    // An index signature's name may be absent, as the optional member says.
    let source = "function f(m: Record<string, number | string>, o: { x?: number } | undefined): number | string { return Object.assign({}, m, o).x; }
console.log(f({}, {}));\n";
    let found = found(source);
    assert!(
        matches!(found.as_slice(), [one] if one.3.contains("undefined")),
        "{found:#?}"
    );
}

#[test]
fn an_object_assign_of_an_optional_union_is_of_each_member_or_of_none() {
    let of = |body: &str| {
        format!(
            "type A = {{ k: \"a\"; a: number }};\ntype B = {{ k: \"b\"; b: string }};
function f(u: A | B | undefined, o: {{ b: number }} | undefined): void {{ const r = Object.assign({{ z: 1 }}, u); const one = Object.assign({{ z: 1 }}, o); {body} }}\n"
        )
    };
    accepted(&of(
        "if (\"k\" in r) { console.log(r.k === \"a\" ? String(r.a) : r.b); } console.log(one.b !== undefined ? one.b + 1 : 0);",
    ));
    for (body, message) in [
        // As TypeScript types the spreads `{ z: 1, ...u }` and `{ z: 1, ...o }`.
        ("console.log(r.k);", "Property 'k' does not exist"),
        (
            "const b: number = \"b\" in one ? one.b : 0; console.log(b);",
            "Type 'number | undefined' is not assignable",
        ),
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(message)),
            "{body}\n{found:#?}"
        );
    }
}

#[test]
fn a_call_of_object_assign_in_an_optional_chain_keeps_the_chains_undefined() {
    let of = |result: &str, body: &str| {
        format!(
            "class P {{ x = 1; }}\nfunction f(o: typeof Object | undefined, b: boolean, s: {{ b: number }} | undefined): {result} {{ const t = {{ a: 1 }}; {body} }}\nconsole.log(f(Object, true, undefined));\n"
        )
    };
    for (result, body) in [
        ("number", "o?.assign(t, b && { b: 2 }); return t.a;"),
        ("number", "o?.assign(t, new P()); return t.a;"),
        ("number", "o?.assign(t, s); return t.a;"),
        ("number | undefined", "return o?.assign(t, s).a;"),
        ("number | undefined", "return o?.assign({}, new P()).x;"),
        ("number", "const r = o?.assign(t, s); return r?.b ?? 0;"),
    ] {
        accepted(&of(result, body));
    }
    for body in [
        "return o?.assign(t, s).a;",
        "const r = o?.assign({}, new P()); return r.x;",
    ] {
        let source = of("number", body);
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains("undefined")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn the_type_of_an_object_assign_asks_for_no_type_that_is_being_inferred() {
    // Members whose own inferred type has the call: a `readonly` field, a
    // field a subclass's instance is related by, and an accessor.
    for source in [
        "class Item { readonly id = 1; readonly size = Object.keys(Object.assign({}, last)).length; }
let last: Item | null = null;
const i = new Item(); last = i; console.log(i.size + new Item().size);\n",
        "class A { a = 1; n = Object.keys(Object.assign({ a: 2, n: 3 }, A.first())).length; static first(): A { return new B(); } }
class B extends A {}
console.log(A);\n",
        "class A { a = 1; get k() { return Object.keys(Object.assign({ a: 2, k: 3 }, this)).length; } }
console.log(new A().k);\n",
        // Of a source that may add nothing, beside an argument that has its
        // member: a member whose written type asks for the call's.
        "class T { a = 1; n = Object.keys(Object.assign({ n: 2 }, T.g())).length; static g(): { n: T[\"n\"] } | undefined { return undefined; } }
console.log(new T().n);\n",
        "function count(o?: { n: ReturnType<typeof count> }) { return Object.keys(Object.assign({ n: 0 }, o)).length; }
console.log(count() + count({ n: count() }));\n",
        "interface Opts { parent: ReturnType<typeof node> | null; name: string }
function node(o?: Opts) { return Object.assign({ name: \"\", parent: null as object | null }, o); }
console.log(node().name + node({ parent: node(), name: \"q\" }).name);\n",
    ] {
        let found = found(source);
        assert!(
            found.iter().all(|one| one.1.is_empty()),
            "{source}\n{found:#?}"
        );
    }
    // A mapped type, whose members' names ask for the template's. (Its type
    // has itself in it, which the lowering does not reach yet.)
    let source = "function none(): { [K in \"a\"]: typeof all } | null { return null; }
const all = Object.assign({ a: 1 as unknown }, none());
console.log(all);\n";
    let found = found(source);
    assert!(
        matches!(found.as_slice(), [one] if one.1 == "STC0025"),
        "{found:#?}"
    );
}

#[test]
fn an_object_assign_of_a_union_is_compared_by_its_whole_members() {
    let of = |body: &str| {
        format!(
            "type R = {{ ok: true; v: number }} | {{ ok: false; e: string }};\nfunction f(r: R, over: R, part: {{ ok: false }}, m: {{ ok: true; v: number }}): void {{ console.log({body}); }}\n"
        )
    };
    for body in [
        "Object.assign({}, r, over)",
        "Object.assign(r, over)",
        "Object.assign(r, { ...r })",
        "Object.assign(r, m)",
        "Object.assign(r, { ok: false, e: \"x\" })",
        "Object.assign({ n: 1 }, r, { ok: true as const, v: 2 })",
    ] {
        accepted(&of(body));
    }
    // A part of one is a write through a union (O-25), as `r.ok = false`.
    rejected(
        &of("Object.assign(r, part)"),
        ASSIGN,
        "part",
        &["onto `r`, of a union, of which one member's `ok` is `true`"],
    );
}

#[test]
fn a_value_its_place_would_type_is_no_misfit_of_an_object_assign() {
    // TypeScript infers a call's type arguments, and a function's return
    // type, without the target's type: what the two may share is accepted.
    let of = |body: &str| {
        format!(
            "function none<T>(): T[] {{ return []; }}
type Kind = {{ k: \"a\" | \"b\" }};
function plain(): {{ k: string }} {{ return {{ k: \"a\" }}; }}
interface U {{ m: Map<string, number>; xs: string[]; ks: Kind[]; ls: {{ id: number; label?: string }}[]; s: Set<\"a\" | \"b\">; f: () => Kind; one: Kind; k: \"a\" | \"b\"; }}
function f(u: U, ids: number[], text: string, c: boolean): void {{ {body}; }}\n"
        )
    };
    for body in [
        "Object.assign(u, { m: new Map(), xs: none() })",
        "Object.assign(u, { \"m\": c ? new Map() : new Map() })",
        "Object.assign(u, { ks: ids.map(() => ({ k: \"a\" })), ls: ids.map((id) => ({ id })) })",
        "Object.assign(u, { s: new Set([\"a\", \"b\"]) })",
        "Object.assign(u, { f() { return { k: \"b\" }; } })",
        "Object.assign(u, { f: () => ({ k: \"b\" }) })",
        "Object.assign(u, { k: \"a\", one: Object.assign({}, { k: \"b\" }) })",
        "Object.assign(u, Object.assign({}, { k: \"b\" }))",
    ] {
        accepted(&of(body));
    }
    for (body, at, property) in [
        (
            "Object.assign(u, { xs: ids.map((id) => id) })",
            "{ xs: ids.map((id) => id) }",
            "`xs`",
        ),
        (
            "Object.assign(u, { m: new Set([1]) })",
            "{ m: new Set([1]) }",
            "`m`",
        ),
        // Beside a call that is typed so, and of a call with no type
        // arguments to infer.
        (
            "Object.assign(u, { m: new Map(), k: text })",
            "{ m: new Map(), k: text }",
            "`k`",
        ),
        (
            "Object.assign(u, { one: plain() })",
            "{ one: plain() }",
            "`one`",
        ),
    ] {
        rejected(&of(body), ASSIGN, at, &[property]);
    }
}

#[test]
fn each_source_of_an_object_assign_is_compared_however_it_is_passed() {
    let of = |body: &str| {
        format!(
            "interface U {{ name: string }}\nfunction f(u: U, ps: {{ name: number }}[], pair: [U, {{ name: number }}], us: U[]): void {{ {body}; }}\n"
        )
    };
    for (body, at) in [
        (
            "Object.assign(u, { a: 1 }, { b: 1 }, { c: 1 }, { name: 5 })",
            "{ name: 5 }",
        ),
        ("Object.assign(u, ...ps)", "...ps"),
        ("Object.assign(u, ...pair)", "...pair"),
        ("Object.assign(...pair)", "...pair"),
    ] {
        rejected(
            &of(body),
            ASSIGN,
            at,
            &["`name`", "`number`", "as `string`"],
        );
    }
    for body in [
        "Object.assign(u, { a: 1 }, { b: 1 }, { c: 1 }, { name: \"x\" })",
        "Object.assign(u, ...us)",
    ] {
        accepted(&of(body));
    }
}

#[test]
fn the_repair_of_an_object_assign_names_a_spread_where_one_gives_both() {
    let help = |source: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        diagnostics[0].help.join("\n")
    };
    let spread = "{ ...target, ...source }";
    assert!(
        help("function f(a: { v: number }, b: { v: string }): void { Object.assign(a, b); }\n")
            .contains(spread)
    );
    for source in [
        "class C { v = 1; constructor(init: { v: string }) { Object.assign(this, init); } }\n",
        "function f(xs: number[], ys: string[]): void { Object.assign(xs, ys); }\n",
        "interface H { v: number; go(): void; }\nfunction f(h: H, p: { v: string }): void { Object.assign(h, p); }\n",
    ] {
        let help = help(source);
        assert!(help.contains("assign a value of type"), "{help}");
        assert!(!help.contains(spread), "{help}");
    }
}

#[test]
fn an_object_assign_of_many_optional_sources_is_typed_in_bounded_time() {
    let mut source = String::from("function f(");
    for index in 0..60 {
        write!(source, "o{index}: {{ b{index}: number }} | undefined, ").unwrap();
    }
    source.push_str("): object {\n  const c0 = Object.assign({}, o0, o1, o2);\n");
    for index in 1..20 {
        let (last, first) = (index - 1, index * 3);
        writeln!(
            source,
            "  const c{index} = Object.assign(c{last}, o{first}, o{}, o{});",
            first + 1,
            first + 2
        )
        .unwrap();
    }
    source.push_str("  return c19;\n}\n");
    let start = Instant::now();
    accepted(&source);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn many_copies_are_decided_in_bounded_time() {
    let time = |count: usize| {
        let mut source = String::new();
        for index in 0..count {
            writeln!(
                source,
                "class C{index} {{ x = {index}; m{index}(): number {{ return 1; }} same(): number {{ return {index}; }}
  copy(v: Readonly<this>): number {{ const {{ x, ...r }} = v; return x + Object.keys(r).length; }} }}
type O{index} = {{ m{index}: () => string; x: number }};
interface I{index} {{ x: number; f{index}: number }}
function f{index}<T extends I{index}>(o: O{index}, i: I{index}, t: T): void {{
  const {{ x, ...r }} = t;
  console.log({{ ...o }}, {{ ...i }}, {{ ...t }}, x, r);
  Object.assign(i, {{ x: 1 }}, {{ f{index}: 2 }});
}}"
            )
            .unwrap();
        }
        let start = Instant::now();
        let found = found(&source);
        let elapsed = start.elapsed();
        assert_eq!(found.len(), count, "{:#?}", found.last());
        elapsed
    };
    let small = time(100);
    let large = time(400);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn copies_nested_deep_and_of_wide_types_are_decided_in_bounded_time() {
    let start = Instant::now();
    // Each literal in the one before it.
    let mut nested = "v".to_string();
    for _ in 0..200 {
        nested = format!("{{ ...{nested}, a: 1 }}");
    }
    accepted(&format!(
        "function f<T extends {{ x: number }}>(v: T): void {{ console.log({nested}); }}\n"
    ));
    // A wide union of wide types, and as wide a source of an assign.
    let members: Vec<String> = (0..200)
        .map(|index| format!("{{ k: {index}; p{index}: number }}"))
        .collect();
    let fields: String = (0..2_000).fold(String::new(), |mut fields, index| {
        write!(fields, "q{index}: number; ").unwrap();
        fields
    });
    accepted(&format!(
        "type U = {};\ninterface W {{ {fields} }}\nfunction f(u: U, a: W, b: W): void {{ console.log({{ ...u }}); Object.assign(a, b, b, b); }}\n",
        members.join(" | ")
    ));
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}
