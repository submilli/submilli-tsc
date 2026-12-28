//! Row `setter-only-read` (O-120, STC0118) where no signature tells that a
//! value has a property with a setter alone, and what the program writes does
//! (PRF-145, I-1734, `absent_member_rules::origins`): each read that gives
//! `undefined` at a type without it, whatever runs, is an error at the text
//! named, and TypeScript accepts it. A program one of whose values may have
//! the property is TypeScript's.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};

/// What each program declares.
const DECLARED: &str = "class W { v = 1; set w(n: number) { this.v = n; } }
class G { v = 1; set w(n: number) { this.v = n; } }
class X extends G { get w(): number { return 9; } set w(n: number) { this.v = n; } }
interface P { v: number; w: number }
type R = { readonly w: number };
function ro<T>(x: T): Readonly<T> { return x; }
function get<T, K extends keyof T>(o: T, k: K): T[K] { return o[k]; }
function id<T>(x: T): T { return x; }
function take(p: R): number { return p.w; }
function bound<T extends R>(p: T): number { return p.w; }
function both<A extends object, B>(a: A, b: B): A & B { return Object.assign(a, b); }
function part<T>(x: T, p: Partial<T>): Readonly<T> { return x; }
function run<T>(x: T, f: (x: T) => Readonly<T>): Readonly<T> { return f(x); }
function wrap<T>(x: T): { readonly value: Readonly<T> } { return { value: x }; }
function open<T>(x: T): { value: Readonly<T> } { return { value: x }; }
function held<T, K extends keyof T>(o: T, k: K): { readonly value: T[K] } { return { value: o[k] }; }
function pick<T>(x: T, p: Readonly<T>): Readonly<T> { return p; }
function either<T>(x: T, p: Readonly<T>, c: boolean): Readonly<T> { return c ? p : x; }
class Box<T> { constructor(readonly value: T) {} at<K extends keyof T>(k: K): T[K] { return this.value[k]; } view(): Readonly<T> { return this.value; } }
class Store<T> { private m: Partial<T> = {}; set<K extends keyof T>(k: K, v: T[K]): void { this.m[k] = v; } get<K extends keyof T>(k: K): T[K] | undefined { return this.m[k]; } }
class Conf { readonly view: Readonly<W> = ro(new W()); constructor(o: Partial<Conf>) { Object.assign(this, o); } }
class Base { readonly view: Readonly<W> = ro(new W()); made(): Readonly<W> { return ro(new W()); } sole(): Readonly<W> { return ro(new W()); } }
class Below extends Base { override readonly view: Readonly<W> = { v: 1, w: 2 }; override made(): Readonly<W> { return { v: 1, w: 2 }; } }
class Two<T> { constructor(readonly x: T, p: { readonly w: number }) { console.log(p.w); } read(p: { readonly w: number }): number { return p.w; } }
class Self { me(): Readonly<this> { return this; } }
class OfSelf extends Self { set w(n: number) { } }
";

/// The program of `body`, a function's.
fn program(body: &str) -> String {
    format!(
        "{DECLARED}function f(o: W, low: G, u: W | P, plain: Readonly<W>, c: boolean): void {{ {body} }}\n"
    )
}

/// The code and the text of each error of `source` in `submilli` mode, and
/// the codes of `pin` mode's.
fn errors(source: &str) -> (Vec<(String, String)>, Vec<String>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    (
        ours.iter()
            .map(|diagnostic| {
                let start = usize::try_from(diagnostic.span.start).unwrap();
                let end = usize::try_from(diagnostic.span.end).unwrap();
                (
                    diagnostic.code.to_string(),
                    source.get(start..end).unwrap().to_string(),
                )
            })
            .collect(),
        pin.iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect(),
    )
}

/// That each body has the one error, at the text beside it, in `submilli`
/// mode alone.
fn refused(cases: &[(&str, &str)]) {
    for &(body, at) in cases {
        let expected = (
            vec![("STC0118".to_string(), at.to_string())],
            Vec::<String>::new(),
        );
        assert_eq!(errors(&program(body)), expected, "{body}");
    }
}

/// That no mode has an error of any body.
fn accepted(bodies: &[&str]) {
    for body in bodies {
        assert_eq!(errors(&program(body)), (Vec::new(), Vec::new()), "{body}");
    }
}

