//! Each rejected program of the layer rows of PRF-052, PRF-061, PRF-157,
//! PRF-158, PRF-397 and PRF-472 in both modes: `pin`
//! mode, TypeScript's check, reports nothing of it, and `submilli` mode the
//! row's one error. The rows' own tests hold the messages and repairs
//! (`array_method_rules`, `spread_rules`, `absent_member_rules`, `copy_rules`,
//! `computed_key_rules`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use submilli_front_end::{PackageDeclaration, ScriptRequest};

/// The codes `submilli` mode gives `source`, and those `pin` mode does.
fn codes(source: &str) -> (Vec<String>, Vec<String>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let of = |diagnostics: &[submilli_tsc::diagnostic::Diagnostic]| {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            // (The feature `tuple-rest` is off by default.)
            .filter(|code| code != "STC0052")
            .collect()
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    (of(&ours), of(&pin))
}

/// `submilli` mode gives `source` the one error `code`, and `pin` mode none.
fn rejected_by_its_row_alone(code: &str, source: &str) {
    let (ours, pin) = codes(source);
    assert!(pin.is_empty(), "{source}\n{pin:?}");
    assert_eq!(ours, [code], "{source}");
}

/// A program of each row of the layer, and the code that rejects it.
const REJECTED: &[(&str, &str)] = &[
    // `computed-key-over-member` (O-993).
    (
        "STC0677",
        "type S = { name?: string; age?: number };\nfunction upd(s: S, field: string, value: string | number): S { return { ...s, [field]: value }; }\nconsole.log(typeof upd({}, \"name\", 7).name);\n",
    ),
    // `computed-key-of-a-union` (O-1137).
    (
        "STC0677",
        "type S = { name?: string; age?: number };\nfunction upd(s: S, field: \"name\" | \"age\", value: string | number): S { return { ...s, [field]: value }; }\nconsole.log(typeof upd({}, \"name\", 7).name);\n",
    ),
    // `record-spread-over-member` (O-1138).
    (
        "STC0731",
        "function apply(s: { name: string }, r: Record<string, number>): { name: string } { return { ...s, ...r }; }\nconsole.log(typeof apply({ name: \"a\" }, { name: 7 }).name);\n",
    ),
    // `concat-array-element` (O-251).
    (
        "STC0155",
        "const rows: number[][] = [[0]];\nconsole.log(rows.concat([1, 2]).length);\n",
    ),
    // `tuple-element-order` (O-252).
    (
        "STC0156",
        "const p: [number, string] = [1, \"a\"];\np.reverse();\n",
    ),
    (
        "STC0156",
        "const p: [number, string] = [1, \"a\"];\np.fill(\"z\");\n",
    ),
    // `spread-over-optionals` (O-294).
    (
        "STC0091",
        "function f(a: number, b?: string, c?: boolean): string { return typeof c; }\nconst xs: string[] = [\"a\", \"b\"];\nf(1, ...xs);\n",
    ),
    // `tuple-rest-mutators` (O-295).
    (
        "STC0092",
        "const p: [number, ...string[]] = [1];\np.pop();\n",
    ),
    // `held-literal-default` (O-296).
    (
        "STC0093",
        "const e = [];\ne.push({ a: 1 });\nconst { b = 2 } = e[0];\nconsole.log(b);\n",
    ),
    // `folded-literal-member` (O-297).
    (
        "STC0093",
        "function read(o: { a: number } | {} | undefined): number | undefined { return (o ?? {}).a; }\nread({});\n",
    ),
    // `definite-assignment-field` (O-593).
    (
        "STC0063",
        "class A { x!: number; }\nconsole.log(new A().x);\n",
    ),
    // `method-write-by-call` (O-595).
    (
        "STC0078",
        "class A { m(): number { return 1; } }\nObject.assign(new A(), { m: () => 5 });\n",
    ),
    // `catch-block-function` (O-591).
    (
        "STC0371",
        "try { console.log(1); } catch (e) { function e(): number { return 2; } console.log(e()); }\n",
    ),
    // `catch-block-declaration` (O-653).
    (
        "STC0371",
        "try { console.log(1); } catch (e: unknown) { let e = 2; e = 3; console.log(e); }\n",
    ),
    (
        "STC0371",
        "try { console.log(1); } catch (e: unknown) { const { e } = { e: 2 }; console.log(e); }\n",
    ),
    // `optional-spread-last` (O-583).
    (
        "STC0091",
        "function opt(a: number, ...xs: [number | undefined] | [string, string]): number { return xs.length; }\nconst short: [number, number?] = [1];\nopt(...short);\n",
    ),
    // `tuple-rest-moved-elements` (O-590).
    (
        "STC0092",
        "const p: [number, string, ...string[]] = [1, \"a\"];\np.unshift(0);\n",
    ),
    (
        "STC0092",
        "const p: [number, string?, ...boolean[]] = [1];\np.push(true);\n",
    ),
    // `spread-normalized-member` (O-584).
    (
        "STC0093",
        "function f(o: { a: number; b?: number } | undefined, x: { a: number }): number | undefined { return (o || { ...x }).b; }\nf(undefined, { a: 1 });\n",
    ),
    // `optional-spread-generic-rest` (O-170), of a generic rest, a
    // tuple's and a union's of tuples.
    (
        "STC0091",
        "function h<T extends number[]>(f: (a: number, b?: number, ...ys: T) => number, xs: T, pair: [number, number?]): number { return f(...pair, ...xs); }\nconsole.log(h);\n",
    ),
    (
        "STC0091",
        "function f(a: number, b?: number, ...ys: [number, number]): number { return ys.length; }\nfunction g(opt: [number, number?], xs: [number, number]): number { return f(...opt, ...xs); }\nconsole.log(g);\n",
    ),
    (
        "STC0091",
        "function u(...xs: [number, string | undefined, number] | [boolean]): number { return xs.length; }\nfunction g(one: [number, string?]): number { return u(...one, 5); }\nconsole.log(g);\n",
    ),
    // `spread-built-in` (O-118) and `spread-built-in-instance` (O-134).
    (
        "STC0173",
        "const m = new Map([[\"a\", 1]]);\nconsole.log({ ...m });\n",
    ),
    ("STC0173", "const xs = [1];\nconsole.log({ ...xs });\n"),
    ("STC0173", "console.log({ ...new Error(\"m\") });\n"),
    // `generic-spread` (O-133) and `generic-rest` (O-146).
    (
        "STC0174",
        "function f<T>(t: T) { return { x: 1, ...t }; }\nconsole.log(f);\n",
    ),
    (
        "STC0174",
        "function f<T extends object>(t: T) { const { ...r } = t; return r; }\nconsole.log(f);\n",
    ),
    // `generic-instance-spread` (O-168), of an instance and of a mapped
    // type over `this`.
    (
        "STC0037",
        "class Q { x = 1; m(): number { return 2; } }\nfunction s<T extends Q>(v: T): number { const o = { ...v }; return o.m(); }\nconsole.log(s(new Q()));\n",
    ),
    (
        "STC0037",
        "class C { x = 1; m(): number { return 2; } f<T extends Pick<this, \"m\">>(t: T): number { const o = { ...t }; return o.m(); } }\nconsole.log(new C().x);\n",
    ),
    // `interface-instance-spread` (O-169), and of `Object.assign`.
    (
        "STC0037",
        "interface I { x: number; m(): number }\nfunction s(v: I): number { return { ...v }.m(); }\nconsole.log(s);\n",
    ),
    (
        "STC0037",
        "interface I { x: number; m(): number }\nfunction s(v: I): number { return Object.assign({}, v).m(); }\nconsole.log(s);\n",
    ),
    // `this-mapped-rest` (O-181) and `object-instance-spread` (O-182).
    (
        "STC0037",
        "class P { v = 1; m(): number { return 2; } c(s: Readonly<this>): number { const { ...rest } = s; return rest.m(); } }\nconsole.log(new P().v);\n",
    ),
    (
        "STC0037",
        "class P { v = 1; m(): number { return 2; } }\nfunction s(v: { m: () => number }): number { return { ...v }.m(); }\nconsole.log(s(new P()));\n",
    ),
    // `object-assign-member-type` (O-174).
    (
        "STC0175",
        "const user = { name: \"a\" };\nconst source = { name: 1 };\nObject.assign(user, source);\nconsole.log(user);\n",
    ),
];

#[test]
fn a_program_a_layer_row_rejects_is_typescripts_in_pin_mode() {
    for &(code, source) in REJECTED {
        rejected_by_its_row_alone(code, source);
    }
    // `never-type-argument` (O-255): neither mode has an error.
    let (ours, pin) = codes(
        "const none: Record<string, never> = {};\nconst xs: Array<never> = [];\nconsole.log(none, xs);\n",
    );
    assert_eq!((ours, pin), (Vec::new(), Vec::new()));
}

#[test]
fn a_copy_a_row_of_prf_157_rejects_is_typescripts_in_pin_mode() {
    for (code, source) in [
        // `instance-rest` (O-578), of an interface and of a built-in.
        (
            "STC0037",
            "interface I { x: number; m(): number }\nfunction s(v: I): number { const { x, ...r } = v; return r.m() + x; }\nconsole.log(s);\n",
        ),
        (
            "STC0173",
            "const { ...r } = new Error(\"m\");\nconsole.log(r.message.length);\n",
        ),
        // `interface-function-property-spread` (O-579).
        (
            "STC0037",
            "class P { v = 1; m(): number { return 2; } }\ninterface I { m: () => number }\nfunction s(v: I): number { return { ...v }.m(); }\nconsole.log(s(new P()));\n",
        ),
        // `built-in-subclass-spread` (O-580).
        (
            "STC0173",
            "class E2 extends Error { code = 1; }\nconsole.log({ ...new E2(\"m\") }.message);\n",
        ),
        // `object-assign-index-source` (O-581), of a record and of an array.
        (
            "STC0175",
            "const c: { n: number } = { n: 1 };\nconst m: Record<string, string> = { n: \"x\" };\nObject.assign(c, m);\nc.n.toFixed(1);\n",
        ),
        (
            "STC0175",
            "const xs = [1];\nconst b: boolean = Object.assign({ 0: true }, xs)[0];\nconsole.log(b);\n",
        ),
        // `object-assign-held-instance` (O-582), by a type and by a call.
        (
            "STC0037",
            "class P { x = 1; m(): number { return 2; } }\nconst p: Readonly<P> = new P();\nconsole.log(Object.assign({}, p).m());\n",
        ),
        (
            "STC0037",
            "class P { x = 1; m(): number { return 2; } }\nfunction g<T extends object>(t: T) { return Object.assign({}, t); }\nconsole.log(g(new P()).m());\n",
        ),
        // The same of a function passed as a value, and by an argument held at
        // an interface (PRF-217).
        (
            "STC0037",
            "class P { x = 1; m(): number { return 2; } }\nfunction g<T extends object>(t: T) { return Object.assign({}, t); }\nconsole.log([new P()].map(g)[0]?.m());\n",
        ),
        (
            "STC0037",
            "interface I { m(): number }\nclass P { m(): number { return 2; } }\nfunction made(): I { return new P(); }\nfunction g<T extends object>(t: T) { return Object.assign({}, t); }\nconsole.log(g(made()).m());\n",
        ),
        // `object-assign-parameter-built-in` (O-637).
        (
            "STC0037",
            "function g<T extends object>(t: T) { return Object.assign({}, t); }\nconsole.log(g([1, 2]).length);\n",
        ),
        // `built-in-interface-copy` (O-638).
        (
            "STC0173",
            "interface MyErr extends Error { code: number }\nfunction f(e: MyErr): string { return { ...e }.message; }\nconsole.log(f);\n",
        ),
        (
            "STC0173",
            "function f(e: Readonly<Error>): string { const { name, ...r } = e; return name + r.message; }\nconsole.log(f);\n",
        ),
        // `object-assign-inferred-source` (O-594).
        (
            "STC0175",
            "const u: { n: number } = { n: 1 };\nconst m = new Map([[\"a\", 1]]);\nObject.assign(u, { n: m.get(\"q\") });\nu.n.toFixed(1);\n",
        ),
    ] {
        rejected_by_its_row_alone(code, source);
    }
}

/// Generic functions whose `Object.assign` writes onto a type parameter's
/// value, or copies one.
const GENERIC_ASSIGNS: &str = "function g<T extends object>(t: T) { return Object.assign({}, t); }
function any<T>(t: T) { return Object.assign({}, t); }
function row<T extends object>(t: T, xs: number[]) { return Object.assign(t, xs); }
function record<T extends object>(t: T, m: Record<string, number>) { return Object.assign(t, m); }
function onto<T extends object, U extends object>(t: T, u: U): T { return Object.assign(t, u); }
function put<T extends object>(t: T, m: Record<string, number>): void { Object.assign(t, m); }
interface MyErr extends Error { code: number }
interface Table extends Map<string, number> { id: string }
interface I { id: string; m(): number }
const m: Record<string, number> = { a: 1 };
const o: { a: string } = { a: \"x\" };
";

#[test]
fn an_object_assign_of_a_built_in_interface_is_rejected_by_its_row_alone() {
    // `object-assign-of-built-in-interface` (O-670): each member is
    // `undefined` in JavaScript, and the function an object that is called.
    for program in [
        "function f(e: MyErr): string { return Object.assign({}, e).message; }\nconsole.log(f);",
        "function f(e: Pick<Error, \"message\">): string { return Object.assign({}, e).message; }\nconsole.log(f);",
        "function f(e: Readonly<Error>): string { return Object.assign({}, e).message; }\nconsole.log(f);",
        "function f(e: MyErr): string { return g(e).message; }\nconsole.log(f);",
        "function f(t: Table): number { return g(t).size; }\nconsole.log(f);",
        "const v: number = any(\"ab\").length;\nconsole.log(v);",
        "const v: number = g(() => 1)();\nconsole.log(v);",
    ] {
        rejected_by_its_row_alone("STC0037", &format!("{GENERIC_ASSIGNS}{program}\n"));
    }
}

#[test]
fn an_object_assign_of_a_dropped_row_is_typescripts_in_both_modes() {
    // TypeScript's behavior, which the operator keeps (D-1595). JavaScript's
    // result, by Node, is beside each.
    for program in [
        // `object-assign-parameter-target` (O-669): a number each.
        "const v: boolean = row({ 0: true }, [4])[0];\nconsole.log(v);",
        "const v: string = record({ a: \"x\" }, m).a;\nconsole.log(v);",
        "const v: string = onto(o, { a: 1 }).a;\nconsole.log(v);",
        "put(o, m);\nconst v: string = o.a;\nconsole.log(v);",
        // `object-assign-given-interface` (O-671): 5 of this literal, and a
        // `TypeError` of a package's instance.
        "function f(i: I): number { return g(i).m(); }\nconsole.log(f({ id: \"a\", m: () => 5 }));",
        // Right in JavaScript, beside the programs of these rows and O-670.
        "const v: number = record({ a: 5 }, m).a;\nconsole.log(v);",
        "function f(e: MyErr): string { return Object.assign({}, e, { name: e.name, message: e.message }).message; }\nconsole.log(f);",
        "function f(e: MyErr): string { return Object.assign(new Error(\"n\"), e).message; }\nconsole.log(f);",
    ] {
        let source = format!("{GENERIC_ASSIGNS}{program}\n");
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
}

#[test]
fn a_guard_before_an_object_assign_is_read_by_the_rules_of_a_type_parameter() {
    let class = "class P { x = 1; m(): number { return 2; } }\n";
    for program in [
        "function clone<T>(t: T): T { if (Array.isArray(t)) return t.slice() as unknown as T; if (typeof t === \"object\" && t !== null) return Object.assign({}, t); return t; }\nconsole.log(clone([1, 2]).length, clone(\"ab\").length);",
        "function clone<T extends object>(t: T): T { return Array.isArray(t) ? t : Object.assign({}, t); }\nconsole.log(clone([1, 2]).length);",
        "function clone<T extends object>(t: T): T { if (t instanceof P) return t; return Object.assign({}, t); }\nconsole.log(clone(new P()).m());",
        "function isP(v: unknown): v is P { return v instanceof P; }\nfunction clone<T extends object>(t: T): T { if (isP(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(new P()).m());",
    ] {
        let source = format!("{class}{program}\n");
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
    for program in [
        // The guard is of another class, or lets the array through.
        "class Q { y = 1; m(): number { return 3; } }\nfunction clone<T extends object>(t: T): T { if (t instanceof P) return t; return Object.assign({}, t); }\nconsole.log(clone(new Q()).m());",
        "function clone<T>(t: T): T { if (typeof t === \"object\" && t !== null) return Object.assign({}, t); return t; }\nconsole.log(clone([1, 2]).length);",
    ] {
        rejected_by_its_row_alone("STC0037", &format!("{class}{program}\n"));
    }
}

#[test]
fn what_gives_an_object_assign_a_value_and_what_tests_it_is_read_in_submilli_mode_alone() {
    // What I-2547 has right, by a guard's body, a test after a predicate, a path
    // and a field; and what I-2549 and I-2551 have wrong.
    let classes = "class P { x = 1; m(): number { return 2; } }\nclass Twin { x = 1; m(): number { return 7; } }\nfunction isP(v: unknown): v is P { return v instanceof P; }\n";
    for program in [
        "function isObject(v: unknown): v is object { return typeof v === \"object\" && v !== null; }\nfunction clone<T>(t: T): T { if (!isObject(t)) return t; return Object.assign({}, t); }\nconsole.log(clone(() => 1)());",
        "function clone<T extends object>(t: T): T { if (isP(t)) return t; if (t instanceof Twin) return t; return Object.assign({}, t); }\nconsole.log(clone(new Twin()).m());",
        "function clone<T extends object>(o: { v: T }): T { if (o.v instanceof P) return o.v; return Object.assign({}, o.v); }\nconsole.log(clone({ v: new P() }).m());",
        "class Box<T extends object> { constructor(readonly v: T) {} copy(): T { return Object.assign({}, this.v); } }\nfunction clone<U extends object>(u: U): U { if (u instanceof P) return u; return new Box(u).copy(); }\nconsole.log(clone(new P()).m());",
    ] {
        let source = format!("{classes}{program}\n");
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
    for program in [
        "function copy<T extends object>(o: { v: T }, w: T): T { return Object.assign({}, o.v); }\nconsole.log(copy({ v: new P() }, { x: 1, m: () => 3 }).m());",
        "class Box<T extends object> { copy(t: T): T { return Object.assign({}, t); } }\nconsole.log(new Box<P>().copy(new P()).m());",
        "function copy<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<U extends P | Twin>(u: U): U { if (u instanceof P) return u; return copy(u); }\nconsole.log(outer<P | Twin>(new Twin()).m());",
        "function copy<T extends object>(t: T): T { return Object.assign({}, t); }\nfunction outer<K extends \"m\" | \"x\">(u: Pick<P, K>): object { return copy(u); }\nfunction f(v: Pick<P, \"m\">): boolean { return \"m\" in outer(v); }\nconsole.log(f(new P()));",
    ] {
        rejected_by_its_row_alone("STC0037", &format!("{classes}{program}\n"));
    }
}

#[test]
fn undefined_and_null_given_to_an_object_assign_are_typescripts_in_both_modes() {
    // Row `object-assign-parameter-nullish` (O-709) was dropped by the
    // operator (D-1746): TypeScript's behavior is kept (I-2546).
    let merge = "function merge<T, U>(t: T, u: U): T & U { return Object.assign({}, t, u); }\n";
    for program in [
        "function f(o: { b: number } | undefined): number { return merge({ a: 1 }, o).b; }\nconsole.log(f({ b: 2 }));",
        "function f(o: { b: number } | null): number { return merge({ a: 1 }, o).b; }\nconsole.log(f(null));",
        "function f(o?: { b: number }): object { return merge({ a: 1 }, o); }\nconsole.log(f());",
    ] {
        let source = format!("{merge}{program}\n");
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
}

#[test]
fn a_setter_alone_read_past_a_cast_or_a_generic_is_typescripts_in_pin_mode() {
    // `setter-only-read` (O-120), past a cast, by a key of a type parameter,
    // in a mapped type and in an intersection (I-1045).
    let none: [&str; 0] = [];
    for body in [
        "console.log((new W() as { w: number }).w);",
        "function get<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }\nconsole.log(get(new W(), \"w\"));",
        "function ro<T>(x: T): Readonly<T> { return x; }\nconsole.log(ro(new W()).w);",
        "console.log(Object.assign(new W(), { w: 3 }).w);",
    ] {
        let source = format!("class W {{ v = 1; set w(n: number) {{ this.v = n; }} }}\n{body}\n");
        let (ours, pin) = codes(&source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, ["STC0118"], "{source}");
    }
}

#[test]
fn a_call_of_object_assign_is_of_the_type_of_its_value_in_submilli_mode_alone() {
    // Rows `object-assign-primitive-source` (O-215),
    // `object-assign-nullish-source` (O-216) and
    // `object-assign-instance-source` (O-217): each read the value has not is
    // an error, and TypeScript's own type accepts it.
    let none: [&str; 0] = [];
    let (ours, pin) = codes(
        "function f(o?: { b: number }): number { const r = Object.assign({ a: 1 }, o); return r.b; }\nconsole.log(f());\n",
    );
    assert_eq!((ours, pin), (vec!["TS2322".to_string()], Vec::new()));
    for source in [
        "class P { x = 1; m(): number { return 2; } }\nconsole.log(Object.assign({}, new P()).m());\n",
        "console.log(Object.assign({}, [1, 2]).length);\n",
        "function f(s: string): number { return Object.assign({ a: 1 }, s).length; }\nconsole.log(f(\"a\"));\n",
    ] {
        let (ours, pin) = codes(source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, ["TS2339"], "{source}");
    }
    // `object-assign-record-source` (O-596): a key's read, by a target of a
    // type parameter too.
    for source in [
        "function f(m: Record<string, number>, k: string): number { return Object.assign({ z: \"a\", n: 1 }, m)[k]; }\nconsole.log(f({}, \"z\"));\n",
        // By a spread and a rest of the value, and beside a function.
        "function f(m: Record<string, number>, k: string): number { const r = { ...Object.assign({ z: \"a\" as string | number }, m) }; return r[k]; }\nconsole.log(f({}, \"z\"));\n",
        "function f(m: Record<string, number>, k: string): number { const { ...r } = Object.assign({ z: \"a\" as string | number }, m); return r[k]; }\nconsole.log(f({}, \"z\"));\n",
        "const twice = (n: number) => n * 2;\nfunction f(m: Record<string, number>, k: string): number { return Object.assign({ x: 1, twice }, m)[k]; }\nconsole.log(f({}, \"twice\"));\n",
        "function h<T extends object>(t: T, xs: number[]) { return Object.assign(t, xs); }\nfunction f(i: number): number { return h({ 0: true }, [])[i]; }\nconsole.log(f(0));\n",
    ] {
        let (ours, pin) = codes(source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, ["TS2322"], "{source}");
    }
    // What a key writes there is TypeScript's in both modes (I-2399, I-2400).
    for (source, expected) in [
        (
            "function f(xs: number[], i: number, v: string | number): void { const r = Object.assign({ 5: \"x\" as string | number }, xs); r[i] = v; [r[i]] = [v]; console.log(r); }\nconsole.log(f);\n",
            vec!["TS2322", "TS2322"],
        ),
        (
            "function f(xs: number[], i: number, j: number): void { const r = Object.assign({ 5: \"x\" as string | number }, xs); let t = r[i]; t = r[j]; r[i] = t; r[i]++; console.log(r); }\nconsole.log(f);\n",
            vec![],
        ),
        (
            "function f(m: Record<string, number>, j: string, k: string): void { const r = Object.assign({ z: \"x\" as string | number }, m); r[j] = r[k]; console.log(r); }\nconsole.log(f);\n",
            vec![],
        ),
    ] {
        let (ours, pin) = codes(source);
        assert_eq!(pin, expected, "{source}");
        assert_eq!(ours, expected, "{source}");
    }
    // A member of the target, which a primitive source hides from no read
    // (O-135 reads the member of `{ a: number } & false` as the primitive's).
    let (ours, pin) = codes(
        "function f(flag: false): number { return Object.assign({ a: 1 }, flag).a; }\nconsole.log(f(false));\n",
    );
    assert_eq!((ours, pin), (Vec::new(), Vec::new()));
}

#[test]
fn what_follows_a_key_read_of_an_object_assign_is_typescripts_in_both_modes() {
    const DECLARE: &str = "const m: Record<string, number> = { y: 1 };\nconst no = (): boolean => false;\nfunction pick(b: boolean) { return b ? \"p\" : 3; }\nfunction id<T>(v: T): T { return v; }\n";
    let array = |body: &str| {
        format!(
            "{DECLARE}function f(xs: number[], i: number, j: number, u: string | number): void {{ const r = Object.assign({{ 5: \"x\" as string | number }}, xs); {body} console.log(r, i, j, u, pick(true)); }}\nconsole.log(f);\n"
        )
    };
    let record = |body: &str| {
        format!(
            "{DECLARE}function f(j: string, k: string): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); {body} console.log(j, k); }}\nconsole.log(f);\n"
        )
    };
    let circle = |made: &str| {
        format!(
            "{DECLARE}class S {{ n = 1; get(k: string) {{ const v = Object.assign({{ b: {made}, y: 1 }}, m)[k]; if (v instanceof S) return v; return new S(); }} get go() {{ return no() ? new S().get(\"b\") : new S(); }} }}\nconsole.log(new S().go);\n"
        )
    };
    let read = |left: &str| {
        format!(
            "{DECLARE}const inner = {{ f: () => o.read(\"y\") }};\nconst o = {{ read: (k: string) => {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return {left} ?? {{ f: () => 1 }}; }} }};\nconsole.log(o.read(\"y\"));\n"
        )
    };
    // TypeScript's errors: of a write beside a read (I-2576), and of a
    // function whose value is a circle (I-2579). Its TS2358, of an
    // `instanceof` on what the signature calls a number, is none here: the
    // value may hold an object (D-1627).
    for (source, in_pin, in_ours) in [
        (
            array("r[j] = [r[i], u][0];"),
            vec!["TS2322"],
            vec!["TS2322"],
        ),
        (
            array("let t = r[i]!; t = \"s\";"),
            vec!["TS2322"],
            vec!["TS2322"],
        ),
        (
            circle("new S()"),
            vec!["TS7023", "TS2358", "TS7023"],
            vec!["TS7023", "TS7023"],
        ),
    ] {
        let (ours, pin) = codes(&source);
        assert_eq!(pin, in_pin, "{source}");
        assert_eq!(ours, in_ours, "{source}");
    }
    // What it accepts: a `Record`'s value that is used otherwise too
    // (I-2577), an operator's value (I-2578), and a read within another form
    // on the left of a `??` (I-2581).
    for source in [
        record("r[j] = r[k]; const a = r; a[k] = a[j]; const c = { ...r }; c[j] = c[k];"),
        record("r[j] = r[k]; console.log(JSON.stringify(id({ ...r })));"),
        array("const v = (r[i] += 1); const w = (r[j] ||= 1); console.log(v, w);"),
        record("const v = (r[k] ??= 1); r[k] -= 1; console.log(v);"),
        read("id(r[k])"),
        read("[r[k]][0]"),
    ] {
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
    // The rows' own error, of what the value may hold (O-596).
    for source in [
        array("const n: number = (r[i] += 1); console.log(n);"),
        record("const n: number = (r[k] ??= 1); console.log(n);"),
    ] {
        let (ours, pin) = codes(&source);
        assert_eq!(pin, Vec::<String>::new(), "{source}");
        assert_eq!(ours, ["TS2322"], "{source}");
    }
}

/// `make`, which gives an `Object.assign`'s value of a member `z` whose type
/// takes the `Record`'s and more, and `body` as what `f` returns.
fn of_a_records_name(body: &str) -> String {
    format!(
        "type Rec = Record<string, number>;\ntype Modes = Record<string, \"on\" | \"off\">;\nconst m: Rec = {{ q: 4 }};\nconst s: Modes = {{ a: \"on\" }};\nconst k: string = \"z\";\nconst make = () => Object.assign({{ z: \"a\" as string | number }}, m);\nfunction f() {{ {body} }}\nconsole.log(f(), k, make(), s);\n"
    )
}

#[test]
fn what_a_records_name_reads_of_an_object_assign_is_typescripts_in_both_modes() {
    // Row `object-assign-record-name` (O-797) is dropped: the operator keeps
    // TypeScript's behavior, the wrong reads with it (I-2877, D-1746).
    // JavaScript's result, by Node, is beside each.
    for body in [
        // Wrong, `NaN` of what the type calls a number: a name, a parameter,
        // what a function gives, a member, a copy.
        "const v: Rec = make(); return v[k]! * 2;",
        "const v: Rec = make(); return v.z! * 2;",
        "const g = (v: Rec): number => v[k]! * 2; return g(make());",
        "const g = (): Rec => make(); return g()[k]! * 2;",
        "const o: { t: Rec } = { t: make() }; return o.t[k]! * 2;",
        "const v: Rec = { ...make() }; return v[k]! * 2;",
        "const v: Readonly<Rec> = make(); return v[k]! * 2;",
        // Wrong: the text `0a4`, and 0 of a `null`.
        "const v: Rec = make(); let t = 0; for (const p in v) { t += v[p]!; } return t;",
        "const v: Rec = Object.assign({ z: null as number | null }, m); return v[k]! * 2;",
        // Right, though the value is given to the narrower signature:
        // `z,q`, the value's text, 8, 8, `on` and 4.
        "const v: Rec = make(); return Object.keys(v).join();",
        "const v: Rec = make(); return JSON.stringify(v);",
        "const v: Rec = make(); return v.q! * 2;",
        "const v: Rec = Object.assign({ q: \"a\" as string | number }, m); return v.q! * 2;",
        "const g = (v: Modes) => v[\"a\"]; return g(Object.assign({ title: \"t\" }, s));",
        "const v: Rec = make(); let t = 0; for (const p in v) { const x: unknown = v[p]; if (typeof x === \"number\") { t += x; } } return t;",
        // Right, and sound: 2, an optional member of the signature's own type.
        "const t: { z?: number } = { z: 1 }; const v: Rec = Object.assign(t, m); return v[k]! * 2;",
        // The repairs: `a`, `a`, 8 and `b`.
        "const v: Readonly<Record<string, string | number>> = make(); return v[k];",
        "const v: Record<string, string | number> = { ...make() }; return v[k];",
        "const r = make(); const v: typeof r = r; return v.q! * 2;",
        "const r = make(); const v: typeof r = Object.assign({ z: \"b\" as string | number }, m); return [r, v][1]![k];",
    ] {
        let source = of_a_records_name(body);
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
    let none: [&str; 0] = [];
    // No repair: a mutable `Record` of the wider type may be written a string
    // where `m`'s type is read (row `index-variance`, O-47).
    let source =
        of_a_records_name("const v: Record<string, string | number> = make(); return v[k];");
    let (ours, pin) = codes(&source);
    assert_eq!(pin, none, "{source}");
    assert_eq!(ours, ["TS2322"], "{source}");
    // A member that takes no value of the `Record`'s type is an error at the
    // call, whatever reads the value (row `object-assign-index-source`, O-581).
    rejected_by_its_row_alone(
        "STC0175",
        &of_a_records_name("const v: Rec = Object.assign({ title: \"t\" }, m); return v.q;"),
    );
}

#[test]
fn a_declaration_beside_a_catch_variable_is_its_rows_or_typescripts_error() {
    // Row `catch-block-declaration` (O-653): of a class, beside the refusal
    // of its lowering, whether or not the variable's type is written.
    let none: [&str; 0] = [];
    for variable in ["e", "e: unknown"] {
        let source = format!(
            "try {{ console.log(1); }} catch ({variable}) {{ class e {{}} console.log(new e()); }}\n"
        );
        let (ours, pin) = codes(&source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, ["STC0053", "STC0371"], "{source}");
    }
    // Of a `let` or a `const` beside a variable of no written type,
    // TypeScript's own error, in both modes.
    for block in ["let e = 2; console.log(e);", "const e = 2; console.log(e);"] {
        let source = format!("try {{ console.log(1); }} catch (e) {{ {block} }}\n");
        let (ours, pin) = codes(&source);
        assert_eq!(pin, ["TS2492"], "{source}");
        assert_eq!(ours, ["TS2492"], "{source}");
    }
    // An `enum`, TypeScript's behavior (O-677, which the operator dropped,
    // D-1746).
    for variable in ["e", "e: unknown"] {
        let source = format!(
            "try {{ console.log(1); }} catch ({variable}) {{ enum e {{ A }} console.log(e.A); }}\n"
        );
        assert_eq!(codes(&source), (Vec::new(), Vec::new()), "{source}");
    }
}

#[test]
fn a_member_written_before_a_spread_is_typescripts_in_both_modes() {
    // Row `spread-over-written-member`, which the operator dropped (O-654):
    // TypeScript's behavior, of a member that the spread's type does not
    // list, and of the common forms a rule would reject.
    let none: [&str; 0] = [];
    for source in [
        "function f(x: { a: number }): number { return { b: 1, ...x }.b; }\nconst held = { a: 1, b: \"s\" };\nconsole.log(f(held));\n",
        "function f(o: { k?: number }): { kind: string; k?: number } { return { kind: \"x\", ...o }; }\nconsole.log(f({}).kind);\n",
        "function f(o: { a?: number }): { a?: number; b: number } { const defaults = { a: 1, b: 2 }; return { ...defaults, ...o }; }\nconsole.log(f({}).b);\n",
        // Written after the spread, the member is the literal's own.
        "function f(x: { a: number }): number { return { ...x, b: 1 }.b; }\nconst held = { a: 1, b: \"s\" };\nconsole.log(f(held));\n",
    ] {
        let (ours, pin) = codes(source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, none, "{source}");
    }
}
