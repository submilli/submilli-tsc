//! The rules after the check of the copies TypeScript types as more than
//! JavaScript makes (PRF-061, `copy_rules`): spreads into an object literal,
//! object rests and `Object.assign`, through the API. TypeScript accepts each
//! rejected program (`rules_in_both_modes`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{
    FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Sources,
};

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
const INDEX_SOURCE: (&str, &str) = ("STC0175", "object-assign-index-source");
const INFERRED_SOURCE: (&str, &str) = ("STC0175", "object-assign-inferred-source");
const HELD_SOURCE: (&str, &str) = ("STC0037", "object-assign-held-instance");
const INTERFACE_PROPERTY: (&str, &str) = ("STC0037", "interface-function-property-spread");
const SUBCLASS: (&str, &str) = ("STC0173", "built-in-subclass-spread");
const REST: (&str, &str) = ("STC0037", "instance-rest");
const BUILT_IN_REST: (&str, &str) = ("STC0173", "instance-rest");
const OF_BUILT_IN: (&str, &str) = ("STC0173", "built-in-interface-copy");
const GIVEN_BUILT_IN: (&str, &str) = ("STC0037", "object-assign-parameter-built-in");
const OVER_BUILT_IN: (&str, &str) = ("STC0037", "object-assign-of-built-in-interface");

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
        "const { m, c, ...r } = v; console.log(typeof m, c, r);",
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
        "class C { v = 1; constructor(init: Partial<Omit<C, \"with\">>) { Object.assign(this, init); }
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