#[test]
fn a_view_that_a_functions_body_gives_is_write_only() {
    refused(&[
        // An `A & B`, and a generic given a `Partial<T>` or a callback.
        ("console.log(both(o, { w: 3 }).w);", "both(o, { w: 3 }).w"),
        (
            "const r = both(o, { w: 3 }); const { v, w } = r; console.log(v, w);",
            "w",
        ),
        ("console.log(part(o, { w: 4 }).w);", "part(o, { w: 4 }).w"),
        ("console.log(part(o, {})[\"w\"]);", "part(o, {})[\"w\"]"),
        (
            "console.log(run(o, (x) => ro(x)).w);",
            "run(o, (x) => ro(x)).w",
        ),
        ("console.log(run<W>(o, ro).w);", "run<W>(o, ro).w"),
        // A use of the value at a type, or a bound, that reads the property.
        ("console.log(take(part(o, {})));", "part(o, {})"),
        ("console.log(bound(ro(o)));", "ro(o)"),
        (
            "console.log(bound(c ? plain : part(o, {})));",
            "part(o, {})",
        ),
        // Through other calls, a condition, a variable, a pattern, a loop.
        // (What `new G()` makes is no `X`.)
        ("console.log(part(new G(), {}).w);", "part(new G(), {}).w"),
        ("console.log(ro(ro(o)).w);", "ro(ro(o)).w"),
        (
            "console.log(id(part(c ? o : new W(), {})).w);",
            "id(part(c ? o : new W(), {})).w",
        ),
        ("let r = part(o, {}); console.log(r.w);", "r.w"),
        (
            "const { ...r } = part(o, {}); console.log(r.v);const { a } = { a: part(o, {}) }; console.log(a.w);",
            "a.w",
        ),
        (
            "for (const r of [part(o, {}), ro(new W())]) { console.log(r.w); }",
            "r.w",
        ),
        ("const h = () => part(o, {}); console.log(h().w);", "h().w"),
        (
            "function g<T>(x: T): Readonly<T> { const h = (): Readonly<T> => x; return h(); } console.log(id(g(o)).w);",
            "id(g(o)).w",
        ),
        (
            "function g<T>(x: T, y = x): Readonly<T> { if (c) { return ro(x); } return y; } console.log(part(g(o), {}).w);",
            "part(g(o), {}).w",
        ),
        // The function's own type, where no generic is.
        (
            "const h = (x: W, y: string): R => id(x) as R; console.log(h(o, \"\").w);",
            "id(x) as R",
        ),
    ]);
}

#[test]
fn a_view_that_a_member_holds_is_write_only() {
    refused(&[
        ("console.log(wrap(o).value.w);", "wrap(o).value.w"),
        (
            "const { value } = wrap(o); console.log(value.w);",
            "value.w",
        ),
        ("console.log(new Base().sole().w);", "new Base().sole().w"),
        ("console.log(new OfSelf().me().w);", "new OfSelf().me().w"),
        // A method of a generic class reads it.
        (
            "const b = new Box(o); console.log(b.at(\"w\"));",
            "b.at(\"w\")",
        ),
        (
            "console.log(ro(new Box(o).view()).w);",
            "ro(new Box(o).view()).w",
        ),
        // A read that the function returns within an object.
        ("console.log(held(o, \"w\").value);", "held(o, \"w\").value"),
        (
            "const g: <T, K extends keyof T>(o: T, k: K) => T[K] = get; console.log(g(o, \"w\"));",
            "g(o, \"w\")",
        ),
    ]);
}

#[test]
fn a_cast_of_what_holds_a_setter_tells_what_is_read_straight_off_it() {
    refused(&[
        ("for (const x of [o] as R[]) { console.log(x.w); }", "x.w"),
        (
            "console.log(({ a: o } as { a: R }).a.w);",
            "({ a: o } as { a: R }).a.w",
        ),
    ]);
    accepted(&[
        // A name's may be written, and so may what a function is given.
        "const xs = [o] as { w: number }[]; xs[0] = { w: 3 }; console.log(xs[0]!.w);",
        "const h = { last: null as W | null } as { last: P | null }; h.last = { v: 1, w: 2 }; console.log(h.last?.w);",
        "const xs = [o] as (W | P)[]; console.log(xs.length);",
        // A member of the union takes the value and reads no `w`.
        "const e = o as W | P; console.log(e.v);",
    ]);
}

#[test]
fn a_value_that_may_have_the_property_is_typescripts() {
    accepted(&[
        // The function gives another value, or may.
        "console.log(pick(o, { v: 1, w: 2 }).w, pick(o, plain).w);",
        "console.log(either(o, { v: 1, w: 2 }, c).w);",
        "console.log(run<W>(o, () => ({ v: 1, w: 2 })).w, run<W>(o, () => plain).w);",
        "function g<T>(x: T, y?: Readonly<T>): Readonly<T> { return y ?? x; } console.log(g<W>(o, plain).w);",
        "function g<T>(x: T, y: Readonly<T> = x): Readonly<T> { return y; } console.log(g<W>(o, plain).w);",
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { let r: Readonly<T> = x; r = y; return r; } console.log(g<W>(o, plain).w);",
        "function g<T>(...xs: Readonly<T>[]): Readonly<T> { return xs[0]!; } console.log(g<W>(ro(o), plain).w);",
        "function g<T>(x: T, n: number, y: Readonly<T>): Readonly<T> { return n > 0 ? g(x, n - 1, y) : y; } console.log(g<W>(o, 2, plain).w);",
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { return x instanceof W ? y : x; } console.log(g<W>(o, plain).w);",
        // TypeScript types the condition, and what is made of it, as `x`'s.
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { const r = c ? y : x; return ro(r); } console.log(g<W>(o, plain).w);",
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { return { b: c ? y : x }.b; } console.log(g<W>(o, plain).w);",
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { return new Box(c ? y : x).value; } console.log(g<W>(o, plain).w);",
        "function g<T>(x: T, y: Readonly<T>): Readonly<T> { return id(c ? y : x); } console.log(g<W>(o, plain).w);",
        // A holder that may be written, or a class below that has another.
        "const h = open(o); h.value = plain; console.log(h.value.w);",
        "const h: { value: Readonly<W> } = { value: ro(o) }; h.value = plain; console.log(h.value.w);",
        "const xs: Readonly<W>[] = [ro(o)]; xs[0] = plain; for (const x of xs) { console.log(x.w); }",
        "let r: Readonly<W> = part(o, {}); r = plain; console.log(r.w);",
        "console.log(new Conf({ view: { v: 1, w: 2 } }).view.w);",
        "const h: { readonly value: Readonly<W> } = { value: ro(o) }; Object.assign(h, { value: plain }); console.log(h.value.w);",
        "const h = wrap(o); (h as { value: Readonly<W> }).value = plain; console.log(h.value.w);",
        "const b: Base = new Below(); console.log(b.view.w, b.made().w);",
        // A read that may be of another value, or none.
        "const s = new Store<W>(); s.set(\"w\", 3); console.log(s.get(\"w\"));",
        "function g<T, K extends keyof T>(x: T, k: K, d: T[K]): T[K] { return x[k] ?? d; } console.log(g(o, \"w\", 3));",
        // A getter beside the setter, below or in the value's own class; the
        // rest of the value; a write.
        "const r = part(new G(), {}); if (r instanceof X) { console.log(r.w); }",
        "function g<T extends G>(x: T): number { const r = part(x, {}); if (r instanceof X) { return r.w; } return r.v; } console.log(g(new X()));",
        // A `G` may be an `X`; an interface's value, of any class.
        "console.log(part(low, {}).w, id(part(low, {})).w);",
        "function g<T extends G>(x: T): number { return part(x, {}).w; } console.log(g(new X()));",
        "function g(x: { set w(n: number) }): number { return part(x, {}).w; } console.log(g(new X()));",
        "console.log(part(new X(), {}).w, new Box(new X()).at(\"w\"), wrap(new X()).value.w);",
        "const r = both(o, { w: 3 }); r.w = 5; console.log(r.v, part(o, {}).v, bound({ w: 1 }));",
        "const r = both({ v: 1, w: 2 }, { w: 3 }); console.log(r.w, take(r));",
    ]);
}