/// Beside row `method-write-by-call`'s error (O-595).
#[test]
fn an_object_assign_of_another_type_onto_a_method_has_both_rows_errors() {
    let source = format!("{DECLARED}function f(q: Q): void {{ Object.assign(q, {{ m: 1 }}); }}\n");
    let both: Vec<_> = found(&source)
        .into_iter()
        .map(|(at, code, row, _)| (at, code, row))
        .collect();
    assert_eq!(
        both,
        [ASSIGN, ("STC0078", "method-write-by-call")].map(|(code, row)| (
            "{ m: 1 }".to_string(),
            code.to_string(),
            row.to_string()
        ))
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
        "const held = { x: 2 }; console.log(Object.assign(q, held).m());",
    ] {
        accepted(&assign(body));
    }
    // Onto a class's method, it may write one (row `method-write-by-call`).
    rejected(
        &assign("console.log(Object.assign(q, n).m());"),
        ("STC0078", "method-write-by-call"),
        "n",
        &["the method 'm' of 'q'"],
    );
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
    // the array has none (I-1736). Each has an element that takes the array's
    // (row `object-assign-index-source`, O-581).
    let of = |body: &str| {
        format!(
            "class P {{ x = 1; 7(): string {{ return \"\"; }} }}\nfunction f(xs: number[] | undefined, ys: number[], t: [number, number] | undefined, i: number, p: P): void {{ {body} }}\n"
        )
    };
    for body in [
        "const a: number | boolean | undefined = Object.assign({ 0: true, 9: 1, z: \"a\" }, xs)[i]; console.log(a);",
        "const a: number | boolean | undefined = Object.assign({ 0: true, 9: 1 }, ys)[i]; console.log(a);",
        "const a: number | boolean | undefined = Object.assign({ 5: true, 9: 1 }, t)[i]; console.log(a);",
        "const a: number | string | undefined = Object.assign({}, { 1: \"s\", 9: 1 }, ys)[i]; console.log(a);",
        // An element of the target that may be absent adds its type alone.
        "const o: { 0?: string; 9?: number } = {}; const a: number | string | undefined = Object.assign(o, ys)[i]; console.log(a);",
        // Names no index reads, a member of the same type, a method, which
        // is no own property: the array's type alone.
        "const a: number | undefined = Object.assign({ z: \"a\", \"1x\": \"b\" }, xs)[i]; console.log(a);",
        "const a: number | undefined = Object.assign({ 0: 1 }, xs)[i]; console.log(a);",
        "const a: number | undefined = Object.assign({}, p, xs)[i]; console.log(a);",
    ] {
        accepted(&of(body));
    }
    for (body, held) in [
        (
            "const a: number | undefined = Object.assign({ 0: true, 9: 1, z: 1 }, xs)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({ 0: true, 9: 1, z: 1 }, ys)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({ 5: true, 9: 1 }, t)[i]; console.log(a);",
            "Type 'number | boolean'",
        ),
        (
            "const a: number | undefined = Object.assign({}, { 1: \"s\", 9: 1 }, ys)[i]; console.log(a);",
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
        (
            "Object.assign({}, m, xs)",
            "m: Readonly<{ 0: boolean; 9: number }>",
        ),
        (
            "Object.assign({}, m, xs)",
            "m: Partial<{ 0: boolean; 9: number }>",
        ),
        (
            "Object.assign({}, m, xs)",
            "m: Pick<{ 0: boolean; 9: number; z: string }, 0 | 9>",
        ),
        ("Object.assign(new Q(), xs)", "m: Q"),
    ] {
        let source = format!(
            "class Q {{ 5 = true; 9 = 1; }}\nfunction f(xs: number[], i: number, {parameter}): void {{ const r = {target}; const a: number | undefined = r[i]; console.log(a, m); }}\n"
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

#[test]
fn a_rest_of_a_value_that_may_be_an_instance_is_rejected() {
    // O-578: the rules of O-169 and O-182, at a rest.
    let of = |generics: &str, ty: &str, body: &str| {
        format!("{DECLARED}function f{generics}(v: {ty}): void {{ {body} }}\n")
    };
    let rest = "const { x, ...r } = v; console.log(x, r);";
    for (generics, ty, parts) in [
        ("", "Named", ["interface `Named`", "`m`"]),
        ("", "Sub", ["interface `Sub`", "`m`"]),
        ("", "Named & { q: number }", ["interface `Named`", "`m`"]),
        ("<T extends Named>", "T", ["interface `Named`", "`m`"]),
        (
            "",
            "{ x: number; m(): number }",
            ["may be a `Q`", "whose `m`"],
        ),
        ("", "Readonly<Q>", ["may be a `Q`", "whose `m`"]),
        (
            "<T extends { x: number; m: () => number }>",
            "T",
            ["may be a `Q`", "whose `m`"],
        ),
    ] {
        rejected(&of(generics, ty, rest), REST, "...r", &parts);
    }
    // The same of a property of a function type of an interface (O-579).
    rejected(
        "class Q { x = 1; m(): number { return this.x; } }\ninterface I { x: number; m: () => number; }\nfunction f(v: I): number { const { x, ...r } = v; return r.m() + x; }\nconsole.log(f(new Q()));\n",
        REST,
        "...r",
        &["may be a `Q`", "whose `m`"],
    );
    // In each form of a pattern.
    for body in [
        "let r: unknown; ({ ...r } = v); console.log(r);",
        "const { ...r } = v; console.log(r);",
        "for (const { ...r } of [v]) { console.log(r); }",
        "const [{ ...r }] = [v]; console.log(r);",
        "const g = ({ ...r }: Named): void => { console.log(r); }; g(v);",
    ] {
        rejected(&of("", "Named", body), REST, "...r", &["`m`"]);
    }
    // A member its pattern reads, by a computed key too, an optional one, and
    // a class's own type, whose methods TypeScript drops.
    for (ty, body) in [
        ("Named", "const { m, ...r } = v; console.log(typeof m, r);"),
        (
            "Named",
            "const { [\"m\"]: m, ...r } = v; console.log(typeof m, r);",
        ),
        (
            "Named",
            "const k: \"m\" | \"x\" = v.x > 1 ? \"m\" : \"x\"; const { [k]: one, ...r } = v; console.log(one, r);",
        ),
        (
            "Named",
            "let m: unknown; let r: unknown; ({ m, ...r } = v); console.log(m, r);",
        ),
        (
            "{ x: number; m(): number }",
            "const { m, ...r } = v; console.log(typeof m, r);",
        ),
        ("Optional", rest),
        ("Fields", rest),
        ("Held", rest),
        ("Q", rest),
        ("{ x: number; m: () => string }", rest),
    ] {
        accepted(&of("", ty, body));
    }
    // A second member that the pattern does not read.
    rejected(
        "class C { a(): number { return 1; } b(): number { return 2; } }\nfunction f(v: { a(): number; b(): number }): void { const { a, ...r } = v; console.log(typeof a, r); }\nf(new C());\n",
        REST,
        "...r",
        &["may be a `C`", "whose `b`"],
    );
    // A value that an object literal makes is no instance; the default of a
    // parameter is not always the value.
    accepted(&format!(
        "{DECLARED}type T = {{ x: number; m(): number }};\nconst t: T = {{ x: 1, m() {{ return 1; }} }};\nconst {{ x, ...r }} = t; console.log(x, r.m());\n"
    ));
    rejected(
        &format!(
            "{DECLARED}type T = {{ x: number; m(): number }};\nfunction f({{ x, ...r }}: T = {{ x: 1, m() {{ return 1; }} }}): void {{ console.log(x, r); }}\nf();\n"
        ),
        REST,
        "...r",
        &["may be a `Q`"],
    );
}

#[test]
fn a_rest_of_a_value_the_runtime_makes_is_rejected() {
    // O-578: the rules of O-118 and O-134, at a rest, and O-580's.
    let of = |ty: &str, body: &str| {
        format!(
            "class E2 extends Error {{ code = 1; }}\nfunction f(v: {ty}): void {{ {body} }}\nconsole.log(f);\n"
        )
    };
    for (ty, parts) in [
        ("Error", ["rest of `Error`", "none of the members"]),
        (
            "Map<string, number>",
            ["rest of `Map<string, number>`", "none of the members"],
        ),
        ("number[]", ["rest of `number[]`", "no `length` nor method"]),
        (
            "[number, string]",
            ["rest of `[number, string]`", "no `length` nor method"],
        ),
        ("E2", ["rest of `E2`", "no `message`"]),
    ] {
        rejected(
            &of(ty, "const { ...r } = v; console.log(r);"),
            BUILT_IN_REST,
            "...r",
            &parts,
        );
    }
    // The members that it may not lack are read.
    for (ty, body) in [
        (
            "Error",
            "const { name, message, ...r } = v; console.log(name, message, r);",
        ),
        (
            "E2",
            "const { name, message, ...r } = v; console.log(name, message, r.code);",
        ),
        (
            "number[]",
            "const [first, ...r] = v; console.log(first, r.length);",
        ),
    ] {
        accepted(&of(ty, body));
    }
}

#[test]
fn a_spread_of_an_interfaces_function_property_that_may_be_a_method_is_rejected() {
    let of = |interface: &str, value: &str| {
        format!(
            "class Q {{ x = 1; m(): number {{ return this.x; }} }}\ninterface I {{ {interface} }}\nfunction f(i: I): void {{ console.log({value}); }}\nconsole.log(f, new Q());\n"
        )
    };
    for interface in [
        "x: number; m: () => number;",
        "m: () => number;",
        "readonly m: () => number;",
        "readonly m: () => unknown;",
    ] {
        rejected(
            &of(interface, "{ ...i }"),
            INTERFACE_PROPERTY,
            "...i",
            &["type `I`", "may be a `Q`", "whose `m`"],
        );
    }
    // By a type parameter's bound, and of a generic interface.
    rejected(
        "class Q { x = 1; m(): number { return this.x; } }\ninterface I { m: () => number; }\nfunction f<T extends I>(i: T): void { console.log({ ...i }); }\nf(new Q());\n",
        INTERFACE_PROPERTY,
        "...i",
        &["may be a `Q`"],
    );
    rejected(
        "class Q { x = 1; m(): number { return this.x; } }\ninterface I<T> { m: () => T; }\nfunction f(i: I<number>): void { console.log({ ...i }); }\nf(new Q());\n",
        INTERFACE_PROPERTY,
        "...i",
        &["type `I<number>`", "may be a `Q`"],
    );
    // No class's instance is of the interface, or the copy may lack the
    // member; and a value that an object literal makes.
    for (interface, value) in [
        ("x: number; m: () => string;", "{ ...i }"),
        ("x: number; m?: () => number;", "{ ...i }"),
        ("other: number; m: () => number;", "{ ...i }"),
        (
            "x: number; m: () => number;",
            "{ ...({ x: 1, m: () => 2 } as I) }",
        ),
    ] {
        accepted(&of(interface, value));
    }
    // A field of a function is the instance's own.
    accepted(
        "class Q { x = 1; m = (): number => this.x; }\ninterface I { m: () => number; }\nfunction f(i: I): number { return { ...i }.m(); }\nconsole.log(f(new Q()));\n",
    );
}

#[test]
fn a_spread_of_an_instance_whose_class_extends_a_built_in_is_rejected() {
    let of = |class: &str| {
        format!(
            "class E2 extends Error {{ {class} }}\nconst o = {{ ...new E2(\"m\") }};\nconsole.log(o);\n"
        )
    };
    for (class, member) in [
        ("code = 1;", "no `message`"),
        ("override name = \"E2\";", "no `message`"),
    ] {
        rejected(
            &of(class),
            SUBCLASS,
            "...new E2(\"m\")",
            &["cannot spread `E2`", member],
        );
    }
    rejected(
        "class E2 extends Error { code = 1; }\nclass E3 extends E2 { more = 2; }\nconsole.log({ ...new E3(\"m\") });\n",
        SUBCLASS,
        "...new E3(\"m\")",
        &["cannot spread `E3`"],
    );
    // Each member that the copy's type has is the class's own field.
    accepted(&of(
        "override name = \"E2\"; override message = \"own\"; code = 1;",
    ));
    accepted("class P { v = 1; }\nclass Q extends P { w = 2; }\nconsole.log({ ...new Q() });\n");
}

#[test]
fn an_object_assign_of_an_index_signature_no_named_member_takes_is_rejected() {
    let of = |body: &str| {
        format!(
            "interface S {{ n: number; s: string }}
class C {{ #hidden = new Map<string, number>(); n = 1; size(): number {{ return this.#hidden.size; }} }}
function f(c: {{ n: number }}, s: S, o: {{ n?: number }}, none: {{}}, map: Record<string, string>, some: {{ n: number; [k: string]: number | string }}, u: Record<string, unknown>, xs: number[], t: [boolean, string], i: C, counts: Record<string, number>): void {{ {body}; }}\n"
        )
    };
    for (body, at, parts) in [
        (
            "Object.assign(c, map)",
            "map",
            &[
                "writes `[key: string]` of `map`, of type `string`, onto `c`",
                "whose `n`",
                "as `number`",
            ][..],
        ),
        ("Object.assign(c, u)", "u", &["`unknown`", "whose `n`"]),
        ("Object.assign(s, u)", "u", &["`unknown`", "whose `n`"]),
        ("Object.assign(o, map)", "map", &["whose `n`"]),
        ("Object.assign(i, map)", "map", &["onto `i`", "whose `n`"]),
        (
            "Object.assign({ n: 1 }, undefined, map)",
            "map",
            &["onto `{ n: 1 }`"],
        ),
        // An array's elements, onto the target's own (I-2066 (1)).
        (
            "Object.assign({ 0: true }, xs)",
            "xs",
            &[
                "writes `[key: number]` of `xs`",
                "whose `0`",
                "as `boolean`",
            ],
        ),
        // A text that may name an array's element.
        (
            "Object.assign(xs, map)",
            "map",
            &["onto `xs`", "whose `[key: number]`", "as `number`"],
        ),
        (
            "Object.assign(t, u)",
            "u",
            &["onto `t`", "whose `0`", "as `boolean`"],
        ),
        // A computed key that may be any name.
        (
            "Object.assign(c, { [s.s]: \"x\" })",
            "{ [s.s]: \"x\" }",
            &["whose `n`"],
        ),
    ] {
        rejected(&of(body), INDEX_SOURCE, at, parts);
    }
    for body in [
        // A member takes it (the decision's own test).
        "Object.assign(s, map)",
        "Object.assign(none, map)",
        "Object.assign({}, map)",
        "Object.assign(map, map)",
        // An element takes it; an array's `length` and methods are asked of no key.
        "Object.assign(xs, counts)",
        "Object.assign([s.s], map)",
        // What the source names itself it writes itself.
        "Object.assign(c, some)",
        // No name of the target's is an index.
        "Object.assign(c, xs)",
        // A tuple's elements by their names; none past them.
        "Object.assign({ 0: true, 1: \"a\", 5: 1 }, t)",
        "Object.assign(s, { [s.s]: 5 })",
    ] {
        accepted(&of(body));
    }
    // Past the elements that a tuple names itself. (The feature `tuple-rest`
    // is off.)
    for (target, is_rejected) in [
        ("{ 0: true, 4: 1 }", true),
        ("{ 0: true, 4: \"a\" }", false),
    ] {
        let source = format!(
            "function f(tail: [boolean, ...string[]]): void {{ Object.assign({target}, tail); }}\n"
        );
        let found = found(&source);
        assert_eq!(
            found
                .iter()
                .any(|one| one.2 == INDEX_SOURCE.1 && one.3.contains("whose `4`")),
            is_rejected,
            "{source}\n{found:#?}"
        );
    }
    // A key whose type says which members it names.
    accepted(
        "interface S { n: number; s: string }
function set<K extends keyof S>(s: S, key: K, value: S[K]): void { Object.assign(s, { [key]: value }); }
const s: S = { n: 1, s: \"a\" }; set(s, \"n\", 2); console.log(s.n);\n",
    );
    rejected(
        "interface S { n: number; b: boolean }
function set<K extends keyof S>(s: S, key: K, value: string): void { Object.assign(s, { [key]: value }); }
console.log(set);\n",
        INDEX_SOURCE,
        "{ [key]: value }",
        &["whose `n`"],
    );
}

#[test]
fn an_object_assign_of_a_held_instance_is_rejected_where_its_value_is_used() {
    let of = |body: &str| {
        format!(
            "{DECLARED}interface I {{ x: number; m: () => number }}\nfunction f(p: Readonly<Q>, o: {{ m: () => number }}, i: I, n: {{ m: () => string }}, q: Q): void {{ {body} }}\n"
        )
    };
    for (body, at) in [
        ("console.log(Object.assign({}, p).m());", "p"),
        ("console.log(Object.assign({}, o).m());", "o"),
        ("console.log(Object.assign({}, i).m());", "i"),
        (
            "const r = Object.assign({ a: 1 }, { b: 2 }, o); console.log(r.a);",
            "o",
        ),
    ] {
        rejected(&of(body), HELD_SOURCE, at, &["may be a `Q`", "whose `m`"]);
    }
    for body in [
        // The value goes nowhere, the target has the member, or no class's
        // instance is of the type.
        "Object.assign({}, o);",
        "const t: { m: () => number } = { m: () => 1 }; console.log(Object.assign(t, o).m());",
        "console.log(Object.assign({}, n).m());",
        "const l: I = { x: 1, m: () => 1 }; console.log(Object.assign({}, l).m());",
        // Of the class's own type the call's type says it (O-217).
        "console.log(Object.assign({}, q).x);",
    ] {
        accepted(&of(body));
    }
    // The target has the method: the call writes it, by the row of that alone.
    rejected(
        &of("console.log(Object.assign(q, o).m());"),
        ("STC0078", "method-write-by-call"),
        "o",
        &["the method 'm' of 'q'"],
    );
    // A second method, which the target has not.
    rejected(
        "class C { a(): number { return 1; } b(): number { return 2; } }\nfunction f(v: { a: () => number; b: () => number }): number { return Object.assign({ a: (): number => 1 }, v).b(); }\nconsole.log(f(new C()));\n",
        HELD_SOURCE,
        "v",
        &["may be a `C`", "whose `b`"],
    );
}

#[test]
fn an_object_assign_of_a_type_parameters_value_is_judged_by_what_the_calls_give() {
    let class = "class P { x = 1; m(): number { return 2; } private p(): number { return 1; } }\nclass F { x = 1; private p(): number { return this.x; } q(): number { return this.p(); } }\nclass Plain { x = 1; }\n";
    for (source, at) in [
        (
            "function g<T extends object>(t: T) { return Object.assign({}, t); }\ng(new P()).m();\n",
            "t",
        ),
        (
            "function merge<T extends object, U>(t: T, u: U): T & U { return Object.assign(t, u); }\nconsole.log(merge({}, new P()));\n",
            "u",
        ),
        // By another generic function, and by a class's type parameter.
        (
            "function g<T extends object>(t: T) { return Object.assign({}, t); }\nfunction h<U extends object>(u: U) { return g(u); }\nconsole.log(h(new P()));\n",
            "t",
        ),
        (
            "class Box<T extends object> { v: T; constructor(v: T) { this.v = v; } copy(): T { return Object.assign({}, this.v); } }\nconsole.log(new Box(new P()).copy());\n",
            "this.v",
        ),
        (
            "class Box<T extends object> { v: T; constructor(v: T) { this.v = v; } with<U extends object>(u: U) { return Object.assign({}, u); } }\nconsole.log(new Box({ a: 1 }).with(new P()));\n",
            "u",
        ),
        (
            "function g<T extends { x: number }>(t: T) { return Object.assign({}, t); }\nconsole.log(g<P | Plain>(new P()));\n",
            "t",
        ),
    ] {
        rejected(
            &format!("{class}{source}"),
            HELD_SOURCE,
            at,
            &["a call gives it a `P`", "whose `m`"],
        );
    }
    for source in [
        // Given objects and an instance of fields alone; the target an
        // instance; and a bound that the call's type is read by.
        "function merge<T extends object, U>(t: T, u: U): T & U { return Object.assign(t, u); }\nconsole.log(merge({ a: 1 }, { b: 2 }).b, merge(new P(), new Plain()).m());\n",
        "function g<T extends P>(t: T) { return Object.assign({}, t); }\nconsole.log(g(new P()).x);\n",
        // A type parameter that nothing gives an instance.
        "function g<T extends object>(t: T) { return Object.assign({}, t); }\nfunction h<T extends object>(t: T): T { return t; }\nconsole.log(g({ m: () => 1 }).m(), h(new P()).m());\n",
    ] {
        accepted(&format!("{class}{source}"));
    }
}

#[test]
fn an_object_assign_of_a_call_that_may_give_none_is_rejected() {
    // O-594: of a call's property that may be `undefined` or `null` alone.
    let of = |body: &str| {
        format!(
            "interface P {{ id: number }}
interface U {{ cur: P; n: number; k: \"a\" | \"b\"; m: Map<string, number>; may: P | undefined; or?: P; xs: string[]; f: () => string }}
function id<T>(t: T): T {{ return t; }}
function made<T>(): T | undefined {{ return undefined; }}
function parsed<T>(text: string): T {{ return JSON.parse(text) as T; }}
function either<T>(a: T, b: T): T {{ return a ?? b; }}
function f(u: U, ps: P[], m: Map<string, number>, text: string, s: (string | null)[], c: boolean, p: P | null): void {{ {body}; }}\n"
        )
    };
    for (body, at, parts) in [
        (
            "Object.assign(u, { cur: ps.find((p) => p.id === 9) })",
            "{ cur: ps.find((p) => p.id === 9) }",
            &["writes `cur`", "`P | undefined`", "as `P`"][..],
        ),
        (
            "Object.assign(u, { n: m.get(\"q\") })",
            "{ n: m.get(\"q\") }",
            &["writes `n`", "`number | undefined`"],
        ),
        (
            "Object.assign(u, { m: c ? new Map() : null })",
            "{ m: c ? new Map() : null }",
            &["writes `m`", "| null`"],
        ),
        (
            "Object.assign(u, { cur: id(p) })",
            "{ cur: id(p) }",
            &["writes `cur`", "`P | null`"],
        ),
        (
            "Object.assign(u, { cur: made() })",
            "{ cur: made() }",
            &["writes `cur`"],
        ),
        (
            "Object.assign(u, id({ cur: p }))",
            "id({ cur: p })",
            &["writes `cur`", "`P | null`"],
        ),
    ] {
        rejected(&of(body), INFERRED_SOURCE, at, parts);
    }
    for body in [
        // The member may be `undefined` too.
        "Object.assign(u, { may: ps.find((p) => p.id === 9) })",
        "Object.assign(u, { or: ps.find((p) => p.id === 9) })",
        // Tested, or with a value in its place.
        "Object.assign(u, { cur: ps.find((p) => p.id === 9) ?? { id: 0 } })",
        // What the place's type gives a call it infers.
        "Object.assign(u, { cur: parsed(text) })",
        // Of any other property TypeScript's behavior is kept.
        "Object.assign(u, { k: id(text) })",
        "Object.assign(u, { xs: s.map((x) => x) })",
        "Object.assign(u, { m: new Map() })",
    ] {
        accepted(&of(body));
    }
}

#[test]
fn a_key_read_off_an_object_assign_of_a_record_is_of_the_members_it_names() {
    // O-596, by the errors of its uses.
    let of = |body: &str| {
        format!(
            "class Q {{ x = 1; s = \"a\"; m(): number {{ return 1; }} }}\nfunction f(m: Record<string, number>, o: Record<string, number> | undefined, t: {{ z: string; n: number; o?: boolean }}, q: Q, k: string): void {{ {body} }}\n"
        )
    };
    for (body, held) in [
        (
            "const a: number = Object.assign(t, m)[k]; console.log(a);",
            "string | number | boolean",
        ),
        (
            "const a: number = Object.assign({ z: \"a\", n: 1 }, o)[k]; console.log(a);",
            "string | number",
        ),
        (
            "const a: number = Object.assign({}, { z: \"a\", n: 1 }, m)[k]; console.log(a);",
            "string | number",
        ),
        // The value is the target itself, with its methods; a source's are left.
        (
            "const a: number = Object.assign(q, m)[k]; console.log(a);",
            "string | number | (() => number)",
        ),
        (
            "const a: number = Object.assign({}, q, m)[k]; console.log(a);",
            "string | number",
        ),
        // A template's key, and a signature of numbers of the target.
        (
            "const u: Record<`a${string}`, number> = { ab: 1 }; const a: number = Object.assign({ ab: 1, ac: \"s\", b: true }, u)[`a${k}`]; console.log(a);",
            "string | number",
        ),
        (
            "const u: { [k: number]: number | string; a: number } = { a: 1 }; const w: Record<string, number> = {}; const a: number = Object.assign(u, w)[k]; console.log(a);",
            "string | number",
        ),
        (
            "for (const key in Object.assign({ z: \"a\", n: 1 }, m)) { const a: number = Object.assign({ z: \"a\", n: 1 }, m)[key]; console.log(a); }",
            "string | number",
        ),
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.1 == "TS2322"
                && one.3.contains(&format!("Type '{held}'"))),
            "{body}\n{found:#?}"
        );
    }
    for body in [
        "const a: number | string | boolean = Object.assign(t, m)[k]; console.log(a);",
        // The members keep their types, and one of the record's own is it.
        "console.log(Object.assign(t, m).z.length, Object.assign({ n: 1 }, m)[k] + 1);",
        "const r: Record<string, number> = Object.assign({ n: 1 }, m); console.log(r);",
        // By a name that no argument has it is the record's; a key's write is
        // TypeScript's.
        "const r = Object.assign({ n: 1, z: \"a\" }, m); console.log(r.n + (r.a ?? 0)); r[k] = 2; r[k]++;",
    ] {
        accepted(&of(body));
    }
}

#[test]
fn the_value_of_an_object_assign_in_a_generic_function_is_of_the_calls_types() {
    // O-596's form of a target of a type parameter (I-2066 (2)), and the
    // types of a source that a type parameter stands in.
    let generic = "function onto<T extends object>(t: T, xs: number[]) { return Object.assign(t, xs); }
function named<T extends object>(t: T, m: Record<string, number>) { return Object.assign(t, m); }
class Box<T> { v: T; w = 1; constructor(v: T) { this.v = v; } get(): T { return this.v; } }
function boxed<T>(b: Box<T>) { return Object.assign({ a: 1 }, b); }
function listed<T>(xs: T[]) { return Object.assign({}, xs); }
function kept<T>(m: Readonly<Record<string, T>>, t: { n: number; s: T }) { return Object.assign(t, m); }
";
    let of = |body: &str| {
        format!("{generic}function f(i: number, k: string): void {{ {body} }}\nf(0, \"a\");\n")
    };
    for body in [
        "const v: number | boolean = onto({ 0: true }, [])[i]; console.log(v);",
        "const v: number = onto({ name: \"a\" }, [1])[i]; console.log(v);",
        "const v: number | string = named({ a: \"x\" }, {})[k]; console.log(v);",
        "const r = boxed(new Box(\"s\")); const v: string = r.v; console.log(v, r.w + r.a);",
        "const v: string | undefined = listed([\"a\"])[i]; console.log(v);",
        "const v: number | string = kept({ q: \"z\" }, { n: 1, s: \"a\" })[k]; console.log(v);",
    ] {
        accepted(&of(body));
    }
    for (body, held) in [
        (
            "const v: number = onto({ 0: true }, [])[i]; console.log(v);",
            "number | boolean",
        ),
        (
            "const v: number = named({ a: \"x\" }, {})[k]; console.log(v);",
            "string | number",
        ),
        (
            "const v: string = kept({ q: \"z\" }, { n: 1, s: \"a\" })[k]; console.log(v);",
            "string | number",
        ),
        (
            "const r = boxed(new Box(\"s\")); console.log(r.get());",
            "Property 'get' does not exist",
        ),
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.3.contains(held)),
            "{body}\n{found:#?}"
        );
    }
}

#[test]
fn what_is_written_by_a_key_onto_an_object_assigns_value_stays_typescripts() {
    // O-596 is of a read: a write that TypeScript rejects is no more accepted.
    let of = |body: &str| {
        format!(
            "function onto<T extends object>(t: T, xs: number[]) {{ return Object.assign(t, xs); }}
function named<T extends object>(t: T, m: Record<string, number>) {{ return Object.assign(t, m); }}
function f(m: Record<string, number>, w: Record<string, string>, xs: number[], k: string, i: number): void {{ {body} }}
console.log(f, onto, named);\n"
        )
    };
    for body in [
        "const r = Object.assign({ n: 1, z: \"a\" }, m); r[k] = \"s\";",
        "const r = named({ n: 1, z: \"a\" }, m); r[k] = \"s\";",
        "const r = onto({ 0: true, 9: 1 }, xs); r[i] = true;",
        "const r = Object.assign({ n: 1, z: \"a\" }, m); const v: Record<string, number | string> = r; console.log(v);",
    ] {
        let source = of(body);
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.1 == "TS2322"),
            "{source}\n{found:#?}"
        );
    }
    let found = found(&of(
        "const r = Object.assign({ n: 1, z: \"a\" }, m); Object.assign(r, w);",
    ));
    assert!(
        matches!(found.as_slice(), [one] if one.2 == "object-assign-member-type"),
        "{found:#?}"
    );
}

#[test]
fn a_key_read_off_an_object_assign_asks_for_no_type_that_is_inferred_from_it() {
    // TypeScript asks for no member's type at such a read, so it finds no
    // cycle: neither may the wider type.
    for source in [
        "class Q { 5 = this.g(); v = 1; g() { return this.h([1], 5); }\nh(xs: number[], i: number) { return Object.assign(this, xs)[i]; } }\nconsole.log(new Q().v);\n",
        "function made(q: Q) { return Object.assign(q, [1])[q.v]; }\nclass Q { 5 = made(this); v = 1; }\nconsole.log(new Q().v);\n",
        "class Q { a = this.g({ b: 1 }, \"b\"); g(m: Record<string, number>, k: string) { return Object.assign({}, this, m)[k]; } }\nconsole.log(new Q().a);\n",
    ] {
        accepted(source);
    }
    // Where none is being inferred, a field's inferred type and a mapped
    // type's member are asked for (I-2066 (3)).
    for source in [
        "function made() { return [1].length > 0; } class Q { 5 = made(); }\nfunction f(q: Q, xs: number[], i: number): number { return Object.assign({}, q, xs)[i]; }\nconsole.log(f(new Q(), [], 5));\n",
        "function f(o: Record<0, boolean>, xs: number[], i: number): number { return Object.assign({}, o, xs)[i]; }\nconsole.log(f({ 0: true }, [], 0));\n",
    ] {
        let found = found(source);
        assert!(
            found
                .iter()
                .any(|one| one.1 == "TS2322" && one.3.contains("number | boolean")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_wider_read_of_an_object_assigns_value_is_no_wider_write_through_a_function() {
    let of = |body: &str| {
        format!(
            "function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void {{ o[k] = v; }}
function update<T, K extends keyof T>(o: T, k: K, g: (v: T[K]) => T[K]): void {{ o[k] = g(o[k]); }}
function onto<T extends object>(t: T, m: Record<string, number>) {{ return Object.assign(t, m); }}
function f(m: Record<string, number>, k: string): void {{ const r = Object.assign({{ n: 1, z: \"a\" as string | number }}, m); {body} }}\nconsole.log(f, set, update, onto);\n"
        )
    };
    for body in [
        "set(r, k, \"s\");",
        "update(r, k, () => \"s\");",
        "set(onto({ n: 1, z: \"a\" }, m), k, \"s\");",
        "const v: (typeof r)[string] = \"s\"; console.log(v);",
    ] {
        let found = found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.1 == "TS2322" || one.1 == "TS2345"),
            "{body}\n{found:#?}"
        );
    }
    accepted(&of("set(r, k, 3); update(r, k, (v) => v + 1);"));
    // A pattern reads by a key too.
    let found = found(&of(
        "const { [k]: v } = r; const w: number = v; console.log(w);",
    ));
    assert!(
        matches!(found.as_slice(), [one] if one.3.contains("string | number")),
        "{found:#?}"
    );
    // The part of its type that says so is itself of no index signature.
    for body in [
        "const w: { [name: string]: boolean } = r; console.log(w);",
        "const w: { q?: boolean } = r; console.log(w);",
    ] {
        let found = self::found(&of(body));
        assert!(
            matches!(found.as_slice(), [one] if one.1 == "TS2322" || one.1 == "TS2559"),
            "{body}\n{found:#?}"
        );
    }
    // A union of which one member has no index signature is held as TypeScript
    // holds it.
    accepted(
        "function f(m: { [name: string]: number } | { b: number }): Record<string, number> { return Object.assign({ n: 1 }, m); }\nconsole.log(f({ b: 1 }));\n",
    );
    // The value of an array's is held at no signature of its elements alone.
    let source = "function f(t: { 5: string | number }, xs: number[]): { [n: number]: number } { return Object.assign(t, xs); }\nconsole.log(f({ 5: \"x\" }, []));\n";
    let found = self::found(source);
    assert!(
        matches!(found.as_slice(), [one] if one.1 == "TS2322"),
        "{found:#?}"
    );
}

#[test]
fn a_type_that_the_program_writes_is_no_object_assigns_value() {
    accepted(
        "type With<A, B> = A & Record<Exclude<keyof B, keyof A>, never>;
function f(u: With<{ a: \"x\"; b: number } & Record<string, number>, { a: 1 }>, w: { a: \"x\" } & Record<string, number> & Record<never, never>, k: string): number { return (u[k] ?? 0) + (w[k] ?? 0); }
console.log(f, Object.assign({ n: 1 }, {} as Record<string, number>));\n",
    );
    // Held at a written type, the function's value is TypeScript's as the
    // call's is, whatever else the program calls.
    for before in [
        "",
        "console.log(Object.assign({ z: \"a\" as string | number }, {} as Record<string, number>));\n",
    ] {
        accepted(&format!(
            "{before}const h: (t: {{ label: string | number; n: number }}, m: Record<string, number>) => Record<string, number> = Object.assign;\nconsole.log(h({{ label: 2, n: 1 }}, {{ q: 1 }})[\"q\"]);\n"
        ));
    }
}

#[test]
fn a_method_that_reads_an_object_assign_of_its_own_this_by_a_key_lowers() {
    accepted(
        "class A { x = 1; m(): number { return 1; }
onto(m: Record<string, number>, k: string) { const v = Object.assign(this, m); return v[k]; }
all(m: Record<string, number>, k: string) { return [this.onto(m, k), Object.assign(this, m)[k]]; } }
console.log(new A().onto({ b: 1 }, \"b\"));\n",
    );
}

#[test]
fn a_function_that_returns_a_read_of_an_object_assign_lowers_where_a_member_calls_it() {
    // The type of such a member would name itself: the read is TypeScript's.
    for source in [
        "class A { x = 1; m2(k: string) { return rd(this, {}, k); } }
function rd(a: A, m: Record<string, number>, k: string) { return Object.assign(a, m)[k]; }
console.log(new A().m2(\"x\"));\n",
        "class A { x = 1; get = (m: Record<string, number>, k: string) => Object.assign(this, m)[k]; }
console.log(new A().get({}, \"x\"));\n",
        "const o = { x: 1, r(k: string) { return Object.assign(o, {} as Record<string, number>)[k]; } };
console.log(o.r(\"x\"));\n",
        "class A { x = 1; go(b: B, k: string) { return b.back(this, k); } }
class B { back(a: A, k: string) { return Object.assign(a, {} as Record<string, number>)[k]; } }
console.log(new A().go(new B(), \"x\"));\n",
        "class A { x = 1; r(k: string) { return Object.assign(this, {} as Record<string, number>)[k]; } }
class B extends A { override r(k: string) { return super.r(k); } o(k: string) { return this.r(k); } }
console.log(new B().o(\"x\"));\n",
    ] {
        accepted(source);
    }
    // One whose return type is written is of the read, whatever declares it.
    let found = found(
        "function twice(n: number): number { return n * 2; }
function f(m: Record<string, number>, k: string): number { return Object.assign({ x: 1, twice }, m)[k]; }
console.log(f({}, \"x\"));\n",
    );
    assert!(
        matches!(found.as_slice(), [one] if one.1 == "TS2322"
            && one.3.contains("number | ((n: number) => number)")),
        "{found:#?}"
    );
}

#[test]
fn the_value_of_an_object_assign_is_asked_what_any_object_is() {
    // The part of its type that says how a key reads it is an object type as
    // another: it is narrowed, compared with a class and written onto.
    let of = |body: &str| {
        format!(
            "class K {{ a = 1; m(): number {{ return 1; }} }}
function f(m: Record<string, number>, xs: Map<string, number>, b: boolean): void {{ const v = Object.assign({{ z: 1 }}, m); {body} }}
f({{}}, new Map(), true);\n"
        )
    };
    for body in [
        "if (v instanceof K) { console.log(v.m()); }",
        "const w: K | typeof v = b ? new K() : v; if (w instanceof K) { console.log(w.m()); } else { console.log(w[\"z\"]); }",
        "const all: (typeof v | K)[] = [v, new K()]; console.log(all.filter((x) => x instanceof K).length);",
        "console.log(Object.assign(v, new K()).a);",
        "console.log(Object.assign(v, xs), Object.assign(v, new Error(\"x\")), Object.assign(v, /a/));",
    ] {
        accepted(&of(body));
    }
}

#[test]
fn a_type_inferred_beside_the_parts_of_an_object_assigns_value_is_typescripts() {
    let of = |body: &str| {
        format!(
            "interface Z {{ z: number }}
type R = Record<string, number>;
type Rest<X> = X extends Z & R & infer U ? U : never;
function g<T>(x: T & Z & R): T {{ return x; }}
function many<T>(x: T & Z & R): T[] {{ return [x]; }}
function f(z: Z, m: R): void {{ {body} }}
console.log(f, g, many);\n"
        )
    };
    for body in [
        "console.log(many(Object.assign(z, m)).length);",
        "const v = Object.assign(z, m); const u: Rest<typeof v> = v; console.log(u);",
    ] {
        accepted(&of(body));
    }
    let found = found(&of(
        "const v = g(Object.assign(z, m)); const w: string = v; console.log(w);",
    ));
    assert!(
        matches!(found.as_slice(), [one] if one.1 == "TS2322"
            && one.3.contains("Type 'unknown'")),
        "{found:#?}"
    );
}

#[test]
fn an_object_assign_repeated_onto_a_generic_value_keeps_its_type_small() {
    // Each call's type once doubled the one before it.
    for (first, next) in [
        ("t", "Object.assign($, m)"),
        ("t", "Object.assign($, xs)"),
        ("t", "Object.assign({}, $, m)"),
        ("t", "Object.assign($, m, $)"),
    ] {
        let mut body = format!("const v0 = {first}; ");
        for at in 1..=60 {
            let value = next.replace('$', &format!("v{}", at - 1));
            write!(body, "const v{at} = {value}; ").unwrap();
        }
        accepted(&format!(
            "function g<T extends object>(t: T, m: Record<string, number>, xs: number[]): void {{ {body} console.log(v60); }}\ng({{ a: 1 }}, {{}}, []);\n"
        ));
    }
    let nested = (0..60).fold(String::from("t"), |value, _| {
        format!("Object.assign({value}, m)")
    });
    accepted(&format!(
        "function g<T extends object>(t: T, m: Record<string, number>, k: string) {{ return {nested}[k]; }}\nconst v: string | number = g({{ a: \"x\" }}, {{}}, \"a\"); console.log(v);\n"
    ));
    // The own type of a class's value in a source, whose methods are not copied.
    accepted(
        "class A { x = 1; m(): number { return 1; }
copy(m: Record<string, number>, k: string) { return Object.assign({}, this, m)[k]; } }
const v: number = new A().copy({ b: 1 }, \"x\"); console.log(v);\n",
    );
}

#[test]
fn a_source_of_a_type_parameter_is_right_where_its_target_is_the_instance_too() {
    let class = "class P { x = 1; m(): number { return 2; } }\n";
    for source in [
        "function update<T extends object>(a: T, b: T): T { return Object.assign(a, b); }\nconsole.log(update(new P(), new P()).m());\n",
        "function merge<T extends object, U>(t: T, u: U): T & U { return Object.assign(t, u); }\nconsole.log(merge(new P(), new P()).m());\n",
        "function all<T extends { x: number }>(t: T, a: T, b: T): T { return Object.assign(t, a, b); }\nconsole.log(all(new P(), new P(), new P()).m());\n",
        "function sub<T extends object, U extends T>(t: T, u: U): T & U { return Object.assign(t, u); }\nconsole.log(sub(new P(), new P()).m());\n",
        "class Store<T extends object> { state: T; constructor(state: T) { this.state = state; } set(n: T): void { this.state = Object.assign(this.state, n); } }\nconst s = new Store(new P()); s.set(new P()); console.log(s.state.m());\n",
        // Another source that writes the method as its own.
        "function g<T extends object>(t: T) { return Object.assign({}, t, { m: (): number => 3 }); }\nconsole.log(g(new P()).m());\n",
        "const p: Readonly<P> = new P(); console.log(Object.assign({}, p, { m: (): number => 3 }).m());\n",
        // No call gives an instance: an interface's or an object type's value.
        "interface Logger { log(s: string): string }\nfunction withX<T extends object>(t: T) { return Object.assign({ x: 1 }, t); }\nconst l: Logger = { log(s: string): string { return s; } }; console.log(withX(l).log(\"a\"));\n",
        "function g<T extends object>(t: T) { return Object.assign({}, t); }\nconst o: { m: () => number } = { m: () => 1 }; console.log(g(o).m());\n",
    ] {
        accepted(&format!("{class}{source}"));
    }
    for source in [
        // One call of the two gives an instance onto a plain target.
        "function merge<T extends object>(t: T, u: T): T { return Object.assign(t, u); }\nconsole.log(merge(new P(), new P()).m(), merge<{ x: number } | P>({ x: 1 }, new P()));\n",
        "function g<U extends object>(t: object, u: Readonly<U>) { return Object.assign({}, u); }\nconsole.log(g({}, new P()).m());\n",
        "function g<U extends object>(u: U) { return Object.assign({}, u); }\nconst p: Readonly<P> = new P(); console.log(g(p).m());\n",
    ] {
        rejected(
            &format!("{class}{source}"),
            HELD_SOURCE,
            "u",
            &["a call gives it a `P`", "whose `m`"],
        );
    }
    // Another source that may be an instance as well writes no method for sure.
    for body in [
        "function f(a: Readonly<P>, b: Readonly<P>): number { return Object.assign({}, a, b).m(); }",
        "interface I { x: number; m: () => number } function f(a: I, b: I): number { return Object.assign({}, a, b).m(); }",
        "type O = { x: number; m: () => number }; function f(a: O, b: O): number { return Object.assign({}, a, b).m(); }",
        "interface I { x: number; m(): number } interface J { m(): number } function f(a: I, b: J): number { return Object.assign({}, a, b).m(); }",
        "interface I { x: number; m(): number } function f(a: I, b: I): number { return Object.assign({}, a, b).m(); }",
    ] {
        let source = format!("{class}{body}\nconsole.log(f(new P(), new P()));\n");
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one, two] if one.1 == "STC0037" && two.1 == "STC0037"),
            "{source}\n{found:#?}"
        );
    }
    // A target that may lack the method gives it to no value.
    rejected(
        &format!(
            "{class}function f(t: {{ m?: () => number }}, p: Readonly<P>): number {{ return Object.assign(t, p).m(); }}\nconsole.log(f({{}}, new P()));\n"
        ),
        HELD_SOURCE,
        "p",
        &["whose `m`"],
    );
    for source in [
        "function f(a: Readonly<P>): number { return Object.assign({}, a, { m: () => 4 }).m(); }\nconsole.log(f(new P()));\n",
        "function f(a: Readonly<P>): number { const b: { m: () => number } = { m: () => 4 }; return Object.assign({}, a, b).m(); }\nconsole.log(f(new P()));\n",
    ] {
        accepted(&format!("{class}{source}"));
    }
    // A function that gives itself a wider type of its own at each call.
    accepted(
        "function g<T extends object>(t: T, n: number): object { if (n > 0) { const r: Readonly<T> = t; return g(r, n - 1); } return Object.assign({}, t); }\nconsole.log(g({ a: 1 }, 3));\n",
    );
}

#[test]
fn a_computed_key_is_asked_of_the_members_that_it_may_name() {
    let of = |body: &str| {
        format!(
            "enum E {{ A = \"a\", B = \"b\" }}\ninterface Extra {{ a: string; b: boolean }}
function f<K extends keyof Extra>(t: {{ n: number }}, k: \"a\" | \"b\", e: E, id: string, g: K, v: Extra[K], j: \"a\" | \"n\", xs: number[]): void {{ {body}; }}\nconsole.log(f);\n"
        )
    };
    for body in [
        "Object.assign(t, { [k]: \"x\" })",
        "Object.assign(t, { [e]: \"x\" })",
        "Object.assign(t, { [`data-${id}` as const]: \"x\" })",
        "Object.assign(t, { [g]: v })",
        "Object.assign(t, { [j]: 2 })",
        "Object.assign(xs, { [k]: \"x\" })",
    ] {
        accepted(&of(body));
    }
    for (body, at) in [
        ("Object.assign(t, { [j]: \"x\" })", "{ [j]: \"x\" }"),
        ("Object.assign(t, { [id]: \"x\" })", "{ [id]: \"x\" }"),
        (
            "Object.assign({ \"data-a\": 1 }, { [`data-${id}` as const]: \"x\" })",
            "{ [`data-${id}` as const]: \"x\" }",
        ),
    ] {
        rejected(&of(body), INDEX_SOURCE, at, &["as `number`"]);
    }
}

#[test]
fn the_arguments_before_a_source_of_an_index_signature_are_one_target() {
    let of = |body: &str| {
        format!(
            "function f(m: Record<string, number>, w: Record<string, boolean>, u: {{ a: number }} | {{ a: string }}): void {{ {body} }}\nconsole.log(f);\n"
        )
    };
    accepted(&of(
        "console.log(Object.assign({ total: 1 }, { label: \"x\" }, m).total);",
    ));
    accepted(&of(
        "console.log(Object.assign({ label: \"x\" }, { total: 1 }, m).total);",
    ));
    rejected(
        &of("console.log(Object.assign({ total: 1 }, { label: \"x\" }, w).total);"),
        INDEX_SOURCE,
        "w",
        &["onto `{ total: 1 }`", "whose `total`"],
    );
    rejected(
        &of("Object.assign(u, { label: \"x\" }, m);"),
        INDEX_SOURCE,
        "m",
        &["onto `u`", "of a union", "`a` is `string`"],
    );
}

#[test]
fn a_copy_of_a_value_that_no_instance_is_of_is_accepted() {
    let of = |body: &str| {
        format!(
            "class Q {{ x = 1; m(): number {{ return 1; }} }}
interface A {{ x: number; m: () => number }}\ninterface B {{ tag: string }}\ntype T = {{ x: number; m(): number }};
function f(v: {{ m: () => number }} & {{ tag: string }}, ab: A & B, o: T, p: {{ m: () => number }} & {{ x: number }}): void {{ let x = 0; let r: {{ m(): number }} = {{ m: () => 1 }}; const t: T = {{ x: 1, m() {{ return 2; }} }}; {body} console.log(r, x); }}\nconsole.log(f, new Q());\n"
        )
    };
    for body in [
        // An object literal makes it, by an assignment and within a pattern.
        "({ x, ...r } = t);",
        "({ a: { x, ...r } } = { a: t });",
        "const { a: { x: y, ...s } } = { a: t }; console.log(y, s.m());",
        // An instance is of one part alone.
        "console.log(Object.assign({}, v).m(), { ...v }.m(), { ...ab }.m());",
        "const { tag, ...s } = v; console.log(tag, s.m());",
    ] {
        accepted(&of(body));
    }
    rejected(&of("({ x, ...r } = o);"), REST, "...r", &["may be a `Q`"]);
    rejected(
        &of("({ a: { x, ...r } } = { a: o });"),
        REST,
        "...r",
        &["may be a `Q`"],
    );
    rejected(
        &of("console.log({ ...p }.m());"),
        ("STC0037", "object-instance-spread"),
        "...p",
        &["may be a `Q`"],
    );
}

#[test]
fn a_call_within_a_propertys_call_is_inferred_again_too() {
    let of = |body: &str| {
        format!(
            "interface P {{ id: number }}\nfunction made<T>(): T | undefined {{ return undefined; }}\nfunction id<T>(t: T): T {{ return t; }}
function f(u: {{ cur: P }}, o: {{ cur: P | undefined }}): void {{ {body} }}\nconsole.log(f);\n"
        )
    };
    for value in ["made()", "id(made())", "id(id(made()))"] {
        let argument = format!("{{ cur: {value} }}");
        rejected(
            &of(&format!("Object.assign(u, {argument});")),
            ("STC0175", "object-assign-inferred-source"),
            &argument,
            &["whose `cur`"],
        );
        accepted(&of(&format!("Object.assign(o, {argument});")));
        accepted(&of(&format!(
            "Object.assign(u, {{ cur: {value} ?? {{ id: 1 }} }});"
        )));
    }
}

#[test]
fn a_method_is_looked_for_in_a_bounded_number_of_calls() {
    // Two calls in each function, whose types beside the source grow.
    let class = "class P { x = 1; m(): number { return 1; } }\n";
    let start = Instant::now();
    accepted(&format!(
        "{class}function f<T, U>(t: T, u: U, n: number): void {{ if (n <= 0) {{ return; }} const v = Object.assign({{ m: () => 2 }}, u, t); console.log(v); g(t, {{ a0: u }}, n - 1); g(t, {{ a1: u }}, n - 1); }}
function g<T, U>(t: T, u: U, n: number): void {{ if (n <= 0) {{ return; }} f(t, {{ b0: u }}, n - 1); f(t, {{ b1: u }}, n - 1); }}\nf(new P(), {{ s: 1 }}, 2);\n"
    ));
    let mut chain = format!(
        "{class}function f0<T, U>(t: T, u: U): void {{ console.log(Object.assign({{ m: () => 2 }}, u, t)); }}\n"
    );
    for at in 1..=40 {
        let next = at - 1;
        writeln!(
            chain,
            "function f{at}<T, U>(t: T, u: U): void {{ f{next}(t, {{ a{at}: u }}); f{next}(t, {{ b{at}: u }}); }}"
        )
        .unwrap();
    }
    accepted(&format!("{chain}f40(new P(), {{ s: 1 }});\n"));
    // Many copies in each function, each with a list of its own.
    let mut copies = format!("{class}function f<T, U>(t: T, u: U, n: number): void {{ ");
    for at in 0..200 {
        write!(
            copies,
            "const v{at} = Object.assign({{ m: () => 2, a{at}: 1 }}, u, t); console.log(v{at}); "
        )
        .unwrap();
    }
    copies.push_str(
        "if (n > 0) { g(t, u, n - 1); } }\nfunction g<T, U>(t: T, u: U, n: number): void { ",
    );
    for at in 0..200 {
        write!(copies, "f(t, {{ b{at}: u }}, n); ").unwrap();
    }
    accepted(&format!("{copies}}}\nf(new P(), {{ s: 1 }}, 0);\n"));
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_literal_of_many_calls_is_inferred_again_once() {
    let time = |count: usize| {
        let mut source =
            String::from("function pick<T>(): T { throw new Error(\"\"); }\ninterface Tg { ");
        for at in 0..count {
            write!(source, "p{at}: number; ").unwrap();
        }
        source.push_str("}\nfunction f(t: Tg): void { Object.assign(t, { ");
        for at in 0..count {
            write!(source, "p{at}: pick(), ").unwrap();
        }
        source.push_str("}); }\nconsole.log(f);\n");
        let start = Instant::now();
        accepted(&source);
        start.elapsed()
    };
    time(50);
    let (small, large) = (time(400), time(1600));
    assert!(
        large < small * 10 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn many_sources_and_rests_are_decided_in_bounded_time() {
    let time = |count: usize| {
        let mut source = String::from(
            "function merge<T extends object, U extends object>(t: T, u: U): T & U { return Object.assign(t, u); }\n",
        );
        for index in 0..count {
            writeln!(
                source,
                "class C{index} extends Error {{ x{index} = 1; m{index}(): number {{ return 1; }} }}
interface I{index} {{ x{index}: number; f{index}: () => string }}
function f{index}(i: I{index}, m: Record<string, number>, ps: number[], u: {{ n: number }}): void {{
  const {{ x{index}, ...r }} = i;
  const {{ name, message, ...e }} = new C{index}(\"m\");
  console.log(x{index}, r, name, message, e, {{ ...i }}, merge({{ a{index}: 1 }}, {{ b{index}: 2 }}));
  console.log(Object.assign({{ z{index}: \"a\", n: 1 }}, m), Object.assign({{}}, i));
  Object.assign(u, {{ n: ps.find((p) => p === {index}) }});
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
    let small = time(75);
    let large = time(300);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

/// The declarations of the programs of values made from a built-in's.
const FAILURES: &str = "class E2 extends Error { code = 1; }
class Named2 extends Error { kind = \"k\"; describe(): string { return this.kind; } }
interface MyErr extends Error { code: number }
interface Deeper extends MyErr { path: string }
interface OfSubclass extends E2 { path: string }
interface Said { message: string }
interface Taken extends Pick<Error, \"message\"> { code: number }
";

#[test]
fn a_copy_of_a_value_of_a_type_made_from_a_built_ins_is_rejected() {
    for ty in [
        "MyErr",
        "MyErr | undefined",
        "Deeper",
        "OfSubclass",
        "Readonly<Error>",
        "Readonly<E2>",
        "Readonly<MyErr>",
        "Pick<Error, \"message\">",
        "Readonly<Pick<Error, \"message\">>",
    ] {
        rejected(
            &format!("{FAILURES}function f(e: {ty}): void {{ console.log({{ a: 1, ...e }}); }}\n"),
            OF_BUILT_IN,
            "...e",
            &["cannot spread", "no `message`, which its type gives it"],
        );
        if !ty.contains("undefined") {
            rejected(
                &format!(
                    "{FAILURES}function f(e: {ty}): void {{ const {{ ...r }} = e; console.log(r); }}\n"
                ),
                OF_BUILT_IN,
                "...r",
                &["cannot take an object rest", "no `message`"],
            );
        }
    }
    // An array's `length`; a type parameter's value by its bound.
    rejected(
        "function f(e: Pick<number[], \"length\">): number { return { ...e }.length; }\nconsole.log(f([1]));\n",
        OF_BUILT_IN,
        "...e",
        &["`Pick<number[], \"length\">`", "no `length`"],
    );
    rejected(
        &format!(
            "{FAILURES}function f<T extends MyErr>(e: T): string {{ return {{ ...e }}.message; }}\nconsole.log(f);\n"
        ),
        OF_BUILT_IN,
        "...e",
        &["`MyErr`"],
    );
    // An interface that declares a method, or extends a type that does, is
    // O-169's.
    rejected(
        "interface Table extends Map<string, number> { id: number }\nfunction f(t: Table): void { console.log({ ...t }); }\nconsole.log(f);\n",
        INTERFACE,
        "...t",
        &["`Table`"],
    );
}

#[test]
fn a_copy_of_what_is_no_built_ins_member_is_accepted() {
    for program in [
        // An object type that only happens to be an error's.
        "function f(e: Said): string { return { ...e }.message; }",
        "function f(e: Taken): string { return { ...e }.message; }",
        "function f(e: Readonly<Said>): string { return { ...e }.message; }",
        // The members that the built-in has are left out, or may be missing.
        "function f(e: Pick<Error, \"message\">): string { const { message, ...r } = e; console.log(r); return message; }",
        "function f(e: Pick<MyErr, \"code\">): number { return { ...e }.code; }",
        "function f(e: Partial<Said>): string | undefined { return { ...e }.message; }",
        // The mapped type gives them another type.
        "function f(e: { [K in keyof Error]: boolean }): boolean { return { ...e }.message; }",
        // A literal makes the value.
        "function f(): string { const e: MyErr = { name: \"n\", message: \"m\", code: 1 }; return { ...e }.message; }",
        "function f(): string { const e: Readonly<Error> = { name: \"n\", message: \"m\" }; const { ...r } = e; return r.message; }",
        // A class's own field.
        "class Own extends Error { message = \"own\"; name = \"n\"; }\nfunction f(e: Pick<Own, \"message\">): string { return { ...e }.message; }",
    ] {
        accepted(&format!("{FAILURES}{program}\nconsole.log(f);\n"));
    }
}

/// The generic functions whose `Object.assign` the program's calls judge.
const GENERIC: &str = "function g<T extends object>(t: T) { return Object.assign({}, t); }
function view<T extends object>(t: Readonly<T>) { return Object.assign({}, t); }
function through<U extends object>(u: U) { return g(u); }
function onto<T extends object, U extends object>(t: T, u: U) { return Object.assign(t, u); }
function make(): Named { return new Q(); }
function held(): Held { return { x: 1, f: () => {} }; }
";

#[test]
fn an_object_assign_of_a_type_parameter_given_what_the_runtime_makes_is_rejected() {
    for (call, given, member) in [
        ("g([1, 2])", "number[]", "length"),
        (
            "g([1, \"a\"] as [number, string])",
            "[number, string]",
            "at",
        ),
        ("g(new Map([[\"a\", 1]]))", "Map<string, number>", "size"),
        ("g(new Error(\"m\"))", "Error", "message"),
        ("g(new E2(\"m\"))", "E2", "message"),
        ("through(new E2(\"m\"))", "E2", "message"),
        ("[new E2(\"m\")].map(g)", "E2", "message"),
    ] {
        rejected(
            &format!("{DECLARED}{FAILURES}{GENERIC}console.log({call});\n"),
            GIVEN_BUILT_IN,
            "t",
            &[
                "of a value of type `T`",
                &format!("a call gives it a `{given}`, whose `{member}`"),
            ],
        );
    }
    rejected(
        &format!("{DECLARED}{FAILURES}{GENERIC}console.log(view(new Error(\"m\")));\n"),
        GIVEN_BUILT_IN,
        "t",
        &[
            "of a value of type `Readonly<T>`",
            "a call gives it a `Error`, whose `message`",
        ],
    );
    // A class's own method is O-582's, before what the class inherits.
    rejected(
        &format!("{DECLARED}{FAILURES}{GENERIC}console.log(g(new Named2(\"m\")));\n"),
        HELD_SOURCE,
        "t",
        &["a `Named2`, whose `describe` is its class's"],
    );
    for program in [
        // The target has the members.
        "console.log(onto([1], [2]).length, onto(new Map([[\"a\", 1]]), new Map([[\"b\", 2]])).get(\"a\"));",
        // The value is dropped.
        "function save<T extends object>(t: T): void { Object.assign({}, t); }\nsave([1]);",
        // A plain object, and no call at all.
        "console.log(g({ a: 1 }).a);",
        "console.log(g);",
    ] {
        accepted(&format!("{DECLARED}{FAILURES}{GENERIC}{program}\n"));
    }
    // What the runtime makes gives another source's copy no member either.
    rejected(
        &format!(
            "{DECLARED}interface Sized {{ size: number; clear(): void }}\nfunction f(s: Sized, m: Map<string, number>): void {{ console.log(Object.assign({{}}, s, m)); }}\nconsole.log(f);\n"
        ),
        INTERFACE,
        "s",
        &["`clear`"],
    );
}

#[test]
fn a_generic_function_passed_as_a_value_is_called_with_what_its_place_takes() {
    for program in [
        "console.log([new Q()].map(g)[0]?.m());",
        "const h: (q: Q) => Q = g;\nconsole.log(h(new Q()).m());",
        "const h: <U extends object>(u: U) => U = g;\nconsole.log(h(new Q()).m());",
        "function apply(q: Q, k: (q: Q) => Q): Q { return k(q); }\nconsole.log(apply(new Q(), g).m());",
        "function pick(): (q: Q) => Q { return g; }\nconsole.log(pick()(new Q()).m());",
        "const o: { k: (q: Q) => Q } = { k: g };\nconsole.log(o.k(new Q()).m());",
        "const h = g;\nconsole.log(h(new Q()).m());",
        "const h: ((q: Q) => Q) | undefined = (g);\nconsole.log(h);",
    ] {
        rejected(
            &format!("{DECLARED}{GENERIC}{program}\n"),
            HELD_SOURCE,
            "t",
            &["a call gives it a `Q`, whose `m` is its class's"],
        );
    }
    for program in [
        "console.log([{ a: 1 }].map(g)[0]?.a);",
        "const h: (f: Fields) => { x: number } = g;\nconsole.log(h({ x: 1 }).x);",
        "const h: <U extends object>(u: U) => U = g;\nconsole.log(h({ a: 1 }).a);",
        // One that is called with fields alone.
        "console.log([{ m(): number { return 1; } }].map(g)[0]?.m());",
    ] {
        accepted(&format!("{DECLARED}{GENERIC}{program}\n"));
    }
}

#[test]
fn a_type_parameters_source_given_a_value_held_at_an_interface_is_judged_by_the_argument() {
    for (program, given, member) in [
        ("console.log(g(make()).m());", "Named", "m"),
        ("console.log(through(make()).m());", "Named", "m"),
        (
            "function f(v: { m(): number }): number { return g(v).m(); }\nconsole.log(f(new Q()));",
            "{ m(): number; }",
            "m",
        ),
        (
            "function list(): Named[] { return [new Q()]; }\nconsole.log(list().map(g)[0]?.m());",
            "Named",
            "m",
        ),
        (
            "function all<T extends object>(ts: T[]) { return ts.map((t) => Object.assign({}, t)); }\nconsole.log(all([make()])[0]?.m());",
            "Named",
            "m",
        ),
        (
            "function rest<T extends object>(...ts: T[]) { return ts.map((t) => Object.assign({}, t)); }\nconsole.log(rest(make())[0]?.m());",
            "Named",
            "m",
        ),
    ] {
        rejected(
            &format!("{DECLARED}{GENERIC}{program}\n"),
            HELD_SOURCE,
            "t",
            &[&format!(
                "a call gives it a value of type `{given}`, whose `{member}` may be its class's"
            )],
        );
    }
    for program in [
        // An object literal makes the value.
        "console.log(g({ x: 1, m(): number { return 3; } }).m());",
        "const v: Named = { x: 1, m: () => 3 };\nconsole.log(g(v).m());",
        "console.log(through({ x: 1, m(): number { return 3; } }).m());",
        "function all<T extends object>(ts: T[]) { return ts.map((t) => Object.assign({}, t)); }\nconsole.log(all([{ m(): number { return 4; } }])[0]?.m());",
        // An interface of fields alone, and one of a function that no class has
        // as a method.
        "function fields(): Fields { return { x: 1 }; }\nconsole.log(g(fields()).x);",
        "console.log(g(held()).x);",
        // The target is one too.
        "console.log(onto(make(), make()).m());",
    ] {
        accepted(&format!("{DECLARED}{GENERIC}{program}\n"));
    }
}

#[test]
fn an_object_assign_of_an_interface_over_a_built_in_is_rejected_where_its_value_is_used() {
    for (ty, member) in [
        ("MyErr", "message"),
        ("MyErr | undefined", "message"),
        ("Deeper", "message"),
        ("OfSubclass", "message"),
        ("Readonly<Error>", "message"),
        ("Readonly<MyErr>", "message"),
        ("Pick<Error, \"message\">", "message"),
        ("Pick<number[], \"length\">", "length"),
    ] {
        rejected(
            &format!(
                "{FAILURES}function f(e: {ty}): void {{ console.log(Object.assign({{}}, e)); }}\nconsole.log(f);\n"
            ),
            OVER_BUILT_IN,
            "e",
            &[&format!(
                "the copy has no `{member}`, which its type gives it"
            )],
        );
    }
    rejected(
        &format!(
            "{FAILURES}function f<T extends MyErr>(e: T): string {{ return Object.assign({{}}, e).message; }}\nconsole.log(f);\n"
        ),
        OVER_BUILT_IN,
        "e",
        &["of type `MyErr`"],
    );
    // One that is an error for each source gives the other no member.
    let found = found(&format!(
        "{FAILURES}function f(a: MyErr, b: MyErr): string {{ return Object.assign({{}}, a, b).message; }}\nconsole.log(f);\n"
    ));
    assert!(
        matches!(found.as_slice(), [a, b] if a.2 == OVER_BUILT_IN.1 && b.2 == OVER_BUILT_IN.1),
        "{found:#?}"
    );
    for program in [
        // The value goes nowhere; the target, or a source, gives the members;
        // or the type has none of them.
        "function f(e: MyErr): void { Object.assign({}, e); }",
        "function f(e: MyErr): string { return Object.assign(new Error(\"n\"), e).message; }",
        "function f(e: MyErr): string { return Object.assign({}, e, { name: e.name, message: e.message }).message; }",
        "function f(e?: MyErr): string { return Object.assign({ name: \"n\", message: \"m\" }, e).message; }",
        "function f(e: Pick<MyErr, \"code\">): number { return Object.assign({}, e).code; }",
        // An object type that only happens to be an error's; a literal.
        "function f(e: Said): string { return Object.assign({}, e).message; }",
        "function f(): string { const e: MyErr = { name: \"n\", message: \"m\", code: 1 }; return Object.assign({}, e).message; }",
    ] {
        accepted(&format!("{FAILURES}{program}\nconsole.log(f);\n"));
    }
}

#[test]
fn an_object_assign_of_a_type_parameter_given_what_is_no_object_is_rejected() {
    let any = "function any<T>(t: T) { return Object.assign({}, t); }\nfunction on<T, U>(t: T, u: U) { return Object.assign({ t }, u); }\n";
    for (program, at, given) in [
        // An interface over a built-in's, itself, through `Readonly` and
        // through a function that is passed as a value.
        (
            "function f(e: MyErr): string { return g(e).message; }\nconsole.log(f);",
            "t",
            "a `MyErr`, whose `message` is no field that is copied",
        ),
        (
            "function f(e: Readonly<MyErr>): string { return g(e).message; }\nconsole.log(f);",
            "t",
            "a `MyErr`, whose `message`",
        ),
        (
            "function f(es: MyErr[]): void { console.log(es.map(g)); }\nconsole.log(f);",
            "t",
            "a `MyErr`, whose `message`",
        ),
        (
            "interface Table extends Map<string, number> { id: string }\nfunction f(t: Table): number { return g(t).size; }\nconsole.log(f);",
            "t",
            "a `Table`, whose `size`",
        ),
        // A primitive.
        (
            "console.log(any(\"ab\").length);",
            "t",
            "a `string`, and the copy is an object, no `string`",
        ),
        ("console.log(any(5).toFixed());", "t", "no `number`"),
        ("console.log(any(true));", "t", "no `boolean`"),
        (
            "function f(b: boolean): void { console.log(on(1, b && { a: 1 })); }\nconsole.log(f);",
            "u",
            "no `boolean`",
        ),
        // A function.
        (
            "console.log(g(() => 1)());",
            "t",
            "a `() => 1`, a function, and the copy is an object that cannot be called",
        ),
    ] {
        rejected(
            &format!("{DECLARED}{FAILURES}{GENERIC}{any}{program}\n"),
            OVER_BUILT_IN,
            at,
            &[given],
        );
    }
    // (A constructor's type is not lowered yet, an error beside it.)
    let constructed = found(&format!(
        "{DECLARED}{GENERIC}function f(c: new () => Q): void {{ console.log(g(c)); }}\nconsole.log(f);\n"
    ));
    assert!(
        constructed.iter().any(|error| error.2 == OVER_BUILT_IN.1
            && error.3.contains(
                "a `new () => Q`, a function, and the copy is an object that cannot be constructed"
            )),
        "{constructed:#?}"
    );
    for program in [
        // The target is a function that is called alike.
        "const n = (): number => 1;\nconsole.log(onto(n, n)());",
        // A plain object; a literal at the interface; a value that is dropped.
        "console.log(any({ a: 1 }).a);",
        "const e: MyErr = { name: \"n\", message: \"m\", code: 1 };\nconsole.log(g(e).message);",
        "function save<T>(t: T): void { Object.assign({}, t); }\nsave(\"a\");\nsave(() => 1);",
        // A bound by which the call's type is read (O-215, O-217).
        "function s<T extends string>(t: T) { return Object.assign({ a: 1 }, t); }\nconsole.log(s(\"x\").a);",
        // No value at all is TypeScript's (O-709, dropped: D-1746).
        "function f(o?: { a: number }): void { console.log(any(o)); }\nconsole.log(f);",
    ] {
        accepted(&format!("{DECLARED}{FAILURES}{GENERIC}{any}{program}\n"));
    }
}

/// A class of the shape of `P`, one that extends it, and predicates of them.
const GUARDED: &str = "class P { x = 1; m(): number { return 2; } }
class Twin { x = 1; m(): number { return 3; } }
class Sub extends P { y = 1; }
interface I { x: number; m: () => number }
interface MyErr extends Error { code: number }
function isP(v: unknown): v is P { return v instanceof P; }
function err(): MyErr { return Object.assign(new Error(\"m\"), { code: 1 }); }
function frozen(): readonly number[] { return [1]; }
function view(): Readonly<P> { return new P(); }
function held(): I { return new P(); }
";

/// Functions `clone` that a test keeps some value from the copy of.
fn cloning(bound: &str, body: &str) -> String {
    format!("{GUARDED}function clone<T{bound}>(t: T): T {{ {body} }}\n")
}

#[test]
fn a_value_that_a_test_keeps_from_the_copy_is_no_error_of_an_object_assign() {
    const OBJECT: &str = " extends object";
    let arrays_first = "if (Array.isArray(t)) return t.slice() as unknown as T; if (typeof t === \"object\" && t !== null) return Object.assign({}, t); return t;";
    for (bound, body, calls) in [
        (
            "",
            arrays_first,
            "clone([1, 2]).length, clone(frozen()).length, clone([1, \"a\"] as [number, string])[0], clone(\"ab\").length, clone(() => 4)(), clone({ a: 1 }).a",
        ),
        (
            OBJECT,
            "return Array.isArray(t) ? t : Object.assign({}, t);",
            "clone([1, 2]).length",
        ),
        (
            OBJECT,
            "if (t instanceof P) return t; return Object.assign({}, t);",
            "clone(new P()).m(), clone(new Sub()).m()",
        ),
        (
            OBJECT,
            "if (!(t instanceof P)) return Object.assign({}, t); return t;",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "if (isP(t)) return t; return Object.assign({}, t);",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "if (\"m\" in t) return t; return Object.assign({}, t);",
            "clone(new P()).m(), clone(new Twin()).m(), clone(held()).m()",
        ),
        (
            OBJECT,
            "if (t instanceof Error) return t; return Object.assign({}, t);",
            "clone(err()).message, clone(new Error(\"m\")).message",
        ),
        (
            OBJECT,
            "if (typeof t === \"function\") return t; return Object.assign({}, t);",
            "clone(() => 1)()",
        ),
        (
            "",
            "switch (typeof t) { case \"object\": return t === null ? t : Object.assign({}, t); default: return t; }",
            "clone(\"ab\").length",
        ),
        // The test of a name for the value, before it or after it.
        (
            OBJECT,
            "const u = t; if (u instanceof P) return t; return Object.assign({}, u);",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "if (t instanceof P) return t; const u = t; return Object.assign({}, u);",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "const u = t; if (t instanceof P) return t; return Object.assign({}, u);",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "const is = t instanceof P; if (is) return t; return Object.assign({}, t as object) as T;",
            "clone(new P()).m()",
        ),
        // Of a parameter that is given a value before the test.
        (
            OBJECT,
            "const o = t; t = o; if (t instanceof P) return t; return Object.assign({}, t);",
            "clone(new P()).m()",
        ),
        // In a function within, of a parameter that nothing assigns.
        (
            OBJECT,
            "if (t instanceof P) return t; const copy = (): T => Object.assign({}, t); return copy();",
            "clone(new P()).m()",
        ),
        (
            OBJECT,
            "if (t instanceof P) throw new Error(\"no\"); return Object.assign({}, t);",
            "clone({ a: 1 }).a, clone(new P())",
        ),
    ] {
        accepted(&format!("{}console.log({calls});\n", cloning(bound, body)));
    }
}

#[test]
fn a_test_by_a_name_on_the_way_to_the_copy_keeps_a_value_from_it() {
    for source in [
        // The test is in the function that calls the one that copies.
        "function copy<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction clone<U extends object>(u: U): U { if (u instanceof P) return u; return copy(u); }\nconsole.log(clone(new P()).m());\n",
        // Of a name for a field, a loop's variable and a callback's parameter.
        "class Box<T extends object> { v: T; constructor(v: T) { this.v = v; } copy(): T { const v = this.v; if (v instanceof P) return v; return Object.assign({}, v); } }\nconsole.log(new Box(new P()).copy().m());\n",
        "function all<T extends object>(ts: T[]): T[] { const r: T[] = []; for (const t of ts) { if (t instanceof P) { r.push(t); continue; } r.push(Object.assign({}, t)); } return r; }\nconsole.log(all([new P()])[0]?.m());\n",
        "function all<T extends object>(ts: T[]): T[] { return ts.map((t) => (t instanceof P ? t : Object.assign({}, t))); }\nconsole.log(all([new P()])[0]?.m());\n",
    ] {
        accepted(&format!("{GUARDED}{source}"));
    }
    // An interface and a mapped type, where the test takes away each class of
    // the program that a value of it may be an instance of; and a function
    // that calls itself with what it has tested.
    for source in [
        "function clone<T extends object>(t: T): T { return t instanceof P ? t : Object.assign({}, t); }\nfunction f(v: Readonly<P>): number { return clone(v).m(); }\nconsole.log(f(new P()));\n",
        "interface I { x: number; m: () => number }\nfunction clone<T extends object>(t: T): T { return t instanceof P ? t : Object.assign({}, t); }\nfunction f(v: I): number { return clone(v).m(); }\nconsole.log(f(new P()));\n",
        "function clone<T extends object>(t: T, n: number): T { if (t instanceof P) return t; if (n > 0) return clone(t, n - 1); return Object.assign({}, t); }\nconsole.log(clone(new P(), 2).m());\n",
    ] {
        accepted(&format!(
            "class P {{ x = 1; m(): number {{ return 2; }} }}\n{source}"
        ));
    }
}

/// That a source of an `Object.assign` in `source` is an error of the row
/// `row`, of a value that `given` names, whatever else is.
fn let_through(source: &str, row: (&str, &str), given: &str) {
    let found = found(source);
    assert!(
        found
            .iter()
            .any(|error| error.2 == row.1 && error.3.contains(given)),
        "{source}\n{found:#?}"
    );
}

#[test]
fn a_test_that_does_not_hold_at_the_copy_keeps_no_value_from_it() {
    const SWAP: &str = "function other(): P { return new P(); }\n";
    for source in [
        // A call, a write through another name or a getter after the test.
        "class Box<T extends object> { v: T; alt: T; constructor(v: T, alt: T) { this.v = v; this.alt = alt; } swap(): void { this.v = this.alt; } copy(): T { if (this.v instanceof P) return this.v; this.swap(); return Object.assign({}, this.v); } }\nconsole.log(new Box(new P(), new P()).copy().m());\n",
        "function clone<T extends object>(t: T, o: T): T { const set = (): void => { t = o; }; if (t instanceof P) return t; set(); return Object.assign({}, t); }\nconsole.log(clone(new P(), new P()).m());\n",
        "function clone<T extends object>(v: T, o: T): T { let t = v; const set = (): void => { t = o; }; if (t instanceof P) return t; set(); return Object.assign({}, t); }\nconsole.log(clone(new P(), new P()).m());\n",
        "function clone<T extends object>(ts: T[]): T { if (ts[0] instanceof P) return ts[0]; ts.reverse(); return Object.assign({}, ts[0]!); }\nconsole.log(clone([new P(), new P()]).m());\n",
        "function clone<T extends object>(p: { v: T }, w: T): T { const q = p; if (p.v instanceof P) return p.v; q.v = w; return Object.assign({}, p.v); }\nconsole.log(clone({ v: other() }, other()).m());\n",
        // A value given again in a loop, after the test of the one before.
        "function clone<T extends object>(t: T, o: T): T { for (let i = 0; i < 2; i++) { if (i === 0 && t instanceof P) { t = o; continue; } return Object.assign({}, t); } return t; }\nconsole.log(clone(new P(), new P()).m());\n",
        // A function that calls itself with another value.
        "function cp<T extends object>(t: T, w: T, n: number): T { if (n > 0) return cp(w, t, n - 1); return Object.assign({}, t); }\nfunction all<U extends object>(u: U, w: U): U { if (u instanceof P) return u; return cp(u, w, 1); }\nconsole.log(all(new P(), new P()).m());\n",
    ] {
        let_through(
            &format!("{GUARDED}{SWAP}{source}"),
            HELD_SOURCE,
            "a `P`, whose `m`",
        );
    }
}

#[test]
fn a_test_by_a_class_keeps_no_value_of_another_class_from_the_copy() {
    const BY_CLASS: &str = "function clone<T extends object>(t: T): T { return t instanceof P ? t : Object.assign({}, t); }\n";
    const BY_GUARD: &str =
        "function clone<T extends object>(t: T): T { return isP(t) ? t : Object.assign({}, t); }\n";
    for (clone, held, given) in [
        // A type that an instance of `Twin` is of too.
        (BY_CLASS, "Readonly<P>", "a value of type `Readonly<P>`"),
        (BY_GUARD, "Readonly<P>", "a value of type `Readonly<P>`"),
        (BY_CLASS, "Pick<P, \"m\">", "a `P`, whose `m`"),
        (BY_CLASS, "OfP", "a value of type `OfP`"),
    ] {
        let_through(
            &format!(
                "{GUARDED}interface OfP extends P {{ x: number }}\n{clone}function f(v: {held}): number {{ return clone(v).m(); }}\nconsole.log(f);\n"
            ),
            HELD_SOURCE,
            given,
        );
    }
    for (source, given) in [
        // Predicates of a class whose members the value has, one optional; of
        // a built-in's; and of an intersection.
        (
            "class Tree { x = 1; next?: Tree; m(): number { return 2; } }\nclass Leaf { x = 1; z = 3; m(): number { return 7; } }\nfunction isTree(v: unknown): v is Tree { return v instanceof Tree; }\nfunction clone<T extends object>(t: T): T { return isTree(t) ? t : Object.assign({}, t); }\nconsole.log(clone(new Leaf()).m());\n",
            "a `Leaf`, whose `m`",
        ),
        (
            "class Bad { name = \"a\"; message = \"b\"; show(): string { return this.message; } }\nfunction isErr(v: unknown): v is Error { return v instanceof Error; }\nfunction clone<T extends object>(t: T): T { return isErr(t) ? t : Object.assign({}, t); }\nconsole.log(clone(new Bad()).show());\n",
            "a `Bad`, whose `show`",
        ),
        (
            "function isBoth(v: unknown): v is P & { x: number } { return v instanceof P; }\nfunction clone<T extends object>(t: T): T { return isBoth(t) ? t : Object.assign({}, t); }\nconsole.log(clone(new Twin()).m());\n",
            "a `Twin`, whose `m`",
        ),
    ] {
        let_through(&format!("{GUARDED}{source}"), HELD_SOURCE, given);
    }
}

#[test]
fn a_test_tells_nothing_of_what_a_type_parameter_or_an_element_leaves_open() {
    const EACH: &str = "function isPs(v: unknown): v is P[] { return Array.isArray(v) && v.every(isP); }\nfunction clone<T extends object>(t: T): T { return isPs(t) ? t : Object.assign({}, t); }\n";
    const BOX: &str =
        "class Box<V> { v: V; constructor(v: V) { this.v = v; } get(): V { return this.v; } }\n";
    // A type that a type parameter of the caller's leaves open.
    for source in [
        "function cp<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<U extends P>(u: Readonly<U>): object { if (u instanceof P) return u; return cp(u); }\nfunction f(v: Readonly<P>): object { return outer(v); }\nconsole.log(f(new Twin()));\n",
        "interface OfP extends P { x: number }\nfunction cp<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<U extends OfP>(u: Readonly<U>): object { if (u instanceof P) return u; return cp(u); }\nfunction f(v: OfP): object { return outer(v); }\nconsole.log(f(new Twin()));\n",
    ] {
        let_through(&format!("{GUARDED}{source}"), HELD_SOURCE, "whose `m`");
    }
    // An array and a box of values of another class than the predicate asks.
    for (call, given) in [
        ("[new Twin()]", "a `Twin[]`, whose `length`"),
        ("[new Twin()] as readonly Twin[]", "a `readonly Twin[]`"),
        ("[new Twin()] as [Twin]", "a `[Twin]`"),
    ] {
        let_through(
            &format!("{GUARDED}{EACH}console.log(clone({call}).length);\n"),
            GIVEN_BUILT_IN,
            given,
        );
    }
    let_through(
        &format!(
            "{GUARDED}{BOX}function isBox(v: unknown): v is Box<P> {{ return v instanceof Box && isP(v.v); }}\nfunction clone<T extends object>(t: T): T {{ return isBox(t) ? t : Object.assign({{}}, t); }}\nconsole.log(clone(new Box(new Twin())).get());\n"
        ),
        HELD_SOURCE,
        "a `Box`, whose `get`",
    );
    for source in [
        format!("{EACH}console.log(clone([new P()]).length, clone([new Sub()]).length);\n"),
        "function isNs(v: unknown): v is number[] { return Array.isArray(v) && v.every((x): x is number => typeof x === \"number\"); }\nfunction clone<T extends object>(t: T): T { return isNs(t) ? t : Object.assign({}, t); }\nconsole.log(clone([1, 2]).length);\n".to_string(),
        format!("{BOX}function isBox(v: unknown): v is Box<unknown> {{ return v instanceof Box; }}\nfunction clone<T extends object>(t: T): T {{ return isBox(t) ? t : Object.assign({{}}, t); }}\nconsole.log(clone(new Box(1)).get());\n"),
        "function cp<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<U extends P>(u: U): U { if (u instanceof P) return u; return cp(u); }\nconsole.log(outer(new P()).m());\n".to_string(),
    ] {
        accepted(&format!("{GUARDED}{source}"));
    }
}

/// Checks that the program has the one error of a `P`, or of what `given` says,
/// that a call gives the copy.
fn lets_through_all(programs: &[(&str, &str)]) {
    for (source, given) in programs {
        let row = if given.contains("function") {
            OVER_BUILT_IN
        } else {
            HELD_SOURCE
        };
        let_through(&format!("{GUARDED}{source}\n"), row, given);
    }
}

#[test]
fn the_body_of_a_guard_tells_what_it_answers_of_a_value() {
    // (I-2547.) To TypeScript a function is an `object`, and no `Twin` is left
    // where `isP` is `false`.
    let object = "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }";
    let through = |guard: &str| {
        format!(
            "{GUARDED}{guard}\nfunction clone<T>(t: T): T {{ if (!isObject(t)) return t; return Object.assign({{}}, t); }}\nconsole.log(clone(() => 1)());\n"
        )
    };
    for guard in [
        object,
        "const isObject = (v: unknown): v is object => typeof v === \"object\" && v !== null;",
        "const isObject = function (v: unknown): v is object { return !(typeof v !== \"object\" || v === null); };",
        "function isObject(v: unknown): v is object { return typeof v === \"object\" ? v !== null : false; }",
        "function isThing(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction isObject(v: unknown): v is object { return isThing(v); }",
    ] {
        accepted(&through(guard));
    }
    for (guard, given) in [
        // The function called is not known where the call is read.
        (
            "class G { static isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; } }\nfunction clone<T>(t: T): T { if (!G.isObject(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
            "a function",
        ),
        (
            "let isObject = (v: unknown): v is object => typeof v === \"object\" && v !== null;\nfunction clone<T>(t: T): T { if (!isObject(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
            "a function",
        ),
        // The guard is asked of another value.
        (
            "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction clone<T>(t: T, u: T): T { if (!isObject(u)) return t; return Object.assign({}, t); }\nconsole.log(clone<unknown>(() => 1, {}));\nconsole.log(clone(() => 1, () => 2)());",
            "a function",
        ),
        // Its answer lets the value through.
        (
            "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction clone<T>(t: T): T { if (isObject(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
            "a function",
        ),
    ] {
        let_through(&format!("{GUARDED}{guard}\n"), OVER_BUILT_IN, given);
    }
}

#[test]
fn a_test_past_a_predicate_that_tells_nothing_of_the_value_is_read() {
    // (I-2547.) Past `isP` TypeScript has no `Twin` left to test.
    let twins = |tests: &str| {
        format!(
            "function clone<T extends object>(t: T): object {{ {tests} return Object.assign({{}}, t); }}\nconsole.log(clone(new Twin()));"
        )
    };
    let is_twin =
        "function isTwin(v: unknown): v is Twin { const is = v instanceof Twin; return is; }\n";
    for tests in [
        "if (isP(t)) return t; if (t instanceof Twin) return t;",
        "if (isP(t) || t instanceof Twin) return {};",
        "const is = t instanceof Twin; if (isP(t)) return t; if (is) return t;",
        "if (isP(t)) return t; while (true) { if (t instanceof Twin) return t; break; }",
        "if (isP(t)) return t; if (isTwin(t)) return t;",
    ] {
        accepted(&format!("{GUARDED}{is_twin}{}\n", twins(tests)));
    }
    for tests in [
        "if (isP(t)) return t; if (t instanceof Sub) return t;",
        "if (isP(t) && t instanceof Twin) return t;",
        "if (isP(t)) return t; for (const n of [1]) { if (n > 0 && t instanceof Twin) return t; }",
        "if (isP(t)) return t; if (!(t instanceof Twin)) return t;",
    ] {
        lets_through_all(&[(&twins(tests), "a `Twin`, whose `m`")]);
    }
}

#[test]
fn a_test_of_a_path_tells_where_nothing_may_write_it_before_the_copy() {
    // (I-2547.)
    let cell = |body: &str| {
        format!(
            "function touch(): void {{}}\nfunction clone<T extends object>(o: {{ v: T }}, w: T): T {{ {body} }}\nconsole.log(clone({{ v: new P() }}, new P()).m());"
        )
    };
    let list = |body: &str| {
        format!(
            "function clone<T extends object>(ts: T[], w: T, i: number): T {{ {body} }}\nconsole.log(clone([new P()], new P(), 0).m());"
        )
    };
    for body in [
        "if (o.v instanceof P) return o.v; return Object.assign({}, o.v);",
        "return o.v instanceof P ? o.v : Object.assign({}, o.v);",
        "touch(); if (o.v instanceof P) return o.v; return Object.assign({}, o.v);",
        "o.v = w; if (o.v instanceof P) return o.v; return Object.assign({}, o.v);",
    ] {
        accepted(&format!("{GUARDED}{}\n", cell(body)));
    }
    accepted(&format!(
        "{GUARDED}{}\n",
        list("if (ts[0] instanceof P) return ts[0]; return Object.assign({}, ts[0]!);")
    ));
    for body in [
        "if (o.v instanceof P) return o.v; touch(); return Object.assign({}, o.v);",
        "if (o.v instanceof P) return o.v; o.v = w; return Object.assign({}, o.v);",
        "if (o.v instanceof P) return o.v; const q = o; q.v = w; return Object.assign({}, o.v);",
        "if (o.v instanceof P) return o.v; o = { v: w }; return Object.assign({}, o.v);",
    ] {
        lets_through_all(&[(&cell(body), "a `P`, whose `m`")]);
    }
    for body in [
        "if (ts[0] instanceof P) return ts[0]; ts[i + 0] = w; return Object.assign({}, ts[0]!);",
        "if (ts[0] instanceof P) return ts[0]; ts.push(w); return Object.assign({}, ts[0]!);",
    ] {
        lets_through_all(&[(&list(body), "a `P`, whose `m`")]);
    }
    // A getter gives another value each time, and another function may write
    // while this one waits.
    lets_through_all(&[
        (
            "class C<T extends object> { n = 0; constructor(private a: T, private b: T) {} get v(): T { this.n = this.n + 1; return this.n > 1 ? this.a : this.b; } copy(): T { if (this.v instanceof P) return this.v; return Object.assign({}, this.v); } }\nconsole.log(new C(new P(), new P()).copy().m());",
            "a `P`, whose `m`",
        ),
        // The getter of the value is not in the type that it is held at.
        (
            "class G { n = 0; get v(): P { this.n = this.n + 1; return new P(); } }\nfunction clone<T extends object>(o: { v: T }): T { if (o.v instanceof P) return o.v; return Object.assign({}, o.v); }\nconsole.log(clone(new G()).m());",
            "a `P`, whose `m`",
        ),
        // Another name of the object writes it after the test that `is` names.
        (
            "function clone<T extends object>(o: { readonly v: T }, q: { v: T }, w: T): T { const is = o.v instanceof P; q.v = w; if (is) return o.v; return Object.assign({}, o.v); }\nconst c = { v: new P() };\nconsole.log(clone(c, c, new P()).m());",
            "a `P`, whose `m`",
        ),
        (
            "async function clone<T extends object>(o: { v: T }): Promise<T> { if (o.v instanceof P) return o.v; await Promise.resolve(1); return Object.assign({}, o.v); }\nclone({ v: new P() });",
            "a `P`, whose `m`",
        ),
    ]);
}

#[test]
fn a_field_that_its_constructor_alone_writes_has_what_the_constructor_is_given() {
    // (I-2547.)
    let program = |class: &str, more: &str| {
        format!(
            "class Box<T extends object> {{ {class} }}\n{more}function clone<U extends object>(u: U, w: U): U {{ if (u instanceof P) return u; return new Box(u).copy(); }}\nconsole.log(clone(new P(), new P()).m());"
        )
    };
    let field = "v: T; constructor(v: T) { this.v = v; }";
    let copy = "copy(): T { return Object.assign({}, this.v); }";
    for class in [
        format!("{field} {copy}"),
        format!("constructor(readonly v: T) {{}} {copy}"),
        format!("constructor(private v: T) {{}} {copy}"),
        format!("{field} other(): Box<T> {{ return new Box(this.v); }} {copy}"),
    ] {
        accepted(&format!("{GUARDED}{}\n", program(&class, "")));
    }
    // Tested in the class, whatever is called after it.
    accepted(&format!(
        "{GUARDED}function touch(): void {{}}\nclass Box<T extends object> {{ {field} copy(): T {{ if (this.v instanceof P) return this.v; touch(); return Object.assign({{}}, this.v); }} }}\nconsole.log(new Box(new P()).copy().m());\n"
    ));
    for (class, more) in [
        // Another member, another place, a class that extends it, an
        // `Object.assign` and a key may write it.
        (
            format!("{field} set(v: T): void {{ this.v = v; }} {copy}"),
            "",
        ),
        (
            format!("{field} {copy}"),
            "function set<Q extends object>(b: Box<Q>, q: Q): void { b.v = q; }\n",
        ),
        (
            format!("{field} {copy}"),
            "class More<Q extends object> extends Box<Q> { put(q: Q): void { this.v = q; } }\n",
        ),
        (
            format!("{field} {copy}"),
            "function set<Q extends object>(b: Box<Q>, q: Q): void { Object.assign(b, { v: q }); }\n",
        ),
        (
            format!("{field} {copy}"),
            "function set<Q extends object, K extends keyof Box<Q>>(b: Box<Q>, k: K, q: Box<Q>[K]): void { b[k] = q; }\n",
        ),
        // The constructor gives it another value on a way.
        (
            format!(
                "v: T; constructor(v: T, w?: T) {{ this.v = v; if (w) {{ this.v = w; }} }} {copy}"
            ),
            "",
        ),
        (
            format!("v: T; constructor(v: T, w?: T) {{ this.v = w ?? v; }} {copy}"),
            "",
        ),
    ] {
        lets_through_all(&[(&program(&class, more), "a `P`, whose `m`")]);
    }
}

#[test]
fn a_value_beside_a_literal_is_an_error_of_an_object_assign() {
    // (I-2549.) TypeScript infers one type of all that is given: here that of
    // the literal, or the interface's.
    let literal = "{ x: 1, m: () => 3 }";
    let copies = |parameters: &str, read: &str, given: &str| {
        format!(
            "function copy<T extends object>({parameters}): T {{ return Object.assign({{}}, {read}); }}\nconsole.log(copy({given}).m());"
        )
    };
    let given = "a `P`, whose `m`";
    for (parameters, read, instance) in [
        ("p: { v: T }, w: T", "p.v", "{ v: new P() }"),
        ("p: { a: { v: T } }, w: T", "p.a.v", "{ a: { v: new P() } }"),
        ("p: [T, number], w: T", "p[0]", "[new P(), 1]"),
        ("p: T[], w: T", "p[0]!", "[new P()]"),
        ("p: Record<string, T>, w: T", "p[\"k\"]!", "{ k: new P() }"),
        ("p: () => T, w: T", "p()", "() => new P()"),
        (
            "p: () => T, w: T",
            "p()",
            "function () { if (1 > 0) { return new P(); } return new P(); }",
        ),
        ("p: (() => T)[], w: T", "p[0]!()", "[() => new P()]"),
    ] {
        lets_through_all(&[
            (
                &copies(parameters, read, &format!("{instance}, {literal}")),
                given,
            ),
            (
                &copies(parameters, read, &format!("{instance}, held()")),
                "whose `m`",
            ),
        ]);
    }
    // An argument that is held at an interface, beside the literal's type.
    lets_through_all(&[(
        &copies(
            "p: { v: T }, w: T",
            "w",
            &format!("{{ v: {literal} }}, held()"),
        ),
        "a value of type `I`, whose `m`",
    )]);
    // The other argument is the one that is copied, or each is a literal.
    accepted(&format!(
        "{GUARDED}{}\n",
        copies(
            "p: { v: T }, w: T",
            "p.v",
            &format!("{{ v: {literal} }}, held()")
        )
    ));
    for source in [
        copies(
            "p: { v: T }, w: T",
            "w",
            &format!("{{ v: new P() }}, {literal}"),
        ),
        copies(
            "p: T, w: { v: T }",
            "w.v",
            &format!("new P(), {{ v: {literal} }}"),
        ),
        copies(
            "p: T, w: () => T",
            "w()",
            &format!("new P(), () => ({literal})"),
        ),
        copies(
            "p: { v: T }, w: T",
            "p.v",
            &format!("{{ v: {literal} }}, {literal}"),
        ),
        // The value is given on by a function whose own call gives it.
        format!(
            "function copy<T extends object>(p: {{ v: T }}, w: T): T {{ return Object.assign({{}}, w); }}\nfunction outer<U extends object>(q: {{ v: U }}, z: U): U {{ return copy(q, z); }}\nconsole.log(outer({{ v: new P() }}, {literal}).m());"
        ),
    ] {
        accepted(&format!("{GUARDED}{source}\n"));
    }
}

#[test]
fn what_a_spread_a_method_and_a_write_give_a_type_parameter_is_an_error_too() {
    // (I-2549.)
    let given = "a `P`, whose `m`";
    let boxed = "type R = { z: number };\nclass Box<T extends object> { v: T; constructor(v: T) { this.v = v; } copy(w: T): T { this.v = w; return Object.assign({}, this.v); } last(): T { return Object.assign({}, this.v); } }\n";
    let source = |rest: &str| format!("{boxed}{rest}");
    lets_through_all(&[
        (
            "type R = { z: number };\nfunction f<T extends object>(a: T, b: T): T { return Object.assign({}, b); }\nfunction o<U extends object>(u: U, ws: [U, U]): U { return f(...ws); }\nconsole.log(\"m\" in o<P | R>({ z: 1 }, [{ z: 1 }, new P()]));",
            given,
        ),
        (
            "class C<T extends object> { copy(t: T): T { return Object.assign({}, t); } }\nconsole.log(new C<P>().copy(new P()).m());",
            given,
        ),
    ]);
    // (Each member copies: an error at each.)
    for rest in [
        "console.log(\"m\" in new Box<P | R>({ z: 1 }).copy(new P()));",
        "const b = new Box<P | R>({ z: 1 });\nb.v = new P();\nconsole.log(\"m\" in b.last());",
    ] {
        let errors = found(&format!("{GUARDED}{}\n", source(rest)));
        assert!(
            !errors.is_empty()
                && errors
                    .iter()
                    .all(|error| error.2 == HELD_SOURCE.1 && error.3.contains(given)),
            "{rest}: {errors:#?}"
        );
    }
    for rest in [
        "console.log(\"z\" in new Box<R>({ z: 1 }).copy({ z: 2 }));",
        "const b = new Box<R>({ z: 1 });\nb.v = { z: 2 };\nconsole.log(b.last().z);",
        "class C<T extends object> { copy(t: T): T { if (t instanceof P) return t; return Object.assign({}, t); } }\nconsole.log(new C<P>().copy(new P()).m());",
    ] {
        accepted(&format!("{GUARDED}{}\n", source(rest)));
    }
}

#[test]
fn a_value_that_typescript_narrows_to_never_may_reach_the_copy() {
    // (I-2551.) A class of the members of the one tested.
    let named = "interface Named extends P { label: string }\nclass Other { x = 1; label = \"o\"; m(): number { return 8; } }\n";
    lets_through_all(&[
        (
            &format!(
                "{named}function outer<U extends Named>(u: U): U {{ if (u instanceof P) return u; return Object.assign({{}}, u); }}\nfunction f(n: Named): number {{ return outer(n).m(); }}\nconsole.log(f(new Other()));"
            ),
            "a value of type `Named`, whose `m`",
        ),
        (
            "function cp<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<U extends P | Twin>(u: U): U { if (u instanceof P) return u; return cp(u); }\nconsole.log(outer<P | Twin>(new Twin()).m());",
            "a `Twin`, whose `m`",
        ),
        // By a `const`, a member and an element.
        (
            "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction copy<T extends object>(t: T): T { if (isObject(t)) return t; const w = t; return Object.assign({}, w); }\nconsole.log(copy(() => 9)());",
            "a function",
        ),
        (
            "function copy<T extends object>(o: { v: T }): T { if (typeof o.v === \"object\") return o.v; return Object.assign({}, o.v); }\nconsole.log(copy({ v: () => 9 })());",
            "a function",
        ),
        (
            "function copy<T extends object>(o: T[]): T { if (typeof o[0] === \"object\") return o[0]; return Object.assign({}, o[0]!); }\nconsole.log(copy([() => 9])());",
            "a function",
        ),
    ]);
    for source in [
        // Each value that is given is tested.
        "function outer<U extends P>(u: U): U { if (u instanceof P) return u; return Object.assign({}, u); }\nconsole.log(outer(new P()).m());".to_string(),
        "function outer<U extends P | Twin>(u: U): object { if (u instanceof P) return u; if (u instanceof Twin) return u; return Object.assign({}, u); }\nconsole.log(outer<P | Twin>(new Twin()));".to_string(),
    ] {
        accepted(&format!("{GUARDED}{source}\n"));
    }
}

#[test]
fn a_mapped_type_by_a_type_parameter_is_what_the_calls_give_it() {
    // (I-2551.)
    let cp = "function cp<T extends object>(t: T): T { return Object.assign({}, t); }\n";
    let mapped = "a `P`, whose `m`";
    lets_through_all(&[(
        &format!(
            "{cp}function outer<K extends \"m\" | \"x\">(u: Pick<P, K>): object {{ return cp(u); }}\nfunction f(v: Pick<P, \"m\">): boolean {{ return \"m\" in outer(v); }}\nconsole.log(f(new P()));"
        ),
        mapped,
    )]);
    accepted(&format!(
        "{GUARDED}{cp}function outer<K extends \"m\" | \"x\">(u: Pick<P, K>): object {{ return cp(u); }}\nfunction f(v: Pick<P, \"x\">): boolean {{ return \"x\" in outer(v); }}\nconsole.log(f(new P()));\n"
    ));
}

#[test]
fn what_runs_with_no_call_ends_a_test_of_a_path() {
    // (I-2547, D-1606.) Each may write what the path reads, where the flow has
    // no node for it.
    let given = "a `P`, whose `m`";
    let program = |more: &str, body: &str| {
        format!(
            "type O = {{ v: object }};\n{more}\nfunction clone<T extends object>(o: {{ v: T }}, h: H, w: T): T {{ {body} return Object.assign({{}}, o.v); }}\nconsole.log(clone({{ v: new P() }}, new H(), new P()).m());"
        )
    };
    let test = "if (o.v instanceof P) return o.v;";
    let holder = "class H { n = 0; o: O = { v: new P() }; get x(): number { this.o.v = new P(); return 1; } set y(n: number) { this.o.v = new P(); } }";
    for between in [
        "const n = h.x;",
        "h.y = 3;",
        "h.y += 3;",
        "const { x } = h;",
        "const n = { ...h };",
    ] {
        lets_through_all(&[(&program(holder, &format!("{test} {between}")), given)]);
    }
    // In the test itself, which reads the path first.
    lets_through_all(&[(
        &program(holder, "if (o.v instanceof P || h.x > 1) return o.v;"),
        given,
    )]);
    // By what makes a string or a number of a value.
    for member in ["toString(): string", "valueOf(): number"] {
        let result = if member.starts_with('t') { "\"\"" } else { "1" };
        let holder = format!(
            "class H {{ o: O = {{ v: new P() }}; {member} {{ this.o.v = new P(); return {result}; }} }}"
        );
        lets_through_all(&[(
            &program(&holder, &format!("{test} const n = `${{h}}`;")),
            given,
        )]);
    }
    // A getter whose name is a number, of any form of its read.
    for between in ["const n = h[0];", "const { 0: n } = h;"] {
        lets_through_all(&[(
            &program(
                "class H { o: O = { v: new P() }; get 0(): number { this.o.v = new P(); return 1; } }",
                &format!("{test} {between}"),
            ),
            given,
        )]);
    }
    // What a `case` runs, after the member of the path is read.
    let kinds = "class KA { readonly k = \"a\"; m(): number { return 1; } }\nfunction act(): string { return \"z\"; }\n";
    let switch = |first: &str| {
        format!(
            "{kinds}function clone<T extends {{ readonly k: string }}>(o: {{ v: T }}, w: T): T {{ switch (o.v.k) {{ case {first}: return w; case \"b\": return Object.assign({{}}, o.v); default: return w; }} }}\nconsole.log(clone({{ v: new KA() }}, new KA()).m());"
        )
    };
    accepted(&format!("{GUARDED}{}\n", switch("\"c\"")));
    for first in ["act()", "(o.v = w).k.slice(5)"] {
        lets_through_all(&[(&switch(first), "a `KA`, whose `m`")]);
    }
    // A target in parentheses, of the path and of another name of its object.
    let plain = "class H { n = 0; }";
    for write in [
        "(o.v) = w;",
        "const q = o; (q.v) = w;",
        "const q = o; [(q.v)] = [w];",
        "const q = o; ({ a: (q.v) } = { a: w });",
    ] {
        lets_through_all(&[(&program(plain, &format!("{test} {write}")), given)]);
    }
    // Nothing runs: the path is read, and other members and arrays too.
    for between in [
        "const n = h.n;",
        "h.n = 3;",
        "const { n } = h;",
        "for (const n of [1, 2]) { h.n = n; }",
        "const ns = [...[1, 2]];",
    ] {
        accepted(&format!(
            "{GUARDED}{}\n",
            program(plain, &format!("{test} {between}"))
        ));
    }
}

#[test]
fn a_field_that_may_be_read_before_its_constructor_writes_it_has_no_other_value() {
    // (I-2547, D-1606.)
    let given = "a `P`, whose `m`";
    let copy = "copy(): T { return Object.assign({}, this.v); }";
    let program = |class: &str, more: &str| {
        format!(
            "class Box<T extends object> {{ {class} {copy} }}\n{more}function clone<U extends object>(u: U, w: U): U {{ if (u instanceof P) return u; const b = new Box(u); touch(b, w); return b.copy(); }}\nconsole.log(clone(new P(), new P()).m());"
        )
    };
    let touch = "function touch(b: object, w: object): void {}\n";
    let field = "v: T; constructor(v: T) { this.v = v; }";
    accepted(&format!("{GUARDED}{}\n", program(field, touch)));
    accepted(&format!(
        "{GUARDED}{}\n",
        program(
            "n: number; v: T; constructor(v: T) { this.n = 1; this.v = v; this.see(); } see(): void {}",
            touch
        )
    ));
    // The constructor runs what may read it first.
    for class in [
        "n = 0; v: T; constructor(v: T) { this.see(); this.v = v; } see(): void {}",
        "n = this.see(); v: T; constructor(v: T) { this.v = v; } see(): number { return 1; }",
        "n = this.see(); constructor(readonly v: T) {} see(): number { return 1; }",
        "n: number; v: T; constructor(v: T) { this.n = this.see(); this.v = v; } see(): number { return 1; }",
    ] {
        lets_through_all(&[(&program(class, touch), given)]);
    }
    // What writes any name.
    for touch in [
        "function app(f: (a: object, b: object) => object, a: object, b: object): void { f(a, b); }\nfunction touch(b: object, w: object): void { app(Object.assign, b, { v: w }); }\n",
        "function touch(b: object, w: object): void { const { assign } = Object; assign(b, { v: w }); }\n",
        "function put(o: Record<string, object>, k: string, q: object): void { o[k] = q; }\nfunction touch(b: object, w: object): void { put(b as unknown as Record<string, object>, \"v\", w); }\n",
    ] {
        let errors = found(&format!("{GUARDED}{}\n", program(field, touch)));
        assert!(
            errors
                .iter()
                .any(|error| error.2 == HELD_SOURCE.1 && error.3.contains(given)),
            "{touch}: {errors:#?}"
        );
    }
}

#[test]
fn an_instance_given_beside_the_value_that_is_copied_is_no_error_of_it() {
    // (I-2549, D-1607.) TypeScript infers one type of all, and the copy is of
    // another of them.
    let literal = "{ x: 1, m: () => 3 }";
    // A method that gives the field its argument, or tests it first.
    let cell = |set: &str| {
        format!(
            "class Cell<T extends object> {{ v: T; constructor(v: T) {{ this.v = v; }} set(q: T): void {{ {set} }} copy(): T {{ return Object.assign({{}}, this.v); }} }}\nconst c = new Cell<I>({literal});\nc.set(new P());\nconsole.log(c.copy().m());"
        )
    };
    for source in [
        format!(
            "function copy<T extends object>(a: T[], w: {{ v: T }}): T {{ const {{ v }} = w; return Object.assign({{}}, v); }}\nconsole.log(copy<P | I>([{literal}], {{ v: {literal} }}).m());"
        ),
        format!(
            "class Cell<T extends object> {{ v: T; constructor(v: T) {{ this.v = v; }} set(v: T): void {{ this.v = v; }} same(o: T): boolean {{ return this.v === o; }} copy(): T {{ return Object.assign({{}}, this.v); }} }}\nconst c = new Cell<I>({literal});\nconst b = c.same(new P());\nconsole.log(c.copy().m());"
        ),
        format!(
            "class Two<T extends object> {{ v: T; w: T; constructor(v: T) {{ this.v = v; this.w = v; }} put(w: T): void {{ this.w = w; }} copy(): T {{ return Object.assign({{}}, this.v); }} }}\nconst c = new Two<I>({literal});\nc.put(new P());\nconsole.log(c.copy().m());"
        ),
        format!(
            "class Two<T extends object> {{ v: T; w: T; constructor(v: T) {{ this.v = v; this.w = v; }} copy(): T {{ return Object.assign({{}}, this.v); }} }}\nconst c = new Two<I>({literal});\nc.w = new P();\nconsole.log(c.copy().m());"
        ),
        cell("if (q instanceof P) return; this.v = q;"),
        cell("if (!(q instanceof P)) this.v = q;"),
        cell("if (q instanceof P) { throw new Error(\"\"); } else { this.v = q; }"),
    ] {
        accepted(&format!("{GUARDED}{source}\n"));
    }
    for set in [
        "this.v = q;",
        "if (q instanceof Twin) return; this.v = q;",
        "if (q instanceof P) this.v = q;",
    ] {
        lets_through_all(&[(&cell(set), "a `P`, whose `m`")]);
    }
    // A callback may give the container's part another value: a literal within
    // one tells nothing.
    lets_through_all(&[(
        &format!(
            "function copy<T extends object>(o: {{ v: T }}, f: (o: {{ v: T }}) => void): T {{ f(o); return Object.assign({{}}, o.v); }}\nconsole.log(copy<P | I>({{ v: {literal} }}, (o) => {{ o.v = new P(); }}).m());"
        ),
        "a `P`, whose `m`",
    )]);
}

#[test]
fn a_value_whose_every_kind_is_tested_is_never_copied() {
    // (I-2551, D-1608.) By a member that tells the types of a union.
    let kinds = "class A { readonly k = \"a\"; m(): number { return 1; } }\nclass B { readonly k = \"b\"; m(): number { return 2; } }\n";
    for (parameters, body) in [
        (
            "t: A | B",
            "if (t.k === \"a\") return t; if (t.k === \"b\") return t; return Object.assign({ e: 1 }, t);",
        ),
        (
            "t: A | B",
            "switch (t.k) { case \"a\": return t; case \"b\": return t; default: return Object.assign({}, t); }",
        ),
    ] {
        accepted(&format!(
            "{GUARDED}{kinds}function cp({parameters}): object {{ {body} }}\nconsole.log(\"k\" in cp(new A()));\n"
        ));
    }
    let generic = |body: &str| {
        format!(
            "{kinds}function cp<T extends {{ readonly k: string }}>(t: T): T {{ {body} }}\nconsole.log(cp<A | B>(new A()).m());"
        )
    };
    for body in [
        "if (t.k === \"a\") return t; if (t.k === \"b\") return t; return Object.assign({}, t);",
        "if (t.k === \"a\" || \"b\" === t.k) return t; return Object.assign({}, t);",
        "switch (t.k) { case \"a\": return t; case \"b\": return t; default: return Object.assign({}, t); }",
    ] {
        accepted(&format!("{GUARDED}{}\n", generic(body)));
    }
    for body in [
        "if (t.k === \"b\") return t; return Object.assign({}, t);",
        "switch (t.k) { case \"b\": return t; default: return Object.assign({}, t); }",
        "switch (t.k) { case \"a\": return Object.assign({}, t); default: return t; }",
    ] {
        lets_through_all(&[(&generic(body), "a `A`, whose `m`")]);
    }
}

#[test]
fn the_order_of_two_copies_tells_nothing_of_their_guards() {
    // (D-1606.) Of guards that ask others in turn, past the bound none is read,
    // whichever copy asks first.
    let mut guards = String::from(
        "function is0(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\n",
    );
    for at in 1..6 {
        let before = at - 1;
        writeln!(
            guards,
            "function is{at}(v: unknown): v is object {{ return is{before}(v); }}"
        )
        .unwrap();
    }
    let copy = |at: usize| {
        format!(
            "function copy{at}<T>(t: T): T {{ if (!is{at}(t)) return t; return Object.assign({{}}, t); }}\nconsole.log(copy{at}(() => 1)());\n"
        )
    };
    let count = |copies: &[usize]| {
        let copies: String = copies.iter().map(|&at| copy(at)).collect();
        found(&format!("{GUARDED}{guards}{copies}")).len()
    };
    let alone: Vec<usize> = (0..6).map(|at| count(&[at])).collect();
    assert_eq!(alone.first(), Some(&0));
    assert_eq!(alone.last(), Some(&1));
    for first in 0..6 {
        for second in 0..6 {
            if first != second {
                assert_eq!(count(&[first, second]), alone[first] + alone[second]);
            }
        }
    }
}

#[test]
fn a_this_of_a_file_beside_a_copy_is_no_class_s() {
    // (No class is around it.)
    for this in [
        "this.v = 1;",
        "const f = () => { this.v = 1; };",
        "delete this.v;",
        "this[\"v\"] = 1;",
    ] {
        let errors = found(&format!(
            "{GUARDED}{this}\nfunction clone<T extends object>(o: {{ v: T }}): T {{ if (o.v instanceof P) return o.v; return Object.assign({{}}, o.v); }}\nconsole.log(clone({{ v: new P() }}).m());\n"
        ));
        assert!(
            !errors.is_empty()
                && errors
                    .iter()
                    .all(|error| !error.3.to_lowercase().contains("internal")),
            "{this}: {errors:#?}"
        );
    }
}

#[test]
fn a_literal_at_a_type_that_is_many_of_itself_is_looked_into_in_bounded_time() {
    // (D-1607.) Each level of the literal is of each member of the union.
    let start = Instant::now();
    let mut members = String::new();
    for at in 0..40 {
        write!(members, "{{ n: N<T>; k{at}?: number }} | ").unwrap();
    }
    let value = format!("{}{{ v: new P() }}{}", "{ n: ".repeat(8), " }".repeat(8));
    lets_through_all(&[(
        &format!(
            "type N<T> = {members}{{ v: T }};\nfunction copy<T extends object>(o: N<T>, t: T): T {{ return Object.assign({{}}, t); }}\nconsole.log(copy({value}, new P()).m());"
        ),
        "a `P`, whose `m`",
    )]);
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_function_that_calls_itself_with_parts_of_what_it_takes_is_followed() {
    // (D-1607.) The parts double at each call, and the tests hold at each.
    let visit = |children: &str, calls: &str, test: &str| {
        format!(
            "type Tree<T> = {{ v: T; {children} }};\nfunction visit<T extends object>(p: Tree<T>): void {{ const v = p.v; {test} const c = Object.assign({{}}, v); console.log(c === v); {calls} }}\nvisit({{ v: new P() }});"
        )
    };
    let two = "l?: Tree<T>; r?: Tree<T>";
    let calls = "if (p.l) visit(p.l); if (p.r) visit(p.r);";
    let test = "if (v instanceof P) return;";
    for source in [
        visit(two, calls, test),
        visit(
            "l?: Tree<T>; r?: Tree<T>; s?: Tree<T>",
            &format!("{calls} if (p.s) visit(p.s);"),
            test,
        ),
    ] {
        accepted(&format!("{GUARDED}{source}\n"));
    }
    lets_through_all(&[(&visit(two, calls, ""), "a `P`, whose `m`")]);
    // Many parts at each call, and many such functions: each is one list.
    let wide = |functions: usize, parts: usize| {
        let mut source = String::from("type N<T> = { v: T;");
        for part in 0..parts {
            write!(source, " f{part}: N<T>;").unwrap();
        }
        source.push_str(" };\n");
        for at in 0..functions {
            write!(source, "function v{at}<T extends object>(p: N<T>): void {{ const v = p.v; if (v instanceof P) return; const c = Object.assign({{}}, v); console.log(c === v);").unwrap();
            for part in 0..parts {
                write!(source, " v{at}(p.f{part});").unwrap();
            }
            source.push_str(" }\n");
        }
        source.push_str("function go(n: N<P>): void {");
        for at in 0..functions {
            write!(source, " v{at}(n);").unwrap();
        }
        source.push_str(" }\n");
        source
    };
    for (functions, parts) in [(1, 200), (60, 20), (400, 3)] {
        accepted(&format!("{GUARDED}{}", wide(functions, parts)));
    }
    // Functions that each call the one before with two parts.
    let mut chain = String::from(
        "type D = { a: D; b: D };\ntype N<T> = { v: T; a: N<T>; b: N<T> };\nfunction f0<T extends object>(p: N<T>): void { const v = p.v; if (v instanceof P) return; const c = Object.assign({}, v); console.log(c === v); }\n",
    );
    for at in 1..12 {
        let before = at - 1;
        writeln!(
            chain,
            "function f{at}<T extends object>(p: N<T>): void {{ f{before}(p.a); f{before}(p.b); }}"
        )
        .unwrap();
    }
    accepted(&format!(
        "{GUARDED}{chain}function go(n: N<P>): void {{ f11(n); }}\n"
    ));
}

#[test]
fn a_hole_of_a_pattern_beside_a_copy_has_no_name() {
    let copy = "function clone<T extends object>(o: { v: T }): T { const v = o.v; if (v instanceof P) return v; return Object.assign({}, v); }\nconsole.log(clone({ v: new P() }).m());\n";
    for pattern in [
        "const [, b] = [1, 2]; console.log(b);",
        "const [[, b]] = [[1, 2]]; console.log(b);",
        "function second([, b]: [number, number]): number { return b; }\nconsole.log(second([1, 2]));",
    ] {
        accepted(&format!("{GUARDED}{pattern}\n{copy}"));
    }
}

#[test]
fn the_right_tests_that_are_not_read_leave_the_error() {
    // What stays of I-2547, each right in JavaScript, and its repair.
    for (source, row, given) in [
        // The loop may not run, to TypeScript.
        (
            "function clone<T>(t: T): T { for (let i = 0; i < 2; i++) { if (typeof t !== \"object\") return t; } return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
            OVER_BUILT_IN,
            "a function",
        ),
        // A function's type does not say that it has no `m`.
        (
            "function clone<T extends object>(t: T): T { if (\"m\" in t) return Object.assign({}, t); return t; }\nconsole.log(clone(() => 1)());",
            OVER_BUILT_IN,
            "a function",
        ),
        // The program has another class of the members, which may be held there.
        (
            "function clone<T extends object>(t: T): T { if (t instanceof P) return t; return Object.assign({}, t); }\nconsole.log(clone(view()).m());",
            HELD_SOURCE,
            "a value of type `Readonly<P>`, whose `m`",
        ),
    ] {
        let_through(&format!("{GUARDED}{source}\n"), row, given);
    }
    for source in [
        "function clone<T>(t: T): T { if (typeof t !== \"object\" || t === null) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
        "function clone<T extends object>(t: T): T { if (typeof t === \"function\") return t; if (\"m\" in t) return Object.assign({}, t); return t; }\nconsole.log(clone(() => 1)());",
        "function clone<T extends object>(t: T): T { if (t instanceof P) return t; if (t instanceof Twin) return t; return Object.assign({}, t); }\nconsole.log(clone(view()).m());",
    ] {
        accepted(&format!("{GUARDED}{source}\n"));
    }
}

#[test]
fn conditions_within_conditions_before_a_copy_are_asked_in_bounded_time() {
    let start = Instant::now();
    let nested = |leaf: &str| {
        let mut test = leaf.to_string();
        for _ in 0..40 {
            test = format!("({test} ? {leaf} : flag)");
        }
        test
    };
    found(&format!(
        "{GUARDED}let flag = false;\nfunction clone<T extends object>(t: T): T {{ if ({}) return t; return Object.assign({{}}, t); }}\nconsole.log(clone(new P()).m());\n",
        nested("isP(t)")
    ));
    // Guards that each ask the one before twice.
    let mut source = String::from("function g0(v: unknown): v is P { return v instanceof P; }\n");
    for at in 1..200 {
        let before = at - 1;
        writeln!(
            source,
            "function g{at}(v: unknown): v is P {{ return g{before}(v) || g{before}(v); }}"
        )
        .unwrap();
    }
    accepted(&format!(
        "{GUARDED}{source}function clone<T extends object>(t: T): T {{ if (g199(t)) return t; return Object.assign({{}}, t); }}\nconsole.log(clone(new P()).m());\n"
    ));
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_test_tells_a_branded_value_and_a_function_by_what_typeof_gives() {
    // A branded primitive or function is no object, whatever its brand is; and
    // a function no `object` by `typeof`.
    for (source, given) in [
        (
            "type Id = string & { readonly brand: \"id\" };\nfunction clone<T>(t: T): T { if (typeof t === \"object\") return t; return Object.assign({}, t); }\nfunction f(id: Id): void { console.log(clone(id)); }\nconsole.log(f);\n",
            "a `string`, and the copy is an object",
        ),
        (
            "function clone<T>(t: T): T { if (typeof t === \"object\") return t; return Object.assign({}, t); }\nfunction f(k: (() => number) & { tag: string }): void { console.log(clone(k)); }\nconsole.log(f);\n",
            "a function",
        ),
        (
            "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction clone<T>(t: T): T { if (isObject(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());\n",
            "a function",
        ),
    ] {
        let_through(source, OVER_BUILT_IN, given);
    }
}

#[test]
fn past_a_bound_of_the_search_by_the_tests_the_error_stands() {
    let calling = |count: usize, last: &str| {
        let mut source = format!(
            "{GUARDED}function copy<T extends object>(t: T): T {{ return Object.assign({{}}, t); }}\n"
        );
        for at in 0..count {
            let test = if at + 1 == count {
                last
            } else {
                "if (u instanceof P) return u;"
            };
            writeln!(
                source,
                "function g{at}<U extends object>(u: U): U {{ {test} return copy(u); }}\nconsole.log(g{at}(new P()).m());"
            )
            .unwrap();
        }
        source
    };
    let tested = "if (u instanceof P) return u;";
    accepted(&calling(100, tested));
    let given = "a `P`, whose `m`";
    let_through(&calling(100, ""), HELD_SOURCE, given);
    // More functions than the lists that one source is followed through.
    let_through(&calling(300, tested), HELD_SOURCE, given);
    let_through(&calling(300, ""), HELD_SOURCE, given);
    // More copies, each of values of more types, than the walks of a program.
    let mut source = format!(
        "{GUARDED}function clone<T extends object>(t: T): object[] {{ const r: object[] = []; if (t instanceof P) return r;\n"
    );
    for at in 0..420 {
        writeln!(source, "r.push(Object.assign({{ a{at}: 1 }}, t));").unwrap();
    }
    source.push_str("return r; }\n");
    for at in 0..40 {
        writeln!(
            source,
            "class P{at} extends P {{ y{at} = 1; }}\nclone(new P{at}());"
        )
        .unwrap();
    }
    let errors = found(&source);
    assert!(
        !errors.is_empty()
            && errors.len() < 420
            && errors.iter().all(|error| error.2 == HELD_SOURCE.1),
        "{} errors",
        errors.len()
    );
}

#[test]
fn a_value_that_a_test_lets_through_to_the_copy_is_an_error_of_an_object_assign() {
    const OBJECT: &str = " extends object";
    for (bound, body, call, (row, given)) in [
        // A test of another value, or that lets this one through.
        (
            "",
            "if (typeof t === \"object\" && t !== null) return Object.assign({}, t); return t;",
            "clone([1, 2]).length",
            (GIVEN_BUILT_IN, "a `number[]`, whose `length`"),
        ),
        (
            OBJECT,
            "if (t instanceof Sub) return t; return Object.assign({}, t);",
            "clone(new P()).m()",
            (HELD_SOURCE, "a `P`, whose `m`"),
        ),
        (
            OBJECT,
            "if (t instanceof P) { console.log(Object.assign({}, t)); } return t;",
            "clone(new P())",
            (HELD_SOURCE, "a `P`, whose `m`"),
        ),
        // A class of the same shape: a predicate is `false` of it too.
        (
            OBJECT,
            "if (t instanceof P) return t; return Object.assign({}, t);",
            "clone(new Twin()).m()",
            (HELD_SOURCE, "a `Twin`, whose `m`"),
        ),
        (
            OBJECT,
            "if (isP(t)) return t; return Object.assign({}, t);",
            "clone(new Twin()).m()",
            (HELD_SOURCE, "a `Twin`, whose `m`"),
        ),
        (
            OBJECT,
            "if (isP(t)) return t; return Object.assign({}, t);",
            "clone(held()).m()",
            (HELD_SOURCE, "a value of type `I`, whose `m`"),
        ),
        // One of two values is let through, and it is named.
        (
            "",
            "if (Array.isArray(t)) return t; return Object.assign({}, t);",
            "clone([1]).length, clone(\"ab\").length",
            (OVER_BUILT_IN, "a `string`"),
        ),
        (
            OBJECT,
            "if (Array.isArray(t)) return t; return Object.assign({}, t);",
            "clone<number[] | P>([1])",
            (HELD_SOURCE, "a `P`, whose `m`"),
        ),
        // The parameter is given another value after the test.
        (
            OBJECT,
            "const o = t; if (t instanceof P) { t = o; } return Object.assign({}, t);",
            "clone(new P()).m()",
            (HELD_SOURCE, "a `P`, whose `m`"),
        ),
    ] {
        rejected(
            &format!("{}console.log({call});\n", cloning(bound, body)),
            row,
            "t",
            &[given],
        );
    }
    for (source, at) in [
        // One caller tests the value, and another does not.
        (
            "function copy<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction clone<U extends object>(u: U): U { if (u instanceof P) return u; return copy(u); }\nfunction other<U extends object>(u: U): U { return copy(u); }\nconsole.log(clone(new P()).m(), other(new P()).m());\n",
            "t",
        ),
        // The value tested is no source's: another call, a field that another
        // call sets, a parameter that is given another value, an element.
        (
            "function pick<T extends object>(a: T, b: T): T { return Object.assign({}, b); }\nfunction clone<U extends object>(u: U, w: U): U { if (u instanceof P) return u; return pick(u, w); }\nconsole.log(clone(new P(), new P()).m());\n",
            "b",
        ),
        (
            "class Box<T extends object> { v: T; constructor(v: T) { this.v = v; } set(v: T): void { this.v = v; } copy(): T { return Object.assign({}, this.v); } }\nfunction clone<U extends object>(u: U, w: U): U { if (u instanceof P) return u; const b = new Box(u); b.set(w); return b.copy(); }\nconsole.log(clone(new P(), new P()).m());\n",
            "this.v",
        ),
        (
            "function copy<T extends object>(t: T, d: T): T { t = d; return Object.assign({}, t); }\nfunction clone<U extends object>(u: U, w: U): U { if (u instanceof P) return u; return copy(u, w); }\nconsole.log(clone(new P(), new P()).m());\n",
            "t",
        ),
        (
            "function all<T extends object>(ts: T[]): T[] { return ts.map((t) => Object.assign({}, t)); }\nfunction clone<U extends object>(us: U[]): U[] { if (us instanceof P) return us; return all(us); }\nconsole.log(clone([new P()])[0]?.m());\n",
            "t",
        ),
    ] {
        rejected(
            &format!("{GUARDED}{source}"),
            HELD_SOURCE,
            at,
            &["a `P`, whose `m`"],
        );
    }
}

#[test]
fn a_predicate_of_many_type_arguments_within_one_another_is_asked_in_bounded_time() {
    // `name(within)`: a type of the class or classes, each argument `within`.
    let program = |classes: &str, name: &dyn Fn(&str) -> String, deep: usize, made: &[String]| {
        let tests: Vec<String> = made
            .iter()
            .map(|class| format!("v instanceof {class}"))
            .collect();
        let (test, class) = (tests.join(" || "), made.first().unwrap());
        // (What is given is of a class that extends the one claimed: of the very
        // type claimed nothing is compared. And no body of a method is read.)
        let mut source = format!("{GUARDED}{classes}type T0 = P;\ntype S0 = Sub;\n");
        for at in 1..=deep {
            for of in ["T", "S"] {
                let within = name(&format!("{of}{}", at - 1));
                writeln!(source, "type {of}{at} = {within};").unwrap();
            }
        }
        writeln!(
            source,
            "class G {{ static isT(v: unknown): v is T{deep} {{ return {test}; }} }}\nfunction c<T extends object>(t: T): object {{ if (G.isT(t)) return t; return Object.assign({{ z: 1 }}, t); }}\nfunction f(t: S{deep}): object {{ return c(t); }}\nconsole.log(f(new {class}()));"
        )
        .unwrap();
        source
    };
    let one_class = |wide: usize| {
        let parameters: Vec<String> = (0..wide).map(|at| format!("A{at}")).collect();
        let fields: Vec<String> = (0..wide).map(|at| format!("f{at}?: A{at};")).collect();
        format!(
            "class W<{}> {{ {} m(): number {{ return 1; }} }}\n",
            parameters.join(", "),
            fields.join(" ")
        )
    };
    let of_one = |wide: usize| move |within: &str| format!("W<{}>", vec![within; wide].join(", "));
    let many_classes = |wide: usize| {
        let classes: Vec<String> = (0..wide)
            .map(|at| {
                format!("class K{at}<A> {{ a?: A; k{at} = 1; m(): number {{ return 1; }} }}\n")
            })
            .collect();
        classes.concat()
    };
    let of_many = |wide: usize| {
        move |within: &str| {
            let members: Vec<String> = (0..wide).map(|at| format!("K{at}<{within}>")).collect();
            members.join(" | ")
        }
    };
    let w = [String::from("W")];
    let k = |wide: usize| -> Vec<String> { (0..wide).map(|at| format!("K{at}")).collect() };
    // (That the guard's body tests no argument is an error of its own.)
    let copies = |source: String| {
        let errors = found(&source);
        errors
            .iter()
            .filter(|error| error.2 == HELD_SOURCE.1)
            .count()
    };
    assert_eq!(copies(program(&one_class(3), &of_one(3), 3, &w)), 0);
    assert_eq!(copies(program(&many_classes(3), &of_many(3), 2, &k(3))), 0);
    // (Without the test of the value both are copied.)
    let untested = |source: String| source.replace("if (G.isT(t)) return t; ", "");
    assert_eq!(
        copies(untested(program(&one_class(3), &of_one(3), 3, &w))),
        1
    );
    assert_eq!(
        copies(untested(program(&many_classes(3), &of_many(3), 2, &k(3)))),
        1
    );
    // Past the pairs that one question compares, the error stands.
    assert_eq!(copies(program(&one_class(40), &of_one(40), 2, &w)), 1);
    assert_eq!(
        copies(program(&many_classes(30), &of_many(30), 2, &k(30))),
        1
    );
    // (These types are larger than the lowering writes.)
    let start = Instant::now();
    typecheck_to_typed_ast(&program(&one_class(40), &of_one(40), 7, &w), FILE);
    typecheck_to_typed_ast(&program(&many_classes(20), &of_many(20), 7, &k(20)), FILE);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn the_tests_before_many_copies_are_asked_in_bounded_time() {
    let start = Instant::now();
    // Many copies past many tests in one function, of many calls.
    let mut source = format!(
        "{GUARDED}function clone<T extends object>(t: T): object[] {{ const r: object[] = [];\n"
    );
    for at in 0..400 {
        writeln!(
            source,
            "if (t instanceof P) return r; r.push(Object.assign({{ a{at}: 1 }}, t));"
        )
        .unwrap();
    }
    source.push_str("return r; }\n");
    for at in 0..400 {
        writeln!(source, "clone(new P()); clone({{ b{at}: 1 }});").unwrap();
    }
    accepted(&source);
    // A chain of functions, each of which tests the value and passes it on.
    let mut chain = format!(
        "{GUARDED}function f0<T extends object>(t: T): object {{ return Object.assign({{}}, t); }}\n"
    );
    for at in 1..=30 {
        let next = at - 1;
        writeln!(
            chain,
            "function f{at}<T extends object>(t: T): object {{ if (t instanceof Twin) return t; return f{next}(t); }}"
        )
        .unwrap();
    }
    accepted(&format!("{chain}console.log(f30(new Twin()));\n"));
    // A name for a name, and so on, of which each is copied, in many calls.
    let mut names = format!(
        "{GUARDED}function clone<T extends object>(t: T): object[] {{ const r: object[] = []; if (t instanceof P) return r; const a0 = t;\n"
    );
    for at in 1..400 {
        let before = at - 1;
        writeln!(names, "const a{at} = a{before};").unwrap();
    }
    for at in 0..400 {
        writeln!(names, "r.push(Object.assign({{ k{at}: 1 }}, a399));").unwrap();
    }
    names.push_str("return r; }\nfunction f(p: P): void {\n");
    for _ in 0..400 {
        names.push_str("clone(p);\n");
    }
    names.push_str("}\nconsole.log(f);\n");
    found(&names);
    // Many classes that a value held at an interface may be of, in many calls.
    let mut held = format!(
        "{GUARDED}function clone<T extends object>(t: T): object[] {{ const r: object[] = []; if (t instanceof P || t instanceof Twin) return r;\n"
    );
    for at in 0..100 {
        writeln!(held, "r.push(Object.assign({{ k{at}: 1 }}, t));").unwrap();
    }
    held.push_str("return r; }\nfunction f(p: I): void {\n");
    for _ in 0..400 {
        held.push_str("clone(p);\n");
    }
    held.push_str("}\nconsole.log(f);\n");
    for at in 0..150 {
        writeln!(held, "class C{at} extends P {{ y{at} = 1; }}").unwrap();
    }
    accepted(&held);
    // Two functions that pass the value to each other: the error stands.
    rejected(
        &format!(
            "{GUARDED}function a<T extends object>(t: T, n: number): T {{ if (n > 0) return b(t, n - 1); return Object.assign({{}}, t); }}\nfunction b<T extends object>(t: T, n: number): T {{ return a(t, n); }}\nconsole.log(b(new P(), 2).m());\n"
        ),
        HELD_SOURCE,
        "t",
        &["a `P`, whose `m`"],
    );
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_call_in_a_functions_body_within_a_propertys_call_is_inferred_again() {
    const CALLS: &str = "interface P { x: number }
class U { cur: P = { x: 1 }; m: Map<string, number> = new Map(); xs: { id: number }[] = []; }
function made<T>(): T | undefined { return undefined; }
function run<T>(k: () => T): T { return k(); }
function given<T, R>(t: T, k: (t: T) => R): R { return k(t); }
";
    for property in [
        "cur: run(() => made())",
        "cur: run(() => { return made(); })",
        "cur: run(function () { return made(); })",
        "cur: run(() => run(() => made()))",
        "cur: run(() => (u.cur.x > 0 ? made() : { x: 2 }))",
        "cur: given(1, (n) => (n > 0 ? made() : { x: n }))",
        // The body tells nothing of it: `unknown`, which TypeScript takes for
        // no `P` in the place either.
        "cur: run(() => { const q = made(); return q; })",
    ] {
        rejected(
            &format!(
                "{CALLS}function f(u: U): void {{ Object.assign(u, {{ {property} }}); }}\nconsole.log(f);\n"
            ),
            INFERRED_SOURCE,
            &format!("{{ {property} }}"),
            &["`cur`"],
        );
    }
    for property in [
        "cur: run(() => ({ x: 2 }))",
        "cur: run(() => made() ?? { x: 2 })",
        "cur: run((): P => ({ x: 2 }))",
        "cur: given(1, (n) => ({ x: n }))",
        "m: run(() => new Map())",
        "xs: run(() => [1].map((id) => ({ id })))",
    ] {
        accepted(&format!(
            "{CALLS}function f(u: U): void {{ Object.assign(u, {{ {property} }}); }}\nconsole.log(f);\n"
        ));
    }
}

/// That `source` has one error, TypeScript's, at `at`, of `message`.
fn mistyped(source: &str, at: &str, message: &str) {
    let found = found(source);
    assert!(
        matches!(found.as_slice(), [one] if one.0 == at && one.1.starts_with("TS")
            && one.3 == message),
        "{source}\n{found:#?}"
    );
}

#[test]
fn a_key_read_off_a_copy_of_an_object_assigns_value_is_of_the_members_it_names() {
    const MESSAGE: &str = "Type 'string | number' is not assignable to type 'number'.";
    for copy in [
        "{ ...VALUE }",
        "{ ...{ ...VALUE } }",
        "Object.assign({}, new C(), VALUE)",
        "Object.assign({}, Object.assign(new C(), m))",
        "Object.assign(VALUE, { y: 1 })",
    ] {
        let copy = copy.replace(
            "VALUE",
            "Object.assign({ n: 1, z: \"a\" as string | number }, m)",
        );
        mistyped(
            &format!(
                "class C {{ n = 1; z = \"a\" as string | number; }}\nfunction f(m: Record<string, number>, k: string): number {{ const r = {copy}; const v: number = r[k]; return v; }}\nconsole.log(f({{}}, \"z\"));\n"
            ),
            "v",
            MESSAGE,
        );
    }
    mistyped(
        "function f(m: Record<string, number>, k: string): number { const { ...r } = Object.assign({ n: 1, z: \"a\" as string | number }, m); const v: number = r[k]; return v; }\nconsole.log(f({}, \"z\"));\n",
        "v",
        MESSAGE,
    );
    accepted(
        "function f(m: Record<string, number>, k: string): string { const r = { ...Object.assign({ n: 1, z: \"a\" as string | number }, m) }; const { n, ...q } = r; r[k] = 5; return `${r[k]}${r.n}${q[k]}${n}`; }\nconsole.log(f({}, \"z\"));\n",
    );
}

#[test]
fn what_an_index_writes_onto_an_object_assigns_value_of_an_array_stays_typescripts() {
    const DECLARE: &str =
        "function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }\n";
    mistyped(
        "function f(xs: number[], i: number): void { const r = Object.assign({ 5: \"x\" as string | number }, xs); r[i] = \"s\"; console.log(r); }\nconsole.log(f);\n",
        "r[i]",
        "Type 'string' is not assignable to type 'number'.",
    );
    mistyped(
        "function f(xs: number[], i: number): void { const r = { ...Object.assign({ 5: \"x\" as string | number | boolean }, Object.assign({ 6: true as number | boolean }, xs)) }; r[i] = \"s\"; console.log(r); }\nconsole.log(f);\n",
        "r[i]",
        "Type 'string' is not assignable to type 'number'.",
    );
    mistyped(
        &format!(
            "{DECLARE}function f(xs: number[], i: number): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); set(r, i, \"s\"); console.log(r); }}\nconsole.log(f);\n"
        ),
        "\"s\"",
        "Argument of type 'string' is not assignable to parameter of type 'number'.",
    );
    accepted(&format!(
        "{DECLARE}function f(xs: number[], i: number): string {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); r[i] = 2; r[5] = \"y\"; set(r, i, 3); const v: string | number = r[i]; return String(v); }}\nconsole.log(f([1], 0));\n"
    ));
}

#[test]
fn a_key_reads_an_inferred_member_where_nothing_is_inferred_from_the_read() {
    // A field with no type written, whose class is declared below, read where a
    // function above asks for the return type (I-2066).
    mistyped(
        "function top(): number { const v: number = g(new Q(), [2], 0); return v; }
function g(q: Q, xs: number[], i: number) { return Object.assign({}, q, xs)[i]; }
class Q { 0 = [1].length > 0 ? 1 : \"a\"; }
console.log(top());
",
        "v",
        "Type 'string | number' is not assignable to type 'number'.",
    );
    // A function with no return type written that returns nothing of the read.
    mistyped(
        "const twice = (n: number) => n * 2;\nfunction f(m: Record<string, number>, k: string): void { const v: number = Object.assign({ x: 1, twice }, m)[k]; console.log(v); }\nconsole.log(f);\n",
        "v",
        "Type 'number | ((n: number) => number)' is not assignable to type 'number'.",
    );
    // What the member is inferred from leads back to the read: TypeScript's
    // type, and no cycle.
    for program in [
        "class A { x = 1; m3(k: string) { return rd(new A(), k); } }\nconsole.log(new A().m3(\"x\"));",
        "const o = { x: 1, o: { f(k: string) { return rd(o, k); } } };\nconsole.log(o.o.f(\"x\"));",
        "class A { x = 1; v = rd(new B(), \"x\"); }\nclass B { x = 1; w: number[] = []; get g() { return rd(new B(), \"x\"); } }\nconsole.log(new A().v);",
        "const o = { x: 1, k: (s: string) => f(s) };\nfunction f(k: string) { return Object.assign(o, m)[k]; }\nconsole.log(f(\"x\"));",
        "const xs: number[] = [];\nconst o = { 0: 1, 1: (n: number) => f(n) };\nfunction f(i: number) { return Object.assign(o, xs)[i]; }\nconsole.log(f(0));",
        "function f(k: string) { return Object.assign(new A(), m)[k]; }\nclass A { x = 1; y = helper(); }\nfunction helper() { return typeof f(\"x\"); }\nconsole.log(f(\"x\"));",
        "function f(k: string) { const a = new A(); for (const [n] of Object.entries(a)) { k = n; } return Object.assign(a, m)[k]; }\nclass A { x = 1; get y() { return f(\"x\") === 1; } }\nconsole.log(f(\"x\"));",
    ] {
        accepted(&format!(
            "const m: Record<string, number> = {{}};\nfunction rd<T extends object>(a: T, k: string) {{ return Object.assign(a, m)[k]; }}\n{program}\n"
        ));
    }
}

#[test]
fn reads_by_keys_beside_inferred_members_are_decided_in_bounded_time() {
    // Each class's fields are inferred by the next one's reads.
    let time = |count: usize| {
        let mut source = String::from(
            "const m: Record<string, number> = {};\nfunction rd<T extends object>(a: T, k: string) { return Object.assign(a, m)[k]; }\n",
        );
        for at in 0..count {
            // (Each type is written within that of the read before it: ten deep.)
            let next = if at % 10 == 9 { count } else { at + 1 };
            writeln!(
                source,
                "class C{at} {{ x = 1; y{at} = [{at}].length; f{at}(k: string) {{ return rd(new C{next}(), k); }} g{at}(k: string) {{ const v = Object.assign(new C{at}(), m)[k]; if (typeof v === \"number\") {{ return v; }} return 0; }} }}"
            )
            .unwrap();
        }
        writeln!(
            source,
            "class C{count} {{ x = 1; }}\nconsole.log(new C0().f0(\"x\"));"
        )
        .unwrap();
        let start = Instant::now();
        accepted(&source);
        start.elapsed()
    };
    time(10);
    let (small, large) = (time(75), time(300));
    assert!(
        large < small * 10 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn functions_passed_as_values_are_decided_in_bounded_time() {
    let time = |count: usize| {
        let mut source = format!("{DECLARED}{FAILURES}");
        for at in 0..count {
            writeln!(
                source,
                "function g{at}<T extends object>(t: T) {{ return Object.assign({{}}, t); }}
interface I{at} extends MyErr {{ i{at}: number }}
const h{at}: (f: Fields) => {{ x: number }} = g{at};
console.log([{{ a{at}: {at} }}].map(g{at}), h{at}({{ x: {at} }}), g{at}(new E2(\"m\")));
function c{at}(i: I{at}, u: {{ n: number }}): void {{ console.log({{ ...i }}); Object.assign(u, {{ n: [{at}].map((n) => [n].map((q) => q)).length }}); }}"
            )
            .unwrap();
        }
        let start = Instant::now();
        let found = found(&source);
        let elapsed = start.elapsed();
        assert_eq!(found.len(), 2 * count, "{:#?}", found.last());
        elapsed
    };
    time(10);
    let (small, large) = (time(75), time(300));
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_getter_and_a_mapped_type_read_an_object_assigns_value_of_an_array_as_its_signature_has_it() {
    const DECLARE: &str = "function get<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }
function ro<T>(t: T): Readonly<T> { return t; }
type Copy<T> = { [K in keyof T]: T[K] };
const xs: number[] = [1];
const i: number = 5;
const r = Object.assign({ 5: \"x\" as string | number }, xs);
";
    const MESSAGE: &str = "Type 'string | number' is not assignable to type 'number'.";
    for read in ["get(r, i)", "ro(r)[i]", "(r as (typeof r))[i]"] {
        mistyped(
            &format!("{DECLARE}const v: number = {read};\nconsole.log(v);\n"),
            "v",
            MESSAGE,
        );
    }
    for program in [
        "const q: Readonly<typeof r> = r;\nconsole.log(q[5]);",
        "const q: Copy<typeof r> = r;\nconsole.log(q[5]);",
        "const v: (typeof r)[number] = r[i];\nconsole.log(v);",
        "function f(t: Readonly<typeof r>): string { return String(t[i]); }\nconsole.log(f(r));",
        "const q: Readonly<typeof r> = { ...r };\nconsole.log(ro(q)[i]);",
    ] {
        accepted(&format!("{DECLARE}{program}\n"));
    }
}

#[test]
fn what_an_index_writes_is_what_each_signature_of_the_value_takes() {
    for (value, written, message) in [
        // Two arrays, of which one takes a `string`.
        (
            "Object.assign({ 5: true as boolean | string | number }, xs, ys)",
            "\"s\"",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "Object.assign(Object.assign({ 5: true as boolean | string | number }, xs), ys)",
            "\"s\"",
            "Type 'string' is not assignable to type 'number'.",
        ),
        // Two spreads: TypeScript's signature is of both types.
        (
            "{ ...Object.assign({ 5: \"x\" as string | number }, ys), ...Object.assign({ 5: \"x\" as string | boolean }, bs) }",
            "\"s\"",
            "Type '\"s\"' is not assignable to type 'number | boolean'.",
        ),
    ] {
        mistyped(
            &format!(
                "function f(xs: (string | number)[], ys: number[], bs: boolean[], i: number): void {{ const r = {value}; r[i] = {written}; console.log(r); }}\nconsole.log(f);\n"
            ),
            "r[i]",
            message,
        );
    }
    // A `string` key writes by the other signature alone.
    accepted(
        "function f(ys: number[], m: Record<string, string | number>, k: string): void { const r = Object.assign({ 5: \"x\" as string | number }, ys, m); r[k] = \"s\"; console.log(r); }\nconsole.log(f);\n",
    );
}

#[test]
fn a_member_inferred_through_an_index_is_read_by_a_key() {
    const DECLARE: &str = "const m: Record<string, number> = {};
const rows = [\"s\"];
const at: number = 0;
function rd<T extends object>(a: T, k: string) { return Object.assign({}, a, m)[k]; }
";
    for (program, message) in [
        (
            "class C { n = 1; first = rows[at]; }\nfunction show(k: string) { return rd(new C(), k); }\nconst v: number = show(\"first\");",
            "Type 'string | number' is not assignable to type 'number'.",
        ),
        // The class below what asks.
        (
            "function show(k: string) { return rd(new C(), k); }\nclass C { n = 1; first = rows[at]; }\nconst v: number = show(\"first\");",
            "Type 'string | number' is not assignable to type 'number'.",
        ),
        (
            "const o = { n: 1, at: (i: number) => rows[i] };\nconst v: number = rd(o, \"at\" as string);",
            "Type 'number | ((i: number) => string)' is not assignable to type 'number'.",
        ),
    ] {
        mistyped(
            &format!("{DECLARE}{program}\nconsole.log(v);\n"),
            "v",
            message,
        );
    }
    // By an index the member is inferred from the read, through `this` too:
    // TypeScript's type, and no cycle.
    for program in [
        "class A { x = 1; y = rows[typeof this.f(\"x\") === \"number\" ? 0 : 1]; f(k: string) { return onto(new A(), k); } }\nconsole.log(new A().f(\"x\"));",
        "class A { x = 1; list = [() => onto(new A(), \"x\")]; get g() { return this.list[at]?.(); } }\nconsole.log(new A().g);",
        "class A { x = 1; ys = [2]; y = whole(this); }\nfunction whole(a: A) { return typeof onto(a, \"x\") + typeof a.ys[at]; }\nconsole.log(new A().y);",
    ] {
        accepted(&format!(
            "{DECLARE}function onto<T extends object>(a: T, k: string) {{ return Object.assign(a, m)[k]; }}\n{program}\n"
        ));
    }
}

#[test]
fn a_function_that_returns_a_read_that_holds_it_returns_an_object_for_itself() {
    // `inner` holds a function that returns the read of it.
    let program = |properties: usize, read: &str| {
        let mut held = String::new();
        for at in 0..properties {
            write!(held, ", p{at}: {{ q{at}: 0 }}").unwrap();
        }
        format!(
            "const m: Record<string, number> = {{ x: 1 }};\nconst inner = {{ f: () => o.read(\"z\"){held} }};\nconst o = {{ read: (k: string) => {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return r[k]; }} }};\n{read}\n"
        )
    };
    mistyped(
        &program(0, "const v: number = o.read(\"z\");\nconsole.log(v);"),
        "v",
        "Type 'number | { f: () => number | {}; }' is not assignable to type 'number'.",
    );
    for properties in [0, 300] {
        accepted(&program(
            properties,
            "const v = o.read(\"z\");\nconsole.log(typeof v === \"number\" ? v : typeof v.f());",
        ));
    }
    // Past the types that are read for it the type names itself.
    let found = found(&program(4_200, "console.log(typeof o.read(\"z\"));"));
    assert!(
        found.iter().all(|one| one.1 == "STC0025") && !found.is_empty(),
        "{found:#?}"
    );
}

#[test]
fn a_function_that_is_named_as_the_one_of_a_read_keeps_its_type() {
    // By their names alone these may return what is read.
    for program in [
        "const other = { read: (k: string) => k.length };
const inner = { f: () => other.read(\"z\") };
const o = { read: (k: string) => { const r = Object.assign({ z: inner, y: 1 }, m); return r[k]; } };
function use(v: number | { f: () => number }): number { return typeof v === \"number\" ? v : v.f(); }
console.log(use(o.read(\"z\")));",
        "class Other { get(k: string) { return k.length; } }
const inner = { size: () => new Other().get(\"abc\") };
class Store { get(k: string) { return Object.assign({ z: inner, y: 1 }, m)[k]; } }
function use(v: number | { size: () => number }): number { return typeof v === \"number\" ? v : v.size(); }
console.log(use(new Store().get(\"z\")));",
        "const other = { read: (k: string) => k.length };
const inner = [() => other.read(\"z\")];
const o = { read: (k: string) => { const r = Object.assign({ z: inner, y: 1 }, m); return r[k]; } };
function use(v: number | (() => number)[]): number { return typeof v === \"number\" ? v : v.length; }
console.log(use(o.read(\"z\")));",
        "const other = { read: (k: string) => k.length };
const o = { inner: { f: () => other.read(\"z\") }, read: (k: string) => rd({ z: o.inner, y: 1 }, k) };
function rd<T extends object>(a: T, k: string) { return Object.assign(a, m)[k]; }
function use(v: number | { f: () => number }): number { return typeof v === \"number\" ? v : v.f(); }
console.log(use(rd({ z: { f: () => other.read(\"z\") }, y: 1 }, \"z\")));",
    ] {
        accepted(&format!(
            "const m: Record<string, number> = {{}};\n{program}\n"
        ));
    }
}

#[test]
fn what_a_key_read_of_an_object_assigns_value_is_written_back_to_it() {
    const DECLARE: &str = "function get<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }
function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }
";
    for body in [
        "r[j] = r[i];",
        "[r[i], r[j]] = [r[j], r[i]];",
        "[r[i], r[j]] = [7, 8]; ({ a: r[j] } = { a: 9 });",
        "const t = r[i]; r[i] = r[j]; r[j] = t;",
        "if (r[i]) { r[j] = r[i]; }",
        "const t = r[i]; if (typeof t !== \"boolean\") { r[j] = t; }",
        "r[j] = i > 0 ? r[i] : 0;",
        "r[j] = (r[i] || 1);",
        "const t = r[i] || 1; r[j] = t;",
        "[r[i], r[j]] = [r[j] || 1, r[i]];",
        "set(r, j, get(r, i));",
        "set(r, j, r[i]);",
        "for (const n of xs) { r[n] = r[i]; }",
        // What an operator takes of a part tells nothing of the read.
        "const m = new Map([[1, r[i]]]); r[j] = m.get(1) ?? 1;",
        "r[j] = [r[i]].pop() ?? 1; r[j] = ([r[i]].pop())!;",
        "const o: { a?: number } = {}; r[j] = o.a ?? r[i]; r[j] = o.a || r[i];",
        "r[j] = r[i] ?? undefined ?? 1; r[j] = (i > 0 ? undefined : r[i]) ?? 1;",
        "const c = i > 0 ? r[i] : null; r[j] = c ?? 1;",
        "const e = [r[i], undefined][0]; r[j] = e ?? 0;",
        "set(r, j, [r[i]].pop() ?? 1);",
        "r[j] = (i > 0 && r[i]) || 1; r[j] = ((r[i] && \"\") || 1);",
        // TypeScript has no right side where it knows the left one.
        "r[j] = r[i] ?? \"s\";",
        "r[j] = r[i] = r[j] ?? 1; r[j] = (console.log(), r[i]);",
        "if (typeof r[i] === \"string\") { r[j] = r[i]; r[j] = [r[i]][0] ?? 1; }",
        "if (typeof r[i] === \"string\" && typeof r[j] === \"string\") { r[i] = r[i] + r[j]; }",
        "[r[i]].forEach((v) => { if (typeof v === \"string\") { r[j] = v; } });",
        "const { v } = { v: r[i] }; if (typeof v === \"string\") { r[j] = v; }",
        "const v = r[i]; const { p } = { p: typeof v === \"string\" ? r[i] + v : 1 }; r[j] = p;",
        "const v = r[i]; if (typeof v !== \"string\") { r[j] = typeof v === \"string\" ? v + r[i] : 1; }",
        // A loop's target is as a pattern's.
        "for (r[j] of [r[i]]) { console.log(r[j]); } for ((r[j]) of xs) { console.log(r[j]); }",
    ] {
        accepted(&format!(
            "{DECLARE}function f(xs: number[], i: number, j: number): void {{ const r = Object.assign({{ 5: \"x\" as string | number | boolean }}, xs); {body} console.log(r); }}\nconsole.log(f);\n"
        ));
    }
    for (body, at, message) in [
        (
            "r[j] = i > 0 ? r[i] : \"s\";",
            "r[j]",
            "Type 'string | number | boolean' is not assignable to type 'number'.",
        ),
        (
            "const s = String(r[i]) || \"t\"; r[j] = s;",
            "r[j]",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "const s: string | number = \"s\"; r[j] = s;",
            "r[j]",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "if (typeof r[i] === \"string\") { r[j] = String(r[i]) || \"s\"; }",
            "r[j]",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "r[j] = r[i] || \"s\";",
            "r[j]",
            "Type 'string | number | true' is not assignable to type 'number'.",
        ),
        (
            "r[j] = (i > 0 ? undefined : xs[i]) ?? \"s\";",
            "r[j]",
            "Type 'number | \"s\"' is not assignable to type 'number'.",
        ),
    ] {
        let source = format!(
            "function f(xs: number[], i: number, j: number): void {{ const r = Object.assign({{ 5: \"x\" as string | number | boolean }}, xs); {body} console.log(r); }}\nconsole.log(f);\n"
        );
        mistyped(&source, at, message);
    }
}

#[test]
fn each_form_of_a_write_by_a_key_that_typescript_rejects_is_rejected() {
    // I-2399: what the value holds there is a `string | number`, and what
    // TypeScript has a key write a `number`.
    const DECLARE: &str = "class Box<T> { v: T; constructor(v: T) { this.v = v; } get(): T { return this.v; } }
interface Opt { p: string | number; n: number; f(): string | number }
type Keys<T> = { [K in keyof T]: T[K] };
function id<T>(x: T): T { return x; }
function maybe<T, K extends keyof T>(o: T, k: K, v?: T[K]): void { if (v !== undefined) { o[k] = v; } }
function nullable<T, K extends keyof T>(o: T, k: K, v: T[K] | null): void { if (v !== null) { o[k] = v; } }
function each<T, K extends keyof T>(o: T, k: K, ...v: T[K][]): void { for (const x of v) { o[k] = x; } }
function made<T, K extends keyof T>(o: T, k: K, v: () => T[K]): void { o[k] = v(); }
function update<T, K extends keyof T>(o: T, k: K, v: (old: T[K]) => T[K]): void { o[k] = v(o[k]); }
function list<T, K extends keyof T>(o: T, k: K, v: T[K][]): void { for (const x of v) { o[k] = x; } }
function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }
function pick(b: boolean) { return b ? \"p\" : 3; }
";
    const TEXT: &str = "Type 'string' is not assignable to type 'number'.";
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    const ARGUMENT: &str =
        "Argument of type 'string | number' is not assignable to parameter of type 'number'.";
    let program = |body: &str| {
        format!(
            "{DECLARE}function f(xs: number[], i: number, j: number, u: string | number, opt: Opt, bw: Box<string | number>): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); {body} console.log(r, i, j, u, opt, bw); }}\nconsole.log(f);\n"
        )
    };
    for (body, at, message) in [
        // A parameter whose type holds a `T[K]`.
        (
            "maybe(r, i, \"s\");",
            "\"s\"",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        (
            "nullable(r, i, \"s\");",
            "\"s\"",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        (
            "each(r, i, 1, \"s\");",
            "\"s\"",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        ("made(r, i, () => \"s\");", "\"s\"", TEXT),
        ("list(r, i, [\"s\"]);", "\"s\"", TEXT),
        ("set(r, j, u);", "u", ARGUMENT),
        ("set(r, j, r[5]);", "r[5]", ARGUMENT),
        ("set(r, j, opt.p);", "opt.p", ARGUMENT),
        // A mapped type, of a mapped type too, and one with an optional.
        ("const c: Keys<typeof r> = r; c[i] = \"s\";", "c[i]", TEXT),
        (
            "const c: Keys<Keys<typeof r>> = r; c[i] = \"s\";",
            "c[i]",
            TEXT,
        ),
        // A pattern's target and a loop's.
        ("[r[i]] = [\"s\"];", "r[i]", TEXT),
        ("[r[i], r[j]] = [r[j], \"s\"];", "r[j]", TEXT),
        (
            "({ a: r[i], b: r[j] } = { a: \"s\", b: r[i] });",
            "r[i]",
            TEXT,
        ),
        ("[...[r[i]]] = [\"s\"];", "r[i]", TEXT),
        ("for (r[i] of [\"s\"]) { console.log(i); }", "r[i]", TEXT),
        ("for ([r[i]] of [[u]]) { console.log(i); }", "r[i]", UNION),
        // A source that may hold a `string`, and is no key read's.
        ("r[j] = r[5];", "r[j]", UNION),
        ("r[j] = u;", "r[j]", UNION),
        ("r[j] = opt.f();", "r[j]", UNION),
        ("r[j] = pick(true);", "r[j]", UNION),
        ("r[j] = bw.get();", "r[j]", UNION),
        ("r[j] = id(bw.v);", "r[j]", UNION),
        ("const { a } = { a: opt.p }; r[j] = a;", "r[j]", UNION),
        ("const [a = u] = [1]; r[j] = a;", "r[j]", UNION),
        (
            "const v: string | number = pick(true); r[j] = v;",
            "r[j]",
            UNION,
        ),
        ("const v = i > 0 ? r[i] : u; r[j] = v;", "r[j]", UNION),
        ("r[j] = i > 0 ? r[i] : u;", "r[j]", UNION),
        // A variable that is initialized with a read is of TypeScript's type.
        ("let t = r[i]; t = \"s\"; r[j] = t;", "t", TEXT),
        ("let t = r[i]; t = u;", "t", UNION),
    ] {
        mistyped(&program(body), at, message);
    }
    for body in [
        // What comes of a read, however far.
        "maybe(r, i, r[j]); nullable(r, i, r[j]); each(r, i, r[j], 1); made(r, i, () => r[j]); update(r, i, (old) => old); list(r, i, [r[j]]);",
        "const c: Keys<typeof r> = r; c[i] = c[j]; c[i] = 1;",
        "[r[i], r[j]] = [r[j], 7]; ({ a: r[i] } = { a: r[j] }); [r[i] = 1] = [r[j]];",
        "for (r[i] of [r[j], 1]) { console.log(i); } for ([r[i]] of [[r[j]]]) { console.log(j); }",
        "const b = new Box(r[i]); r[j] = b.v; r[j] = b.get(); r[j] = id(r[i]); r[j] = [r[i]].map((x) => x)[0] ?? 1;",
        "const g = () => r[i]; r[j] = g(); const o = { a: r[i] }; r[j] = o.a; const { a } = o; r[j] = a;",
        "let t = r[i]; t = r[j]; t = 1; r[j] = t;",
        "const c = { ...{ a: 1 }, v: r[i] }; r[j] = c.v;",
        // A variable of a wider written type that TypeScript narrows to a read.
        "const v: string | number = r[i]; r[j] = v; let w: string | number = \"s\"; w = r[i]; r[j] = w;",
        "opt.p = r[i]; r[j] = opt.p; if (u === r[i]) { r[j] = u; } switch (u) { case r[i]: r[j] = u; }",
        // One whose written type is the read's.
        "const q = r[i]; function g(v: typeof q): void { r[j] = v; } g(q); const w = r[i] as typeof q; r[j] = w;",
        "r[5] = r[i]; r[j] = r[5];",
        // A type parameter that its function has elsewhere too.
        "function by<T, K extends keyof T>(o: T, k: K, v: (o: T) => T[K]): void { o[k] = v(o); } by(r, i, (o) => o[j]);",
        "if (typeof u === \"number\") { r[j] = u; } if (typeof opt.p !== \"string\") { set(r, j, opt.p); }",
    ] {
        accepted(&program(body));
    }
}

#[test]
fn what_a_key_reads_of_a_records_value_is_written_back_where_keys_alone_read_it() {
    // I-2400: the value's signature says `number`.
    const DECLARE: &str =
        "function take(x: Record<string, number>): number { return x[\"y\"] ?? 0; }\n";
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    const VALUE: &str = "const r = Object.assign({ z: \"a\" as string | number }, m);";
    let program = |made: &str, body: &str| {
        format!(
            "{DECLARE}function f(m: Record<string, number>, k: string, j: string, e: \"y\" | \"q\"): void {{ {made} {body} console.log(k, j, take(m)); }}\nconsole.log(f);\n"
        )
    };
    for body in [
        "r[j] = r[k]; console.log(r[j], r.z, `${r[k]}`, r[\"a\" + j]);",
        "const t = r[k]; r[k] = r[j]; r[j] = t;",
        "[r[j], r[k]] = [r[k], r[j]]; for (r[j] of [r[k]]) { console.log(r[`${k}!`]); }",
        "r[j] = r[k]; for (const n in r) { console.log(n); } console.log(Object.keys(r), JSON.stringify(r), r);",
        "if (typeof r[k] === \"string\") { r[j] = r[k]; } r[j]++; r[j] -= 1;",
        "const g = () => { r[j] = r[k]; }; g(); const o = { r: 1 }; console.log(o.r);",
    ] {
        accepted(&program(VALUE, body));
    }
    for (made, body) in [
        // The value is read by its signature.
        (VALUE, "r[j] = r[k]; console.log(take(r));"),
        (VALUE, "r[j] = r[k]; const a = r; console.log(take(a));"),
        (
            VALUE,
            "r[j] = r[k]; const a: Record<string, number> = r; console.log(a[j]);",
        ),
        (
            VALUE,
            "r[j] = r[k]; const n: number = r[\"y\"] ?? 0; console.log(n);",
        ),
        (
            VALUE,
            "r[j] = r[k]; const n: number = r[e] ?? 0; console.log(n);",
        ),
        (
            VALUE,
            "r[j] = r[k]; if (j === \"q\") { console.log(r[j]); }",
        ),
        (
            VALUE,
            "r[j] = r[k]; const { z, ...rest } = r; console.log(z, rest.y);",
        ),
        (VALUE, "r[j] = r[k]; const o = { r }; console.log(o.r.y);"),
        (VALUE, "const g = () => r; r[j] = r[k]; console.log(g);"),
        // It is another's too, which a second call gives a type of its own.
        (
            "const o = { z: \"a\" as string | number }; const r = Object.assign(o, m);",
            "const a = Object.assign(o, { y: 1 }); r[j] = r[k]; console.log(a);",
        ),
        (
            "const o = { z: \"a\" as string | number }; const r = Object.assign(o, m);",
            "r[j] = r[k]; const a = [o]; console.log(a);",
        ),
        (
            "let r = Object.assign({ z: \"a\" as string | number }, m);",
            "r[j] = r[k]; r = Object.assign({ z: \"b\" as string | number }, m); console.log(r.y);",
        ),
        // The key may name a member of another type.
        (
            "const r = Object.assign({ z: \"a\" as string | number, w: 1 }, m);",
            "r[j] = r[k];",
        ),
        // What is written is no read's.
        (VALUE, "r[j] = r.z;"),
    ] {
        mistyped(&program(made, body), "r[j]", UNION);
    }
    // One that the module exports.
    mistyped(
        "const m: Record<string, number> = { y: 1 };\nconst j: string = \"y\";\nexport const r = Object.assign({ z: \"a\" as string | number }, m);\nr[j] = r[j];\n",
        "r[j]",
        UNION,
    );
}

#[test]
fn an_operator_takes_what_a_key_reads_as_javascript_does() {
    // I-2404; what each gives is the parity script's (`1323`).
    const NOT_LOWERED: (&str, &str) = ("STC0025", "not-lowered");
    let program = |ty: &str, body: &str| {
        format!(
            "function f(xs: number[], m: Record<string, number>, i: number, k: string): void {{ const r = Object.assign({{ 5: 1 as {ty} }}, xs); const q = Object.assign({{ z: 1 as {ty} }}, m); let n = 0; {body} console.log(r, q, n, i, k); }}\nconsole.log(f);\n"
        )
    };
    for ty in [
        "string | number",
        "number | boolean",
        "string | number | null",
    ] {
        for body in [
            "r[i]++; r[i]--; ++r[i]; --r[i]; n = r[i]++; n = --r[i];",
            "r[i] -= 1; r[i] *= 2; r[i] **= 2; r[i] |= 1; n = r[i] /= 2;",
            "r[i] += 1; (r[i] += n); void (r[i] += xs.length); for (; n < 2; r[i] += 1) { n++; }",
            "q[k]++; --q[k]; q[k] -= 1; n = q[k]++;",
        ] {
            accepted(&program(ty, body));
        }
    }
    // The operator's own value is of what is held (I-2578): a text too.
    accepted(&program("number | boolean", "n = r[i] += 1;"));
    for body in [
        "const v = (r[i] += 1); console.log(v); i > 0 && (r[i] += 1); i > 0 ? (r[i] += 1) : (r[i] += 2);",
        "const v: string | number = q[k] += 1; const w: string | number = q[k] ??= 1; console.log(v, w);",
        "const v: string | number = r[i] ||= 1; const w: string | number = r[i] &&= 1; console.log(`${v}${w}`);",
        "function g<N extends number>(v: N): void { r[i] += v; q[k] += v; } g(3);",
    ] {
        accepted(&program("string | number", body));
    }
    for (body, at) in [
        ("n = r[i] += 1;", "n"),
        ("n = q[k] += 1;", "n"),
        ("n = r[i] ||= 1;", "n"),
        ("n = q[k] ??= 1;", "n"),
        ("n = r[i] &&= 1;", "n"),
    ] {
        mistyped(
            &program("string | number", body),
            at,
            "Type 'string | number' is not assignable to type 'number'.",
        );
    }
    // An object and a bigint, converted as JavaScript does.
    accepted(&program(
        "number | { a: number }",
        "r[i]++; n = r[i] -= 1; q[k]--;",
    ));
    accepted(&program("number | bigint", "r[i] += 1; q[k] += 1; q[k]++;"));
    // A text beside an object, which its own `valueOf` may make a number.
    rejected(
        &program("string | number | { a: number }", "r[i] += 1;"),
        NOT_LOWERED,
        "r[i] += 1",
        &["the operator"],
    );
    // A text that the member it is read of does not take (O-09, O-188).
    for (ty, row) in [
        ("number | \"x\"", "update-write-soundness"),
        ("number | `a${number}`", "generic-update-write"),
    ] {
        rejected(
            &program(ty, "r[i] += 1;"),
            ("STC0069", row),
            "r[i] += 1",
            &["'string | number'"],
        );
        accepted(&program(ty, "q[k] += 1; r[i]++;"));
    }
    rejected(
        "function f(xs: number[], i: number): void { const r = Object.assign({ 5: 1 as string | number, 6: 1 as number | \"x\" }, xs); r[i] += 1; console.log(r); }\nconsole.log(f);\n",
        ("STC0069", "update-write-soundness"),
        "r[i] += 1",
        &["'string | number'"],
    );
}

#[test]
fn a_records_value_is_followed_to_where_it_is_read() {
    const SHOW: &str = "function show(o: Record<string, number>): string { let n = 0; for (const p in o) { n++; } return `${JSON.stringify(o)}${n}${typeof o}${\"q\" in o}`; }";
    // I-2577: what a key read gives is written back where no one reads the
    // value as a `Record<string, number>`.
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    let program = |declared: &str, body: &str| {
        format!(
            "const m: Record<string, number> = {{ q: 4 }};\n{declared}\nfunction f(j: string, k: string): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); r[j] = r[k]; {body} }}\nconsole.log(f);\n"
        )
    };
    for (declared, body) in [
        (
            "",
            "const a = r; a[k] = a[j]; const b = a; console.log(b[j], b.z);",
        ),
        ("", "const c = { ...r }; c[j] = c[k]; console.log(c[j], c);"),
        ("", "const c = { ...r, y: 1 }; console.log(c);"),
        (
            "",
            "console.log(JSON.stringify({ ...r }), Object.hasOwn(r, \"q\"), r === r);",
        ),
        (SHOW, "console.log(show(r), show({ ...r }));"),
        (
            SHOW,
            "const again = (n: number, o: { [p: string]: number }): string => (n > 0 ? \"\" : show(o)); console.log(again(0, r));",
        ),
        (
            "",
            "const g = () => r; console.log(g()[j]); const h = g(); h[j] = h[k];",
        ),
        (
            "",
            "function g(): Record<string, number> { return r; } console.log(JSON.stringify(g()));",
        ),
        (
            "",
            "let t: string = \"q\"; if (Object.keys(m).length > 0) { t = \"z\"; } r[t] = r[j]; r[\"y\" as string] = r[t];",
        ),
    ] {
        accepted(&program(declared, body));
    }
    accepted(
        "function f(m: Record<string, number>, j: string, k: string): void { const o = { z: \"a\" as string | number }; const r = Object.assign(o, m); r[j] = r[k]; console.log(o.z, o, r); }\nconsole.log(f);\n",
    );
    for (declared, body) in [
        // A reader by the signature, at the end of each way.
        (
            "function read(o: Record<string, number>): number { return o.y ?? 0; }",
            "console.log(read(r));",
        ),
        (
            "function read(o: Record<string, number>, p: string): number { return o[p] ?? 0; }",
            "console.log(read(r, j));",
        ),
        (
            "function read(o: Record<string, number>): number { const c = { ...o }; return c.y ?? 0; }",
            "console.log(read(r));",
        ),
        (
            "function read({ y }: Record<string, number>): number { return y ?? 0; }",
            "console.log(read(r));",
        ),
        (
            "function read(...o: Record<string, number>[]): number { return o.length; }",
            "console.log(read(r));",
        ),
        (
            "function read<T extends Record<string, number>>(o: T): T { return o; }",
            "console.log(read(r).y);",
        ),
        (
            "let read = (o: Record<string, number>): number => 1; read = (o) => o.y ?? 0;",
            "console.log(read(r));",
        ),
        (
            "const at = { read(o: Record<string, number>): number { return o.y ?? 0; } };",
            "console.log(at.read(r));",
        ),
        (
            "export function read(o: Record<string, number>): number { return o.y ?? 0; }",
            "console.log(read(r));",
        ),
        ("", "const a: Record<string, number> = r; console.log(a.y);"),
        ("", "let a = r; console.log(a.y);"),
        (
            "",
            "const c = { ...r }; const n: number = c.y ?? 0; console.log(n);",
        ),
        (
            "",
            "function g(): Record<string, number> { return r; } console.log(g().y);",
        ),
        (
            "",
            "const g = (b: boolean) => { if (b) { return r; } return m; }; console.log(g(true)[j]);",
        ),
        ("", "const a = j > k ? r : m; console.log(a.y);"),
        ("", "console.log(Object.values(r));"),
        ("", "const n: number = 3; console.log(r[n]);"),
    ] {
        let source = program(declared, body);
        mistyped(&source, "r[j]", UNION);
    }
}

#[test]
fn a_write_onto_an_arrays_value_is_typescripts_where_a_read_is_one_of_its_parts() {
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    const TEXT: &str = "Type 'string' is not assignable to type 'number'.";
    const GIVEN: &str =
        "Argument of type 'string' is not assignable to parameter of type 'number'.";
    // I-2576, which TypeScript's own check of the program tells (D-1626).
    let program = |body: &str| {
        format!(
            "function pick(b: boolean) {{ return b ? \"p\" : 3; }}\nfunction f(xs: number[], i: number, j: number, u: string | number): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); type R = typeof r; {body} console.log(r, i, j, u, pick(true)); }}\nconsole.log(f);\n"
        )
    };
    for (body, at, message) in [
        ("r[j] = [r[i], u][0];", "r[j]", UNION),
        ("r[j] = [r[i] || pick(true)].pop()!;", "r[j]", UNION),
        ("let t = r[i]!; t = \"s\";", "t", TEXT),
        (
            "function s(v: Pick<R, number>): void { v[1] = \"s\"; } s(r);",
            "v[1]",
            TEXT,
        ),
        (
            "function s(v: R[number]): void { r[j] = v; } s(\"s\");",
            "\"s\"",
            GIVEN,
        ),
        (
            "interface V { v: R[number] } const o = { v: \"s\" }; function s(v: V): void { r[j] = v.v; } s(o);",
            "o",
            "Argument of type '{ v: string; }' is not assignable to parameter of type 'V'.",
        ),
        (
            "function s<K extends keyof R>(k: K, v: R[K]): void { r[k] = v; } s(1, \"s\");",
            "\"s\"",
            GIVEN,
        ),
        (
            "function s<K extends keyof R>(k: K, v: R[K]): void { r[k] = v; } s(i, r[5]);",
            "r[5]",
            "Argument of type 'string | number' is not assignable to parameter of type 'number'.",
        ),
    ] {
        mistyped(&program(body), at, message);
    }
    for body in [
        "r[j] = [r[i], r[j]][0]; r[j] = [r[i] || 1].pop()!; let t = r[i]!; t = r[j]!; t = 1;",
        "function s(v: R[number]): void { r[j] = v; } s(1); s(r[i]);",
        "function s<K extends keyof R>(k: K, v: R[K]): void { r[k] = v; } s(i, r[j]); s(5, \"s\");",
        // By a name whose own text is the same in both checks.
        "interface V { v: R[number] } const o = { v: r[i]! }; const v: V = o; r[j] = v.v;",
        // A comparison with what the value may be is no write (D-1627).
        "if (r[i] === \"s\") { console.log(1); } switch (r[i]) { case \"s\": console.log(2); }",
    ] {
        accepted(&program(body));
    }
    // An error of the program's own is given once, whatever checks it.
    let source = program("r[j] = [r[i], u][0]; const n: number = \"s\"; console.log(n);");
    let codes: Vec<String> = found(&source).into_iter().map(|one| one.1).collect();
    assert_eq!(codes, ["TS2322", "TS2322"], "{source}");
}

#[test]
fn a_function_that_returns_a_read_is_circular_where_typescript_finds_it() {
    const DECLARE: &str = "const m: Record<string, number> = { y: 1 };\nconst no = (): boolean => false;\nconst noop = (): void => {};\nfunction id<T>(v: T): T { return v; }\n";
    // I-2579: a test leaves the instance that the read adds.
    let circular = |made: &str| {
        format!(
            "{DECLARE}class S {{ n = 1; get(k: string) {{ const v = Object.assign({{ b: {made}, y: 1 }}, m)[k]; if (v instanceof S) return v; return new S(); }} get go() {{ return no() ? new S().get(\"b\") : new S(); }} }}\nconsole.log(new S().go);\n"
        )
    };
    let codes =
        |source: &str| -> Vec<String> { found(source).into_iter().map(|one| one.1).collect() };
    for made in ["new S()", "this"] {
        let source = circular(made);
        let given = codes(&source);
        assert!(
            !given.is_empty() && given.iter().all(|code| code == "TS7023"),
            "{source}: {given:?}"
        );
    }
    // I-2581: the read on the left of a `??` or `||`, within another form.
    for left in [
        "(noop(), r[k])",
        "(r[k] satisfies unknown)",
        "id(r[k])",
        "[r[k]][0]",
        "[...[r[k]]][0]",
        "({ p: r[k] }).p",
        "(no() ? r[k] : r[k])",
    ] {
        for operator in ["??", "||"] {
            accepted(&format!(
                "{DECLARE}const inner = {{ f: () => o.read(\"y\") }};\nconst o = {{ read: (k: string) => {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return {left} {operator} {{ f: () => 1 }}; }} }};\nconsole.log(o.read(\"y\"));\n"
            ));
        }
    }
}

#[test]
fn a_write_onto_a_records_value_asks_for_no_type_that_is_inferred() {
    // The value is followed to `s`, whose type is inferred from the call that
    // the write is an argument of.
    for (made, body) in [
        ("", "const s = f(r[j] = 1); console.log(s.z, s[j]);"),
        ("", "const s = f(r[j] ||= 1); console.log(s.z, s[j]);"),
        ("", "const s = f(r[j] ??= 1); console.log(s.z, s[j]);"),
        ("", "const s = f(() => (r[j] = 1)); console.log(s.z, s[j]);"),
        ("", "const s = f([(r[j] = 1)]); console.log(s.z, s[j]);"),
        (
            "",
            "const s = f(1); const t = f((s[j] = 1)); console.log(t.z, s.z);",
        ),
        (
            "const c = { ...r };",
            "const s = c; console.log(f(c[j] = 1).z, s.z);",
        ),
    ] {
        accepted(&format!(
            "const m: Record<string, number> = {{ q: 4 }};\nfunction main(j: string): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); {made} function f<T>(x: T) {{ console.log(x); return r; }} {body} }}\nconsole.log(main);\n"
        ));
    }
}

#[test]
fn a_function_expressions_own_name_is_followed_too() {
    // `h` is called in its own body, which reads the value by the signature.
    let program = |inner: &str| {
        format!(
            "const m: Record<string, number> = {{ q: 4 }};\nfunction f(j: string, k: string): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); r[j] = r[k]; const g = function h(n: number): Record<string, number> {{ {inner} return r; }}; console.log(JSON.stringify(g(1))); }}\nconsole.log(f);\n"
        )
    };
    mistyped(
        &program("if (n > 0) { const q: number = h(0).q; console.log(q); }"),
        "r[j]",
        "Type 'string | number' is not assignable to type 'number'.",
    );
    accepted(&program(
        "if (n > 0) { console.log(JSON.stringify(h(0))); }",
    ));
}

#[test]
fn the_value_of_an_operator_is_of_what_a_write_or_a_test_left() {
    let program = |body: &str| {
        format!(
            "function f(xs: number[], m: Record<string, number>, k: number, w: string): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); const q = Object.assign({{ z: \"x\" as string | number }}, m); let n = 0; {body} console.log(r, q, n, k, w); }}\nconsole.log(f);\n"
        )
    };
    for target in ["r[k]", "q[w]"] {
        for operator in ["||=", "&&=", "??=", "+="] {
            accepted(&program(&format!(
                "{target} = 3; n = {target} {operator} 1;"
            )));
            accepted(&program(&format!(
                "if (typeof {target} === \"number\") {{ n = ({target} {operator} 1) * 2; }}"
            )));
            // As of a read there, what is held is told where nothing left less
            // (TS2322, and an operator's own TS2362).
            mistyped(
                &program(&format!("n = {target} {operator} 1;")),
                "n",
                "Type 'string | number' is not assignable to type 'number'.",
            );
            let codes: Vec<String> = found(&program(&format!("n = ({target} {operator} 1) * 2;")))
                .into_iter()
                .map(|one| one.1)
                .collect();
            assert_eq!(codes, ["TS2362"], "{target} {operator}");
        }
    }
}

#[test]
fn a_logical_assignment_of_what_typescript_rejects_is_its_error() {
    // The value holds a boolean too, which is no part of the error (I-2576).
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    for operator in ["=", "||=", "&&=", "??="] {
        mistyped(
            &format!(
                "function f(xs: number[], i: number, j: number, u: string | number): void {{ const r = Object.assign({{ 5: true as string | boolean | number }}, xs); r[j] {operator} [r[i], u][1]; console.log(r); }}\nconsole.log(f);\n"
            ),
            "r[j]",
            UNION,
        );
    }
}

#[test]
fn an_error_that_a_later_check_leaves_out_is_given_once() {
    // `r = undefined` is the first check's error alone, and TypeScript's.
    let source = "let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\nfunction f(xs: number[], i: number): void { G = xs[5]; let r = id(G); r = undefined; const a = Object.assign({ 5: \"x\" as string | number }, xs); console.log(r, a[i]); }\nconsole.log(f);\n";
    let codes: Vec<String> = found(source).into_iter().map(|one| one.1).collect();
    assert_eq!(codes, ["TS2322"]);
}

#[test]
fn a_read_of_its_own_class_within_another_form_is_lowered() {
    // The context of the right operand leaves out what the read adds for the
    // check's inference alone: the lowering asks for the whole of it.
    for left in [
        "([r[k]][0] || r[k])",
        "(id(r[k]) || r[k])",
        "(({ p: r[k] }).p ?? r[k])",
        "(r[k] || r[k])",
    ] {
        for made in ["new S()", "this", "{ s: this }"] {
            accepted(&format!(
                "const m: Record<string, number> = {{ y: 1 }};\nfunction id<T>(v: T): T {{ return v; }}\nclass S {{ read(k: string) {{ const r = Object.assign({{ z: {made}, y: 1 }}, m); return {left} || []; }} }}\nconsole.log(typeof new S().read(\"y\"), id(1));\n"
            ));
        }
    }
    // Of an `unknown` or a `{}` beside the read nothing is left out.
    for wide in ["unknown", "{}"] {
        for left in ["((r[k] as W) || r[k])", "[(r[k] as W) || r[k]][0]"] {
            let left = left.replace('W', wide);
            accepted(&format!(
                "const m: Record<string, number> = {{ y: 1 }};\nfunction read(k: string) {{ const r = Object.assign({{ z: {{ f: () => read(\"y\") }}, y: 1 }}, m); return {left} || {{ f: () => 1 }}; }}\nconsole.log(typeof read(\"y\"));\n"
            ));
        }
    }
}

#[test]
fn what_a_write_may_come_of_is_decided_in_bounded_time() {
    // Each variable is made of the one before it, twice, and each write asks
    // where its source comes from; each use of a constant is one of its forms.
    let time = |count: usize| {
        let mut source = String::from(
            "function f(xs: number[], m: Record<string, number>, i: number, k: string, v0: number): void {\nconst r = Object.assign({ 5: \"x\" as string | number }, xs);\nconst q = Object.assign({ z: \"x\" as string | number }, m);\n",
        );
        for at in 0..count {
            let next = at + 1;
            writeln!(
                source,
                "const v{next} = i > {at} ? [v{at}][0] ?? 0 : (v{at} + 1); r[i] = v{next}; r[i] = r[v{next}]; q[k] = q[k + {at}]; let t{at} = r[i]; t{at} = v{at}; if (v{at} > 1) {{ [r[i]] = [t{at}]; }}"
            )
            .unwrap();
        }
        source.push_str("}\nconsole.log(f);\n");
        let start = Instant::now();
        accepted(&source);
        start.elapsed()
    };
    time(10);
    let (small, large) = (time(60), time(240));
    assert!(
        large < small * 20 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn what_is_inferred_from_a_key_read_is_written_back_by_each_form() {
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    let program = |body: &str| {
        format!(
            "const xs: number[] = [1, 2, 3];\nconst r = Object.assign({{ 5: \"x\" as string | number }}, xs);\nfunction pick<T, K extends keyof T>(o: T, k: K): T[K] {{ return o[k]; }}\nlet i: number = 0; let j: number = 1;\n{body}\n"
        )
    };
    for body in [
        // An array of what is put into it.
        "function f() { const st = []; st.push(r[i]); const v = st.pop(); if (v !== undefined) { r[j] = v; } } console.log(f);",
        // A class's field, and what holds the class's value.
        "class C { v = r[i]; w = 2; } function f(c: C, { v: p }: C, k: \"v\" | \"w\", q: C[\"v\"]) { const { v } = new C(); r[j] = v; const d = c; const { v: e } = d; r[j] = e; r[j] = p; r[j] = c[k]; r[j] = q; r[j] = pick(c, \"v\"); } console.log(f);",
        "class C { v = r[i]; swap() { const { v } = this; r[j] = v; r[j] = this.v; } } console.log(new C());",
        "class C { constructor(public v = r[i]) {} } const { v } = new C(); r[j] = v;",
        "const q = r[i]; class B<T> { constructor(public v: T) {} } class D extends B<typeof q> {} function f(d: D) { r[j] = d.v; const { v } = d; r[j] = v; } console.log(f);",
        // The bound of a type parameter.
        "const q = r[i]; function f<T extends typeof q>(t: T) { r[j] = t; } console.log(f);",
        // What narrows a reference: by its member's name or by a key, what holds
        // it, a loop, and a test that has a name.
        "class C { v: string | number = 1; } const c = new C(); c[\"v\"] = r[i]; r[j] = c.v; c.v = r[i]; r[j] = c[\"v\"]; const { v } = c; r[j] = v;",
        "class C { v: string | number = 1; set() { this.v = r[i]; r[j] = this[\"v\"]; const { v } = this; r[j] = v; } } console.log(new C());",
        "function f() { let u: string | number | boolean = true; for (u of [r[i]]) { r[j] = u; } } console.log(f);",
        "function f(u: string | number) { const same = u === r[i]; if (same) { r[j] = u; } } console.log(f);",
        "function f(u: string | number) { const a = u === r[i]; const b = !a; const c = !!b; if (c) { console.log(u); } else { r[j] = u; } } console.log(f);",
        "function f(u: string | number, w: string | number) { let t: string | number = 1; if ((t = u) === r[i]) { r[j] = t; } console.log(w); } console.log(f);",
    ] {
        accepted(&program(body));
    }
    // The same forms, of no read.
    for (body, at) in [
        (
            "class C { v: string | number = 1; w = r[i]; } function f(c: C) { r[j] = c.v; } console.log(f);",
            "r[j]",
        ),
        (
            "class C { v = 1 as string | number; } const { v } = new C(); r[j] = v;",
            "r[j]",
        ),
        (
            "function f(c: { v: string | number; w: string | number }) { c.w = r[i]; r[j] = c.v; } console.log(f);",
            "r[j]",
        ),
        (
            "function f(u: string | number, w: number) { const same = u === w; if (!same) { r[j] = u; } } console.log(f);",
            "r[j]",
        ),
    ] {
        mistyped(&program(body), at, UNION);
    }
    // A write within what a function returns asks for no type that is being
    // inferred, wherever the function is declared.
    accepted(&program(
        "let v = r[i]; function f() { return p(v) ? \"n\" : \"s\"; } function p(x: string | number) { const q = (r[j] = v, typeof x === \"number\"); return q; } console.log(f);",
    ));
}

#[test]
fn a_records_value_that_a_key_reads_by_its_signature_takes_no_read() {
    const VALUE: &str = "const r = Object.assign({ z: \"a\" as string | number }, m); ";
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    let program = |body: &str| {
        format!(
            "const c = \"q\";\nfunction isQ(s: string, n: unknown): asserts s is \"q\" {{ if (s !== \"q\") {{ throw new Error(\"no\"); }} console.log(n); }}\nfunction len(s: string): number {{ return s.length; }}\nfunction take(x: Record<string, number>): number {{ return x[\"q\"] ?? 0; }}\nfunction f(m: Record<string, number>, k: string, j: string, n: number, w: number): void {{ {body} }}\nconsole.log(f);\n"
        )
    };
    for body in [
        // A number reads no member of another name.
        "r[j] = r[k]; const v: number = r[n] ?? 0; console.log(v);",
        "r[j] = r[k]; console.log(r[n + 1]);",
        // The key is narrowed by a test that has a name, or by a call.
        "r[j] = r[k]; const isq = j === \"q\"; if (isq) { console.log(r[j]); }",
        "r[j] = r[k]; const a = j === \"q\"; const b = a; if (b) { console.log(r[j]); }",
        "r[j] = r[k]; const a = j !== \"q\"; const b = !a; const c = b; if (c) { console.log(r[j]); }",
        "isQ(k, (r[j] = r[k], 1)); console.log(r[k]);",
        "r[j] = r[k]; isQ(k, 1); console.log(r[k]);",
    ] {
        mistyped(&program(&format!("{VALUE}{body}")), "r[j]", UNION);
    }
    // A template of constants is a literal, by which a key may have written.
    mistyped(
        &program(&format!(
            "{VALUE}r[j] = r[k]; const v: number = r[`${{c}}`] ?? 0; console.log(v);"
        )),
        "v",
        UNION,
    );
    // A function of another `case` reads it.
    mistyped(
        &program(&format!(
            "switch (w) {{ case 1: {VALUE}r[j] = r[k]; console.log(g()); break; default: function g(): number {{ return take(r); }} }}"
        )),
        "r[j]",
        UNION,
    );
    for body in [
        "r[j] = r[k]; console.log(r[`${n}`], r[\"a\" + n], r[k + j]);",
        // (A call that tells nothing of the key, before the write or after it.)
        "let y = 0; r[j] = r[k]; y = len(k); console.log(y);",
        "let y = 0; y = len(k); r[j] = r[k]; console.log(y);",
        // (A constant that no test names.)
        "r[j] = r[k]; const a = j === \"q\"; const b = a;",
        "switch (w) { case 1: break; default: r[j] = r[k]; }",
    ] {
        accepted(&program(&format!("{VALUE}{body}")));
    }
    // Many uses of one key.
    let many = "r[k] = r[k]; ".repeat(2000);
    accepted(&program(&format!("{VALUE}{many}")));
}

#[test]
fn what_a_parameter_may_put_a_value_into_holds_what_the_value_does() {
    let program = |body: &str| {
        format!(
            "function add<T, K extends keyof T>(o: T, k: K, v: T[K][]): void {{ v.push(o[k]); }}\nfunction put<T, K extends keyof T>(o: T, k: K, v: {{ got: T[K] }}): void {{ v.got = o[k]; }}\nfunction use<T, K extends keyof T>(o: T, k: K, v: (old: T[K]) => void): void {{ v(o[k]); }}\nfunction update<T, K extends keyof T>(o: T, k: K, v: (old: T[K]) => T[K]): void {{ o[k] = v(o[k]); }}\nfunction f(xs: number[], j: number): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); {body} }}\nconsole.log(f);\n"
        )
    };
    for (body, row, at) in [
        (
            "const ns: number[] = []; add(r, j, ns);",
            "array-invariance",
            "ns",
        ),
        (
            "const o: { got: number } = { got: 1 }; put(r, j, o);",
            "writable-member-invariance",
            "o",
        ),
    ] {
        rejected(&program(body), ("TS2345", row), at, &[]);
    }
    for body in [
        "use(r, j, (old: number) => { console.log(old); });",
        "update(r, j, (old: number) => old + 1);",
    ] {
        let found = found(&program(body));
        assert!(
            matches!(found.as_slice(), [one] if one.1.starts_with("TS2345")),
            "{body}: {found:?}"
        );
    }
    // (TypeScript, which has a `number[]` there, takes no array of the read's.)
    rejected(
        &program("const ns: (string | number)[] = []; add(r, j, ns);"),
        ("TS2345", ""),
        "ns",
        &[],
    );
    accepted(&program(
        "use(r, j, (old) => { console.log(old); }); update(r, j, (old) => old); update(r, j, () => 3);",
    ));
}

#[test]
fn a_parameter_that_reads_a_written_value_by_keys_takes_what_typescript_does() {
    let program = |declared: &str, call: &str| {
        format!(
            "const xs: number[] = [1, 2];\nconst r = Object.assign({{ 5: \"x\" as string | number }}, xs);\ntype R = typeof r;\ntype At<T, K extends keyof T> = T[K];\nlet i: number = 1;\n{declared}\n{call}\n"
        )
    };
    for (declared, call) in [
        (
            "function s<K extends keyof R>(o: R, k: K, v: R[K]): void { o[k] = v; }",
            "s(r, i, \"s\");",
        ),
        (
            "function s<K extends number>(k: K, v: (typeof r)[K]): void { console.log(k, v); }",
            "s(i, \"s\");",
        ),
        (
            "function s<T, K extends keyof T>(o: T, k: K, v: At<T, K>): void { o[k] = v; }",
            "s(r, i, \"s\");",
        ),
        (
            "function s<K extends keyof R>(k: K, v?: R[K]): void { console.log(k, v); }",
            "s(i, \"s\");",
        ),
    ] {
        let source = program(declared, call);
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.1.starts_with("TS2345")),
            "{declared}: {found:?}"
        );
        accepted(&program(declared, &call.replace("\"s\"", "r[i]")));
        accepted(&program(declared, &call.replace("\"s\"", "3")));
    }
}

#[test]
fn a_read_by_a_key_changes_the_context_of_no_other_operand() {
    let program = |body: &str| {
        format!(
            "const m: Record<string, number> = {{ q: 1 }};\nconst o = {{ f: (x: number) => x + 1 }};\nfunction rd(k: string) {{ return Object.assign({{ z: o, y: 1 }}, m)[k]; }}\nconsole.log(rd(\"y\"));\n{body}\nconsole.log(f);\n"
        )
    };
    for body in [
        "function f(p: typeof o | undefined) { const q = p ?? { f: (x) => x + 2 }; return q.f(1); }",
        "function f(ps: (typeof o)[]) { const q = ps.find((e) => e.f(1) > 1) ?? { f: (x) => x + 2 }; return q.f(1); }",
        "function f(p?: { a: number } | typeof o) { const q = p || { f: (x) => x + 2 }; return q; }",
    ] {
        accepted(&program(body));
    }
}

#[test]
fn a_sum_is_written_only_where_any_text_and_any_number_may_be() {
    let program = |member: &str, body: &str| {
        format!(
            "enum S {{ A = \"a\", B = \"b\" }}\nfunction f<N extends number>(xs: number[], i: number, n: N, w: 1 | 2): void {{ const r = Object.assign({{ 5: {member} }}, xs); {body} console.log(r, i, n, w); }}\nconsole.log(f);\n"
        )
    };
    for (member, row) in [
        ("\"x\" as \"x\" | \"y\" | number", "update-write-soundness"),
        ("\"3a\" as `3${string}` | number", "generic-update-write"),
        ("S.A as S | number", "update-write-soundness"),
    ] {
        let source = program(member, "r[i] += 1;");
        rejected(&source, ("STC0069", row), "r[i] += 1", &[]);
        // (What gives a number is written whatever the text is.)
        accepted(&program(member, "r[i]++; r[i] -= 1;"));
    }
    accepted(&program(
        "\"x\" as string | number",
        "r[i] += w; r[i] += i; r[i] += n;",
    ));
}

#[test]
fn functions_that_return_a_read_of_one_another_are_typed_in_bounded_time() {
    const VALUE: &str = "const m: Record<string, number> = { q: 1, y: 2 };\n";
    let numbered = |count: usize, one: &dyn Fn(usize) -> String| -> String {
        (0..count).map(one).collect::<Vec<_>>().join("\n")
    };
    let start = Instant::now();
    // The methods of one class, and the functions of one object.
    let methods = numbered(40, &|at| {
        format!("f{at}(k: string) {{ return {{ v: Object.assign(new S(), m)[k] }}; }}")
    });
    accepted(&format!(
        "{VALUE}class S {{ y = 1;\n{methods}\n}}\nconsole.log(new S().f0(\"y\"));\n"
    ));
    let members = numbered(40, &|at| {
        format!("f{at}: (k: string) => ({{ v: Object.assign({{}}, s, m)[k] }}),")
    });
    accepted(&format!(
        "{VALUE}const s = {{ y: 1,\n{members}\n}};\nconsole.log(s.f0(\"y\"));\n"
    ));
    // Objects each of which reads the next one.
    let ring = numbered(300, &|at| {
        let next = (at + 1) % 300;
        format!("const o{at} = {{ y: 1, f: (k: string) => Object.assign({{}}, o{next}, m)[k] }};")
    });
    accepted(&format!("{VALUE}{ring}\nconsole.log(o0.f(\"y\"));\n"));
    // Many reads in what one returns, by a generic function too.
    let reads = numbered(200, &|at| format!("a{at}: rd(o, k),"));
    let generic =
        "function rd<T extends object>(t: T, k: string) { return Object.assign(t, m)[k]; }\n";
    accepted(&format!(
        "{VALUE}const o = {{ y: 1, read: (k: string) => ({{\n{reads}\n}}) }};\n{generic}console.log(o.read(\"y\"));\n"
    ));
    // A read deep in what is returned, and one that each level has twice.
    let deep = format!(
        "{}Object.assign({{}}, o, m)[k]{}",
        "{ a: ".repeat(80),
        " }".repeat(80)
    );
    accepted(&format!(
        "{VALUE}const o = {{ y: 1, f: (k: string) => ({deep}) }};\nconsole.log(o.f(\"y\").a.a);\n"
    ));
    let doubled = numbered(9, &|at| {
        let next = at + 1;
        format!("const l{next} = {{ a: l{at}, b: l{at} }};")
    });
    accepted(&format!(
        "{VALUE}const o = {{ y: 1, read: (k: string) => {{ const l0 = {{ v: rd(o, k) }};\n{doubled}\nreturn l9; }} }};\n{generic}console.log(o.read(\"y\"));\n"
    ));
    // Each operand of a choice asks for the context that those before it give.
    for operator in ["??", "||"] {
        for value in ["{ a: 1 }", "{ f: (x: number) => x }", "[1, 2]"] {
            let operands = format!("{operator} (c() ? {value} : undefined) ").repeat(24);
            accepted(&format!(
                "{VALUE}const r = Object.assign({{ z: {{ a: 5 }} as {{ a: number }} | number, y: 1 }}, m);\nfunction c(): boolean {{ return false; }}\nfunction f(k: string) {{ return (c() ? r[k] : undefined) {operands}; }}\nconsole.log(typeof f(\"y\"));\n"
            ));
        }
    }
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_chain_of_writes_by_keys_is_decided_in_bounded_time() {
    // Each write asks what its source gives, which is the next write.
    let time = |count: usize, last: &str| {
        let writes = "mk()[n()] = n() > 0 ? 1 : ".repeat(count);
        let source = format!(
            "const xs: number[] = [1, 2];\nfunction mk() {{ return Object.assign({{ 5: \"x\" as string | number | boolean }}, xs); }}\nfunction n(): number {{ return 1; }}\nfunction f(): void {{ {writes}{last}; }}\nconsole.log(f);\n"
        );
        let start = Instant::now();
        assert_eq!(found(&source).is_empty(), last != "\"s\"");
        start.elapsed()
    };
    for last in ["mk()[n()]", "\"s\""] {
        time(4, last);
        let (small, large) = (time(20, last), time(80, last));
        assert!(
            large < small * 20 + Duration::from_millis(500),
            "{small:?} -> {large:?}"
        );
    }
}

#[test]
fn a_key_reads_a_holder_of_an_inferred_function_off_a_copy_with_no_cycle() {
    // TypeScript reads the signature alone, and has no cycle: a function of the
    // member that returns the read returns an object for itself (I-2402).
    const DECLARE: &str = "const m: Record<string, number> = { size: 10 };\n";
    for program in [
        "const theme = { resolve: () => lookup(\"size\"), name: \"t\" };
function lookup(key: string) { const all = { ...Object.assign({ theme, width: 2 }, m) }; if (key === \"none\") { return { resolve: () => 0, name: \"none\" }; } return all[key]; }
console.log(lookup(\"width\"));",
        "const b = { f: () => go(\"y\") };
function go(k: string) { const { n, ...r } = Object.assign({ z: b, y: 1, n: 2 }, m); if (k === \"q\") { return { f: () => 1 }; } return r[k]; }
console.log(go(\"y\"));",
        "class S { n = 2; get go() { const v = ({ ...Object.assign({ z: a, y: 1 }, m) })[k]; return k === \"y\" ? v : \"q\"; } }
const k = \"y\" as string; const a = new S();
console.log(a.go);",
        "const b = { f: () => go({ z: 1 }, \"z\") };
function rd<T extends { y: number }>(t: T, k: string) { return ({ ...Object.assign({}, t, m) })[k]; }
function go(o: object, k: string) { if (k === \"q\") { return { f: () => 1 }; } return rd({ z: b, y: 1 }, k); }
console.log(go({}, \"y\"));",
    ] {
        accepted(&format!("{DECLARE}{program}\n"));
    }
    for (made, holder) in [
        (
            "const theme = { resolve: () => 1 };",
            "{ resolve: () => number; }",
        ),
        (
            "class S { size() { return 1; } } const theme = new S();",
            "S",
        ),
        (
            "class S { size = 1; get wide() { return 2; } } const theme = new S();",
            "S",
        ),
    ] {
        for copy in ["const all = { ...VALUE };", "const { ...all } = VALUE;"] {
            let copy = copy.replace("VALUE", "Object.assign({ theme, width: 2 }, m)");
            mistyped(
                &format!(
                    "{DECLARE}{made} {copy} const v: number = all[\"theme\" as string]; console.log(v);\n"
                ),
                "v",
                &format!("Type 'number | {holder}' is not assignable to type 'number'."),
            );
        }
    }
    // So is one whose functions' types are written.
    for member in [
        "{ a: \"s\" }",
        "{ f: (n: number): string => `${n}` }",
        "[\"s\"]",
        "new Date(0)",
        "w",
    ] {
        let source = format!(
            "{DECLARE}interface W {{ p: string; m(): number }}\nfunction f(w: W, k: string): void {{ const r = {{ ...Object.assign({{ z: {member} }}, m) }}; const v: number = r[k]; console.log(v); }}\nconsole.log(f);\n"
        );
        assert!(!found(&source).is_empty(), "{member}");
    }
}

#[test]
fn a_key_reads_the_function_that_returns_the_read() {
    // I-2401: where nothing calls what is read.
    const DECLARE: &str = "const m: Record<string, number> = { y: 1 };\n";
    mistyped(
        &format!(
            "{DECLARE}const o = {{ y: 1, read(k: string) {{ return Object.assign({{}}, o, m)[k]; }} }};\nconst v: number = o.read(\"read\");\nconsole.log(v);\n"
        ),
        "v",
        "Type 'number | {}' is not assignable to type 'number'.",
    );
    // Where it is, its type is not asked for: TypeScript has no cycle.
    accepted(
        "const fns: Record<string, (s: string) => number> = {};
const o = { y: (s: string) => s.length, run(k: string) { const h = Object.assign({}, o, fns)[k]; return h(\"x\"); } };
console.log(o.run(\"y\"));
",
    );
}

#[test]
fn what_a_function_returns_of_a_read_is_cut_where_it_holds_the_function() {
    const DECLARE: &str = "const m: Record<string, number> = { y: 1 };
const no = (): boolean => false;
function rd<T extends object>(t: T, k: string) { return Object.assign(t, m)[k]; }
";
    // I-2403: beside another object that has the same members.
    for returned in [
        "if (no()) { return { f: () => 1 }; } return r[k];",
        "return no() ? { f: () => 1 } : r[k];",
        "return r[k] ?? { f: () => 1 };",
        "return [r[k], { f: () => 1 }];",
        "if (no()) { return { f: () => 1 }; } return rd({ z: inner, y: 1 }, k);",
        "if (no()) { return { f: () => 1 }; } return Object.assign({ 0: inner, 1: 1 }, [1])[k.length];",
    ] {
        accepted(&format!(
            "{DECLARE}const inner = {{ f: () => o.read(\"y\") }};\nconst o = {{ read: (k: string) => {{ const r = Object.assign({{ z: inner, y: 1 }}, m); console.log(r); {returned} }} }};\nconsole.log(o.read(\"y\"));\n"
        ));
    }
    // I-2405: the rest of what is returned keeps its type.
    accepted(&format!(
        "{DECLARE}const inner = {{ f: () => ({{ v: rd({{ z: inner, y: 1 }}, \"z\"), n: 1 }}) }};\nconst n: number = inner.f().n; console.log(n, inner.f().v);\n"
    ));
    accepted(&format!(
        "{DECLARE}class S {{ y = 1; get all() {{ return {{ v: rd(new S(), \"all\"), n: 1 }}; }} }}\nconst n: number = new S().all.n; console.log(n);\n"
    ));
    // A function that returns itself by no read of a key is TypeScript's error.
    let found = found(&format!(
        "{DECLARE}const o = {{ f: () => (no() ? {{ f: () => 1 }} : o.g()), g: () => o.f() }};\nconsole.log(o);\n"
    ));
    assert!(found.iter().any(|one| one.1 == "TS7023"), "{found:#?}");
}

#[test]
fn a_function_returned_within_a_propertys_call_is_inferred_again() {
    const CALLS: &str = "interface P { x: number }
class U { cur: P = { x: 1 }; }
function need<T>(): T | undefined { return undefined; }
function call<T>(k: () => () => T): T { return k()(); }
";
    let assign = |given: &str| {
        format!(
            "{CALLS}function f(u: U): void {{ Object.assign(u, {{ cur: {given} }}); }}\nconst after: P | undefined = need();\nconsole.log(f, after);\n"
        )
    };
    rejected(
        &assign("call(() => () => need())"),
        INFERRED_SOURCE,
        "{ cur: call(() => () => need()) }",
        &["`cur`"],
    );
    accepted(&assign("call(() => () => ({ x: 2 }))"));
    accepted(&assign("call(() => () => need() ?? { x: 2 })"));
}

#[test]
fn a_type_parameter_given_an_interfaces_value_is_right_where_no_class_has_its_method() {
    // (O-671: that the interface declares a method is no sign of a class.)
    for program in [
        "function f(i: I): number { return g(i).m(); }\nconsole.log(f({ id: \"a\", m: () => 5 }));",
        "function f(is: I[]): number { return is.map(g)[0]?.m() ?? 0; }\nconsole.log(f([{ id: \"a\", m: () => 5 }]));",
        // A class has the method, and no instance of it is an `I`.
        "class Other { m(): number { return 1; } }\nfunction f(i: I): number { return g(i).m(); }\nconsole.log(f({ id: \"a\", m: () => 5 }), new Other());",
    ] {
        accepted(&format!(
            "interface I {{ id: string; m(): number }}\nfunction g<T extends object>(t: T) {{ return Object.assign({{ z: 1 }}, t); }}\n{program}\n"
        ));
    }
}

#[test]
fn the_names_that_a_walk_follows_are_bounded() {
    // Functions that name their own variables alike, each narrowed.
    let mut source = String::from(
        "class C { n = 1; s = q0(3) > 100 ? \"x\" : \"y\"; }\nfunction pick(k: string) { const r = Object.assign(new C(), {} as Record<string, number>); return r[k]; }\nclass D { v = pick(\"s\"); }\nconst v: number = new D().v; console.log(v);\nfunction q800(x: number): number { return x; }\n",
    );
    for at in 0..800 {
        let next = at + 1;
        writeln!(
            source,
            "function q{at}(x: number) {{ if (x > {at}) {{ return x; }} if (x < 0) {{ return 0; }} return q{next}(x); }}"
        )
        .unwrap();
    }
    mistyped(
        &source,
        "v",
        "Type 'string | number' is not assignable to type 'number'.",
    );
    // Fields that each infer from one function that names more members than
    // the walks of a program read: the reads are TypeScript's.
    let mut source = String::from(
        "const m: Record<string, number> = {};\nclass D { v = show(\"last\"); }\nfunction show(k: string) { return Object.assign({}, new C(), m)[k]; }\nfunction big(o: Record<string, number>) { return [\n",
    );
    for at in 0..12_000 {
        writeln!(source, "o.k{at},").unwrap();
    }
    source.push_str("].length; }\nclass C {\n");
    for at in 0..3_000 {
        writeln!(source, "f{at} = big({{}});").unwrap();
    }
    source.push_str(
        "last = [1].length > 0 ? \"s\" : big({});\n}\nconst v: number = new D().v; console.log(v);\n",
    );
    let start = Instant::now();
    accepted(&source);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn typescripts_own_errors_are_given_in_each_module_and_beside_a_read_checked_again() {
    // A package, whose error is in a module that its root imports.
    let mut sources = Sources::new();
    let mut paths = Vec::new();
    for (path, source) in [
        (
            "lib",
            "import { f } from \"./worker\";\nexport const out: string = f([1], 0, \"s\");\n",
        ),
        (
            "worker",
            "export function f(xs: number[], i: number, u: string | number): string { const r = Object.assign({ 5: \"x\" as string | number }, xs); r[i] = [r[i], u][0]; return typeof r[i]; }\n",
        ),
    ] {
        let file = sources.add(path, source).unwrap();
        paths.push((ModulePath::from(path), file));
    }
    let modules: Vec<PackageModule> = paths
        .iter()
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = common::runtime_groups();
    let checked = submilli_tsc::TscFrontEnd.check_package(&PackageRequest {
        name: "@acme/app",
        root_module: &ModulePath::from("lib"),
        modules: &modules,
        sources: &sources,
        prelude: &prelude.iter().collect::<Vec<_>>(),
        host: &host.iter().collect::<Vec<_>>(),
        stdlib: &stdlib.iter().collect::<Vec<_>>(),
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    });
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    let given: Vec<(FileId, &str)> = diagnostics
        .iter()
        .map(|one| (one.span.file, one.message.as_str()))
        .collect();
    assert_eq!(
        given,
        [(
            paths[1].1,
            "Type 'string | number' is not assignable to type 'number'."
        )]
    );
    // A program that is checked again for a stored read (INT-147) too.
    let program = |written: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction id<T>(x: T): T {{ return x; }}\nfunction f(xs: number[], i: number, u: string | number): number {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); r[i] = {written}; G = xs[5]; return id(G) ?? 1; }}\nconsole.log(f);\n"
        )
    };
    accepted(&program("[r[i], 1][0]"));
    let given = found(&program("[r[i], u][0]"));
    assert_eq!(given.len(), 1, "{given:#?}");
    assert_eq!(given[0].0, "r[i]");
}

#[test]
fn what_follows_a_value_is_decided_in_bounded_time() {
    const VALUE: &str = "const r0 = Object.assign({ z: \"a\" as string | number }, m);";
    let time = |source: &str, are_taken: bool| {
        let start = Instant::now();
        assert_eq!(found(source).is_empty(), are_taken);
        start.elapsed()
    };
    // Functions that each give the value to the next one.
    let given = |count: usize| {
        let mut source = String::new();
        for at in 1..count {
            let next = at + 1;
            writeln!(
                source,
                "function f{at}(o: Record<string, number>): string {{ return f{next}(o); }}"
            )
            .unwrap();
        }
        writeln!(
            source,
            "function f{count}(o: Record<string, number>): string {{ return JSON.stringify(o); }}\nfunction f(m: Record<string, number>, j: string, k: string): void {{ {VALUE} r0[j] = r0[k]; console.log(f1(r0)); }}\nconsole.log(f);"
        )
        .unwrap();
        source
    };
    // Names that each hold the one before it: past the nodes that are read, no
    // write is taken.
    let named = |count: usize| {
        let mut source = format!(
            "function f(m: Record<string, number>, j: string, k: string): void {{ {VALUE}\n"
        );
        for at in 1..count {
            let before = at - 1;
            writeln!(source, "const r{at} = r{before}; r{at}[j] = r{at}[k];").unwrap();
        }
        source.push_str("}\nconsole.log(f);\n");
        source
    };
    // Reads within reads, on the left of an operator.
    let nested = |count: usize| {
        let mut read = String::from("r[k]");
        for _ in 0..count {
            read = format!("([{read}][0] || r[k])");
        }
        format!(
            "const m: Record<string, number> = {{ y: 1 }};\nconst inner = {{ f: () => o.read(\"y\") }};\nconst o = {{ read: (k: string) => {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return {read} || {{ f: () => 1 }}; }} }};\nconsole.log(o.read(\"y\"));\n"
        )
    };
    time(&given(10), true);
    for (small, large) in [
        (time(&given(200), true), time(&given(1_600), true)),
        (time(&named(20), true), time(&named(600), false)),
        (time(&nested(10), true), time(&nested(80), true)),
    ] {
        assert!(
            large < small * 30 + Duration::from_secs(2),
            "{small:?} -> {large:?}"
        );
    }
}