#[test]
fn a_value_beside_another_is_used_at_no_type_of_the_others() {
    // TypeScript gives the right side of a `??` the left's type as a hint:
    // it is no type that the value is read by, and a `null` beside a view is
    // none either.
    accepted(&[
        "const m = (): P | null => null; const r = m() ?? ro(o); console.log(r.v);",
        "const h: { m: Readonly<W> } = { m: (c ? ro(o) : null) ?? plain }; console.log(h.m.v);",
        // Nor is a type inferred from both, or a union with a member that takes
        // the value and reads no `w`.
        "const m: P[] = []; console.log(id(m[0] ?? part(o, {})).v, new Set([m[0] ?? part(o, {})]).size);",
        "const m: P[] = []; console.log(id(m[0] ?? ro(o)).v, [1].map(() => m[0] ?? part(o, {})).length);",
        "const e: { readonly v: number } | P = part(o, {}); console.log(e.v);",
        "const h = (p: { readonly v: number } | R): void => { console.log(p); }; h(part(o, {})); h(ro(o));",
    ]);
    refused(&[(
        "const m = (): P | null => null; console.log(take(m() ?? ro(o)));",
        "ro(o)",
    )]);
    refused(&[(
        "const m: P[] = []; console.log(bound(m[0] ?? part(o, {})));",
        "part(o, {})",
    )]);
    // What a function states where it infers nothing, or beside what it
    // infers, is what reads the value.
    for call in [
        "function g(p: { readonly w: number }): number { return p.w; } console.log(g(@));",
        "const g = (p: { readonly w: number }[]): number => p.length; console.log(g([@]));",
        "function g(p: { a: { readonly w: number } }): number { return p.a.w; } console.log(g({ a: @ }));",
        "function g(p: P | { readonly w: number }): number { return p.w; } console.log(g(@));",
        "function g<T>(x: T, p: { readonly w: number }): number { return p.w; } console.log(g(1, @));",
        "function g<T>(p: { x: T; a: { readonly w: number } }): number { return p.a.w; } console.log(g({ x: 1, a: @ }));",
        "function g<T>(p: [T, { readonly w: number }]): number { return p[1].w; } console.log(g([1, @]));",
        "function g<T>(x: T, p: () => { readonly w: number }): number { return p().w; } console.log(g(1, () => @));",
        "console.log(new Two(1, @));",
        "function g<K extends string>(p: Record<K, R>, k: K): number { return p[k].w; } console.log(g({ a: @ }, \"a\"));",
        "function g<K extends string>(p: Record<K, R[]>, k: K): number { return p[k].length; } console.log(g({ a: [@] }, \"a\"));",
        "function g<K extends string>(p: Record<K, () => R>, k: K): number { return p[k]().w; } console.log(g({ a: () => @ }, \"a\"));",
        "function g<K extends \"v\" | \"w\">(p: Record<K, number>, k: K): number { return p[k]; } console.log(g(@, \"w\"));",
        "console.log(new Two(1, { w: 1 }).read(@));",
    ] {
        for value in ["m[0] ?? ro(o)", "m[0] || ro(o)"] {
            let body = format!("const m: P[] = []; {}", call.replace('@', value));
            refused(&[(body.as_str(), "ro(o)")]);
        }
    }
    // In a literal of no other type, the type of the value beside it.
    for body in [
        "const m: P[] = []; console.log([m[0] ?? ro(o)][0]!.w);",
        "const m: P[] = []; const h = { a: m[0] ?? ro(o) }; console.log(h.a.w);",
        "const m: P[] = []; function g(ps: R[]): void { console.log(ps); } g([...[m[0] ?? ro(o)]]);",
    ] {
        refused(&[(body, "ro(o)")]);
    }
    accepted(&[
        "const m: P[] = []; const h = { a: m[0] ?? part(o, {}) }; console.log(h.a.v);",
        "function g<T>(...p: T[]): number { return p.length; } const m: P[] = []; console.log(g(m[0] ?? part(o, {}), m[0] ?? part(o, {})));",
        "function g<T>(a: number, ...p: T[]): number { return p.length; } const m: P[] = []; console.log(g(...([1] as const), m[0] ?? part(o, {})));",
        "const k = \"a\"; function g<T>(p: { a: T }): T { return p.a; } const m: P[] = []; console.log(g({ [k]: m[0] ?? part(o, {}) }).v);",
        "function g<T>(p: { a: T }): T { return p.a; } const m: P[] = []; console.log(g({ a: m[0] ?? ro(o) }).v);",
        "function g<T>(p: [number, T]): T { return p[1]; } const m: P[] = []; console.log(g([1, m[0] ?? ro(o)]).v);",
        "function g<K extends string, V>(p: Record<K, V>, k: K): V { return p[k]; } const m: P[] = []; console.log(g({ a: m[0] ?? ro(o) }, \"a\").v);",
        "function g<T>(p: () => T): T { return p(); } const m: P[] = []; console.log(g(() => m[0] ?? ro(o)).v);",
        "function g<T>(p: T | { readonly v: number }): void { console.log(p); } const m: P[] = []; g(m[0] ?? ro(o));",
    ]);
}

/// That the program `source` has `found` errors, within a bound.
fn within_a_bound(source: &str, found: usize) {
    let started = Instant::now();
    let (ours, _) = errors(source);
    assert_eq!(ours.len(), found, "{:?}", ours.first());
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn long_chains_of_calls_and_values_are_followed_within_a_time_bound() {
    // Functions that call each other twice, each `const` of the one before,
    // and each class a method of the name of those above.
    let mut source = String::from(DECLARED);
    source.push_str("function g0<T>(x: T): Readonly<T> { return x; }\n");
    for at in 1..250 {
        let before = at - 1;
        writeln!(
            source,
            "function g{at}<T>(x: T): Readonly<T> {{ return [1].length > 0 ? g{before}(x) : ro(g{before}(x) as T); }}"
        )
        .unwrap();
    }
    source.push_str("class C0 { m(): Readonly<W> { return ro(new W()); } }\n");
    for at in 1..250 {
        writeln!(
            source,
            "class C{at} extends C{} {{ override m(): Readonly<W> {{ return ro(new W()); }} n{at}(): Readonly<W> {{ return this.m(); }} }}",
            at - 1
        )
        .unwrap();
    }
    source.push_str("function f(o: W, plain: Readonly<W>): void {\n  const r0 = pick(o, plain);\n");
    for at in 1..250 {
        writeln!(
            source,
            "  const r{at} = part(r{}, {{}}); console.log(g{at}(plain).w, r{at}.w, new C{at}().n{at}().w);",
            at - 1
        )
        .unwrap();
    }
    source.push_str("}\n");
    // (The last class has none below it, and its method is the first's.)
    within_a_bound(&source, 1);
}

#[test]
fn a_union_of_many_classes_is_followed_within_a_time_bound() {
    // A value of more types than are followed, and of as many as are, given
    // to functions that each call the one before twice.
    for (count, found) in [(300, 0), (60, 100)] {
        let mut source = String::from(
            "const flag = [1].length > 0;\nfunction part<T>(x: T, p: Partial<T>): Readonly<T> { return x; }\nfunction f0<T>(x: T): Readonly<T> { return part(x, {}); }\n",
        );
        let mut union = String::from("type U = never");
        for at in 0..count {
            writeln!(
                source,
                "class C{at} {{ k{at} = 1; v = 1; set w(n: number) {{ this.v = n; }} }}"
            )
            .unwrap();
            write!(union, " | C{at}").unwrap();
        }
        for at in 1..6 {
            let before = at - 1;
            writeln!(
                source,
                "function f{at}<T>(x: T, p: Partial<T> = {{}}): Readonly<T> {{ return flag ? f{before}(x) : f{before}(x); }}"
            )
            .unwrap();
        }
        writeln!(source, "{union};\nfunction g(u: U): void {{").unwrap();
        for _ in 0..100 {
            source.push_str("  console.log(f2(u, {}).w, f5(u, {}).v);\n");
        }
        source.push_str("}\n");
        within_a_bound(&source, found);
    }
}

#[test]
fn a_deep_nest_of_functions_and_objects_is_followed_within_a_time_bound() {
    let depth = 60;
    let mut opens = String::new();
    let mut closes = String::new();
    for at in 0..depth {
        write!(opens, "const a{at} = (): Readonly<W> => {{ ").unwrap();
        let inner = depth - 1 - at;
        write!(closes, "return ro(o); }}; console.log(a{inner}().v);").unwrap();
    }
    let held = "{ a: ".repeat(depth) + "ro(o)" + &" }".repeat(depth);
    let read = ".a".repeat(depth);
    let casts = " h as R;".repeat(200);
    within_a_bound(
        &program(&format!(
            "{opens} {closes} const h = {held}; console.log(h{read}.w); const k: unknown = h; {}",
            casts.replace('h', "k")
        )),
        0,
    );
}

#[test]
fn a_view_deep_in_a_literal_of_a_recursive_type_is_asked_within_a_time_bound() {
    // Each member of the union holds the union again: what is stated at each
    // depth is asked once.
    let depth = 40;
    let value = "{ x: 1, a: ".repeat(depth) + "m[0] ?? ro(o)" + &" }".repeat(depth);
    within_a_bound(
        &program(&format!(
            "type J<T> = {{ x: 1; y?: T; a: J<T> | P }} | {{ x: 1 | 2; z?: T; a: J<T> | P }} | {{ x: 1 | 3; a: J<T> | P }};
             function g<T>(p: J<T>): void {{ console.log(p.x); }} const m: P[] = []; g({value});"
        )),
        1,
    );
}
