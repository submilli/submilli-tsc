//! The relations and the narrowing of a guard (PRF-112, D-1448): in
//! `submilli` mode a type parameter that a signature's guards alone give is
//! held to its constraint by TypeScript's relation (row
//! `guard-constraint-variance`, O-434), a name a test narrowed is related by
//! the type it had before (`narrowed-reference-own-type`, O-435), a guard's
//! `true` leaves each member of a union that may be of its type
//! (`guard-drops-member`, O-437), and `{}`, which may hold a primitive, is
//! not of a type of index signatures (`routed-primitive-view`, O-597). The
//! guards a body is proved by are `predicate_proofs.rs`'s.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::time_limits::time_limit;
use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

/// The product's structured diagnostics of `source` and the pin's of the
/// same program.
fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    (ours, pin)
}

/// A diagnostic as the tests read it: its code, the text it spans, its
/// row.
type Seen = (String, String, Option<&'static str>);

fn seen(source: &str, diagnostics: &[Diagnostic]) -> Vec<Seen> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.rule,
            )
        })
        .collect()
}

/// Asserts that `source` has no diagnostic in `pin` mode and the one error
/// `code` at `at`, of the row `row`, in `submilli` mode.
fn rejected(source: &str, code: &str, at: &str, row: Option<&'static str>) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(
        seen(source, &ours),
        [(code.to_string(), at.to_string(), row)],
        "{source}\n{ours:#?}"
    );
}

/// Asserts that `source` has no diagnostic in either mode.
fn accepted(source: &str) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), [], "{source}\n{ours:#?}");
}

// ---------------------------------------------------------------------
// guard-constraint-variance (O-434)
// ---------------------------------------------------------------------

/// An `Item`, a guard of a part of it, and functions a guard is given to.
const ITEMS: &str = "interface Item { v: number | null; tag: string }
interface Full { v: number; tag: string }
function isFull(i: Item): i is Full { return i.v !== null; }
function only<S extends Item>(xs: Item[], p: (x: Item) => x is S): S[] { const out: S[] = []; for (const x of xs) { if (p(x)) { out.push(x); } } return out; }
function put<S extends Item>(p: (x: Item) => x is S, s: S): void { const i: Item = s; i.v = null; }
function many<S extends Item>(ss: S[], p: (x: Item) => x is S): void { for (const s of ss) { const i: Item = s; i.v = null; } }
const items: Item[] = [{ v: 1, tag: \"a\" }];
const full: Full = { v: 1, tag: \"b\" };
";

#[test]
fn a_type_parameter_that_guards_alone_give_is_held_to_typescripts_relation() {
    for body in [
        // The prelude's methods, and a function of the program's.
        "export const a: Full[] = items.filter(isFull);",
        "export const a: Full | undefined = items.find(isFull);",
        "export const a = items.every(isFull);",
        "export const a: Full[] = only(items, isFull);",
        "export const a: Full[] = only<Full>(items, isFull);",
        "export const a = items.filter((i): i is Full => i.v !== null).map((f) => f.v.toFixed(1));",
        // The guard is optional, or one of two.
        "function maybe<S extends Item>(p?: (x: Item) => x is S): S[] { return []; }\nexport const a: Full[] = maybe(isFull);",
        "function two<S extends Item>(p: (x: Item) => x is S, q: (x: Item) => x is S): S[] { return []; }\nexport const a: Full[] = two(isFull, isFull);",
        // What it gives back holds the values: an object, a map, a function, a
        // class's instance, a recursive type.
        "function part<T, S extends T>(xs: T[], p: (x: T) => x is S): { yes: S[]; no: Exclude<T, S>[] } { return { yes: [], no: [] }; }\nexport const a: Full[] = part(items, isFull).yes;",
        "function by<S extends Item>(p: (x: Item) => x is S): Map<string, S> { return new Map(); }\nexport const a: Map<string, Full> = by(isFull);",
        "function all<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => readonly S[] { return (xs) => xs.filter(p); }\nexport const a: readonly Full[] = all(isFull)(items);",
        "class F<S extends Item> { private readonly kept: readonly S[]; constructor(xs: Item[], private readonly p: (x: Item) => x is S) { this.kept = xs.filter(p); } has(x: Item): boolean { return this.p(x); } first(): S | null { return this.kept[0] ?? null; } all(): readonly S[] { return this.kept; } }\nexport const a: Full | null = new F(items, isFull).first();",
        "function uniq<S extends Item>(xs: Item[], p: (x: Item) => x is S): Iterable<S> { return new Set(xs.filter(p)); }\nexport const a: Full[] = [...uniq(items, isFull)];",
        // An alias of the prelude's, whose type is no reference.
        "function by<S extends Item>(p: (x: Item) => x is S): Record<string, S> { return {}; }\nexport const a: Record<string, Full> = by(isFull);\nexport const b: Record<string, Full> = by<Full>(isFull);",
        "function by<S extends Item>(p: (x: Item) => x is S): Record<string, S[]> | null { return null; }\nexport const a: Record<string, Full[]> | null = by(isFull);",
        "function by<S extends Item>(p: (x: Item) => x is S): Record<\"a\" | \"b\", S | null> { return { a: null, b: null }; }\nexport const a: Full | null = by(isFull).a;",
        "function by<S extends Item>(p: (x: Item) => x is S): Required<{ a?: S }> | Pick<{ a: S; b: number }, \"a\"> | null { return null; }\nexport const a = by(isFull);",
        "function by<S extends Item>(p: (x: Item) => x is S): IteratorResult<S> | null { return null; }\nexport const a = by(isFull);",
        "interface Tree<T> { value: T; kids: Tree<T>[] }\nfunction one<S extends Item>(p: (x: Item) => x is S): Tree<S> | null { return null; }\nexport const a: Tree<Full> | null = one(isFull);",
        // The guard takes a `null` too.
        "function some<S extends Item>(p: (x: Item | null) => x is S): S[] { return []; }\nexport const a: Full[] = some((i): i is Full => i !== null && i.v !== null);",
    ] {
        accepted(&format!("{ITEMS}{body}\n"));
    }
}

/// The guard's own error, by the row `row`, that a type parameter which it
/// gives is no type of the constraint.
fn held_to(source: &str, row: &str) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert!(
        ours.iter()
            .any(|d| d.code.to_string() == "TS2345" && d.rule == Some(row)),
        "{source}\n{ours:#?}"
    );
}

#[test]
fn a_guard_given_type_parameter_is_held_where_a_value_no_guard_saw_reaches_it() {
    for body in [
        // What the function gives back takes an `S`: `n.v` is written.
        "function mk<S extends Item>(p: (x: Item) => x is S): (s: S) => void { return (s) => { const i: Item = s; i.v = null; }; }\nmk(isFull)(full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): { put(s: S): void } { return { put(s: S) { const i: Item = s; i.v = null; } }; }\nmk(isFull).put(full);",
        "class F<S extends Item> { constructor(private readonly p: (x: Item) => x is S) {} put(s: S): void { const i: Item = s; i.v = null; } }\nnew F(isFull).put(full);",
        // Or the caller writes one where a function of it reads: in an array,
        // a member, a map, or an array that a function gives.
        "class F<S extends Item> { readonly kept: S[] = []; constructor(private readonly p: (x: Item) => x is S) {} go(): void { for (const s of this.kept) { const i: Item = s; i.v = null; } } }\nnew F(isFull).kept.push(full);",
        // In a private one, by the class's own static method.
        "class F<S extends Item> { private readonly kept: S[] = []; constructor(private readonly p: (x: Item) => x is S) {} static run(f: Full): void { const c = new F(isFull); c.kept.push(f); c.go(); } go(): void { for (const s of this.kept) { const i: Item = s; i.v = null; } } }\nF.run(full);",
        "class F<S extends Item> { #last: S | null = null; constructor(private readonly p: (x: Item) => x is S) {} static set(c: F<Full>, f: Full): void { c.#last = f; } go(): void { const i: Item | null = this.#last; if (i !== null) { i.v = null; } } }\nF.set(new F(isFull), full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): { out: S[]; go(): void } { const out: S[] = []; return { out, go() { for (const s of out) { const i: Item = s; i.v = null; } } }; }\nmk(isFull).out.push(full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): { cur: S | null; inner: { go(): void } } { const r: { cur: S | null; inner: { go(): void } } = { cur: null, inner: { go() { const i: Item | null = r.cur; if (i !== null) { i.v = null; } } } }; return r; }\nmk(isFull).cur = full;",
        "function mk<S extends Item>(p: (x: Item) => x is S): { m: Map<string, S>; go: () => void } { const m = new Map<string, S>(); return { m, go: () => { m.forEach((s) => { const i: Item = s; i.v = null; }); } }; }\nmk(isFull).m.set(\"a\", full);",
        "class F<S extends Item> { #kept: S | null = null; constructor(private readonly p: (x: Item) => x is S) {} get last(): Item | null { return this.#kept; } set last(s: S | null) { this.#kept = s; } first(): S | null { return this.#kept; } }\nnew F(isFull).last = full;",
        "function mk<S extends Item>(p: (x: Item) => x is S): { [k: string]: S | (() => void) } { const r: { [k: string]: S | (() => void) } = {}; r.go = () => { const s = r.a; if (typeof s === \"object\") { const i: Item = s; i.v = null; } }; return r; }\nmk(isFull).a = full;",
        "function mk<S extends Item>(p: (x: Item) => x is S): () => S[] { const kept: S[] = []; return () => { for (const s of kept) { const i: Item = s; i.v = null; } return kept; }; }\nmk(isFull)().push(full);",
    ] {
        held_to(&format!("{ITEMS}{body}\n"), "writable-member-invariance");
    }
    // The value the guard is asked of is no `Item`, and a guard that says it of
    // a member (the guard's `false` is compared too, whose row is named).
    for body in [
        "function ub<S extends Item>(x: unknown, p: (x: unknown) => x is S): void { if (p(x)) { const i: Item = x; i.v = null; } }\nexport const f = (g: (x: unknown) => x is Full): void => ub(full, g);",
        "function ub<S extends Item>(x: { b: Item }, p: (x: { b: Item }) => x is { b: S }): void {}\nexport const f = (b: { b: Item }, g: (x: { b: Item }) => x is { b: Full }): void => ub(b, g);",
    ] {
        held_to(&format!("{ITEMS}{body}\n"), "guard-false-branch");
    }
}

#[test]
fn a_guard_given_type_parameter_is_held_to_every_other_row() {
    for (source, row) in [
        (
            "function use<S extends object>(x: unknown, p: (x: unknown) => x is S): object | null { return p(x) ? x : null; }\nexport const o = use(5, (x): x is {} => x !== null && x !== undefined);\n",
            "empty-object-type",
        ),
        (
            "class A { n = 1; }\nclass C { n = 2; }\nfunction use<S extends A>(x: A, p: (x: A) => x is S): A | null { return p(x) ? x : null; }\nexport const f = (g: (x: A) => x is C): A | null => use(new A(), g);\n",
            "guard-false-branch",
        ),
        (
            "interface W { b: string; a?: number }\nexport const f = (ws: W[], g: (x: W) => x is { b: string }): W[] => ws.filter(g);\n",
            "optional-member-width",
        ),
        (
            "interface W { v: number | null; m: Record<string, number | null> }\nexport const f = (ws: W[], g: (x: W) => x is { v: number; m: Record<string, number> }): number => ws.filter(g).length;\n",
            "guard-false-branch",
        ),
        (
            "export const f = (rs: Record<string, unknown>[], g: (x: Record<string, unknown>) => x is {}): Record<string, unknown>[] => rs.filter(g);\n",
            "routed-primitive-view",
        ),
    ] {
        held_to(source, row);
    }
}

/// What the caller may write is no place of the function's own code where the body
/// makes it at each call and keeps it nowhere (I-1829).
#[test]
fn a_place_that_a_function_makes_at_each_call_takes_a_guard_given_type_parameter() {
    for body in [
        // A new array of the prelude's, on each way out, and one by a loop.
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => xs.filter(p); }\nexport const a: Full[] = only2(isFull)(items);\nexport const b: Full[] = only2<Full>(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { if (xs.length === 0) { return []; } return xs.length > 9 ? [...xs.filter(p)] : xs.filter(p).slice(1).reverse(); }; }\nexport const a = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out: S[] = []; for (const x of xs) { if (p(x)) { out.push(x); } } return out; }; }\nexport const a = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out: S[] = []; xs.forEach((x) => { if (p(x)) { out.push(x); } }); out.sort((a, b) => a.tag < b.tag ? 1 : -1); return out; }; }\nexport const a = only2(isFull)(items);",
        // In a literal, by a method, and by a function of a name.
        "function part<S extends Item>(p: (x: Item) => x is S): { run(xs: Item[]): { yes: S[]; no: Item[] } } { return { run(xs) { const yes: S[] = []; const no: Item[] = []; for (const x of xs) { if (p(x)) { yes.push(x); } else { no.push(x); } } return { yes, no }; } }; }\nexport const a: Full[] = part(isFull).run(items).yes;",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { function run(xs: Item[]): S[] { return xs.filter(p); } return run; }\nexport const a = only2(isFull)(items);",
        "function by<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => Map<string, S> { return (xs) => { const out = new Map<string, S>(); for (const x of xs) { if (p(x)) { out.set(x.tag, x); } } return out; }; }\nexport const a = by(isFull)(items).size;",
        "function rows<S extends Item>(p: (x: Item) => x is S): (xs: Item[][]) => S[][] { return (xs) => xs.map((ys) => ys.filter(p)); }\nexport const a = rows(isFull)([items]);",
        // Beside a function that does not have the place.
        "function mk<S extends Item>(p: (x: Item) => x is S): { out: S[]; go(): void } { return { out: [], go() {} }; }\nmk(isFull).out.push(full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): { cur: S | null; inner: { go(): void } } { return { cur: null, inner: { go() {} } }; }\nmk(isFull).cur = full;",
        "function mk<S extends Item>(p: (x: Item) => x is S): { m: Map<string, S>; go: () => void } { return { m: new Map(), go: () => {} }; }\nmk(isFull).m.set(\"a\", full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): { [k: string]: S | (() => void) } { return {}; }\nmk(isFull).a = full;",
        // A member that is a function and no method.
        "function first<S extends Item>(xs: Item[], p: (x: Item) => x is S): { first: () => S | null } { return { first: () => xs.find(p) ?? null }; }\nexport const a: Full | null = first(items, isFull).first();",
        // By a second name, and within another value.
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const o = xs.filter(p); const q = o; return q; }; }\nexport const a: Full[] = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const o: S[] = []; const q = o; for (const x of xs) { if (p(x)) { q.push(x); } } return xs.length > 1 ? o : q; }; }\nexport const a: Full[] = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const o = xs.filter(p); let q = o; if (q.length > 1) { return q; } return [...o]; }; }\nexport const a: Full[] = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => { all: S[] } { return (xs) => { const kept: S[] = []; for (const x of xs) { if (p(x)) { kept.push(x); } } const res = { all: kept }; return res; }; }\nexport const a: Full[] = only2(isFull)(items).all;",
        "class F<S extends Item> { constructor(private readonly p: (x: Item) => x is S) {} all(xs: Item[]): S[] { const o = xs.filter(this.p); const q = o; return q; } }\nexport const a: Full[] = new F(isFull).all(items);",
        // A class's method, and a private field that it reads of `this`.
        "class F<S extends Item> { constructor(private readonly p: (x: Item) => x is S) {} all(xs: Item[]): S[] { return xs.filter(this.p); } }\nexport const a: Full[] = new F(isFull).all(items);",
        "class F<S extends Item> { private readonly kept: S[] = []; constructor(xs: Item[], p: (x: Item) => x is S) { for (const x of xs) { if (p(x)) { this.kept.push(x); } } } count(): number { return this.kept.length; } first(): S | null { return this.kept[0] ?? null; } copy(): S[] { return [...this.kept]; } all(): readonly S[] { return this.kept; } }\nexport const a: Full | null = new F(items, isFull).first();",
        "class F<S extends Item> { #kept: S[]; constructor(xs: Item[], p: (x: Item) => x is S) { this.#kept = xs.filter(p); } get size(): number { return this.#kept.length; } copy(): S[] { return this.#kept.slice(); } }\nexport const a: Full[] = new F(items, isFull).copy();",
    ] {
        accepted(&format!("{ITEMS}{body}\n"));
    }
}

#[test]
fn a_place_that_other_code_keeps_takes_no_guard_given_type_parameter() {
    let kept = "class F<S extends Item> { private readonly kept: S[]; constructor(xs: Item[], p: (x: Item) => x is S) { this.kept = xs.filter(p); } go(): void { for (const s of this.kept) { const i: Item = s; i.v = null; } }";
    for body in [
        // An array of the function around, one that a closure reads, and one
        // that a variable of the module's holds.
        "function mk<S extends Item>(xs: Item[], p: (x: Item) => x is S): () => S[] { const kept = xs.filter(p); return () => kept; }\nmk(items, isFull)().push(full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => { all: S[]; go: () => void } { return (xs) => { const all = xs.filter(p); return { all, go: () => { for (const s of all) { const i: Item = s; i.v = null; } } }; }; }\nmk(isFull)(items).all.push(full);",
        "let kept: readonly Item[] = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); kept = out; return out; }; }\nmk(isFull)(items).push(full);\nfor (const i of kept) { i.v = null; }",
        "const kept: (readonly Item[])[] = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); kept.push(out); return out; }; }\nmk(isFull)(items).push(full);",
        // By a second name, within another value, and by the elements of an array
        // seen as another.
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => { all: S[]; go: () => void } { return (xs) => { const all = xs.filter(p); const q = all; return { all, go: () => { for (const s of q) { const i: Item = s; i.v = null; } } }; }; }\nmk(isFull)(items).all.push(full);",
        "let kept: readonly Item[] = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); const q: readonly S[] = out; kept = q; return out; }; }\nmk(isFull)(items).push(full);",
        "const kept: { readonly all: readonly Item[] }[] = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); const r = { all: out }; kept.push(r); return out; }; }\nmk(isFull)(items).push(full);",
        "let kept: unknown = null;\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[][] { return (xs) => { const out: unknown[] = [xs.filter(p)]; kept = out[0]; return out as S[][]; }; }\nmk(isFull)(items)[0]?.push(full);",
        "const kept: unknown = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[][] { return (xs) => { const out: unknown[] = []; out.push(kept); return out as S[][]; }; }\nmk(isFull)(items)[0]?.push(full);",
        // By a callback's third parameter, and by one that runs later.
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); let all: readonly Item[] = []; out.forEach((_x, _i, own) => { all = own; }); return all.length > 0 ? out : out; }; }\nmk(isFull)(items).push(full);",
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const out = xs.filter(p); const go = (): void => { for (const s of out) { const i: Item = s; i.v = null; } }; go(); return out; }; }\nmk(isFull)(items).push(full);",
        // A cast tells nothing of what it is of.
        "function mk<S extends Item>(xs: Item[], p: (x: Item) => x is S): () => S[] { return () => xs as S[]; }\nmk(items, isFull)().push(full);",
        "function mk<S extends Item>(xs: Item[], p: (x: Item) => x is S): () => { all: S[] } { return () => ({ all: xs } as { all: S[] }); }\nmk(items, isFull)().all.push(full);",
        // Another function may stand where the type is this one's.
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => xs.filter(p); }\nexport const f = (g: typeof mk): void => { g(isFull)(items).push(full); };",
        "declare function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[];\nmk(isFull)(items).push(full);",
        // A literal whose method holds it by its `this`.
        "function mk<S extends Item>(p: (x: Item) => x is S): { all: S[]; go(): void } { const all: S[] = []; return { all, go() { for (const s of all) { const i: Item = s; i.v = null; } } }; }\nmk(isFull).all.push(full);",
    ] {
        held_to(&format!("{ITEMS}{body}\n"), "writable-member-invariance");
    }
    for rest in [
        // A field that the class gives, that it writes of another instance, and
        // that the program reads by its name in brackets.
        " all(): S[] { return this.kept; } }\nnew F(items, isFull).all().push(full);",
        " static add(c: F<Item>, s: Item): void { c.kept.push(s); } }\nnew F(items, isFull).go();",
        " static add(c: F<Item>, s: Item): void { const { kept } = c; kept.push(s); } }\nnew F(items, isFull).go();",
        " }\nconst c = new F(items, isFull);\nc[\"kept\"].push(full);\nc.go();",
        // A class over another, whose text this is not.
        " }\nclass G<S extends Item> extends F<S> { n = 1; }\nnew G(items, isFull).go();",
    ] {
        held_to(
            &format!("{ITEMS}{kept}{rest}\n"),
            "writable-member-invariance",
        );
    }
}

/// An iterator reads the array or the map as it is asked: one that is used up
/// where it is made keeps nothing. (The oracle's `pin` library iterates none.)
#[test]
fn an_iterator_that_is_kept_reads_what_the_caller_adds() {
    let ours = |body: &str| both(&format!("{ITEMS}{body}\n")).0;
    for body in [
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const m = new Map<string, S>(); for (const x of xs) { if (p(x)) { m.set(x.tag, x); } } const out: S[] = []; for (const s of m.values()) { out.push(s); } for (const [k, s] of (m.entries())) { if (k !== \"\") { out.push(s); } } return out; }; }\nexport const a: Full[] = only2(isFull)(items);",
        "function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] { return (xs) => { const o = xs.filter(p); return [...o.values()]; }; }\nexport const a: Full[] = only2(isFull)(items);",
    ] {
        assert_eq!(ours(body), [], "{body}");
    }
    for body in [
        "function mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => { all: Map<string, S>; go: () => void } { return (xs) => { const out = new Map<string, S>(); const it = out.values(); return { all: out, go: () => { for (const s of it) { const i: Item = s; i.v = null; } } }; }; }\nconst m = mk(isFull)(items);\nm.all.set(\"b\", full);\nm.go();",
        "const its: IterableIterator<Item>[] = [];\nfunction mk<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => Map<string, S> { return (xs) => { const m = new Map<string, S>(); its.push(m.values()); return m; }; }\nmk(isFull)(items).set(\"b\", full);\nfor (const it of its) { for (const i of it) { i.v = null; } }",
    ] {
        let found = ours(body);
        assert!(
            found
                .iter()
                .any(|d| d.code.to_string() == "TS2345"
                    && d.rule == Some("writable-member-invariance")),
            "{body}\n{found:#?}"
        );
    }
}

/// A private field that a number or a string names is read in brackets.
#[test]
fn a_private_field_that_is_named_by_no_identifier_is_other_code_s() {
    for (field, read) in [
        ("private readonly 1: S[]", "[1]"),
        ("private readonly \"1\": S[]", "[1]"),
        ("private readonly \"a b\": S[]", "[\"a b\"]"),
    ] {
        let source = format!(
            "{ITEMS}class F<S extends Item> {{ {field}; constructor(xs: Item[], p: (x: Item) => x is S) {{ this{read} = xs.filter(p); }} go(): void {{ for (const s of this{read}) {{ const i: Item = s; i.v = null; }} }} }}\nconst c = new F(items, isFull);\nc{read}.push(full);\nc.go();\n"
        );
        held_to(&source, "writable-member-invariance");
    }
    // One of an identifier too, by a key whose type is its name.
    for (key, is_read) in [
        ("`ke${part}` as const", true),
        ("which", true),
        ("Names.Kept", true),
        ("`go${\"\"}` as const", false),
    ] {
        let read = if is_read { ".push(full)" } else { "()" };
        let source = format!(
            "{ITEMS}const part = \"pt\";\nenum Names {{ Kept = `ke${{\"pt\"}}` }}\nfunction key<K extends string>(k: K): K {{ return k; }}\nconst which = key(`ke${{part}}`);\nclass F<S extends Item> {{ private readonly kept: S[]; constructor(xs: Item[], p: (x: Item) => x is S) {{ this.kept = xs.filter(p); }} go(): void {{ for (const s of this.kept) {{ const i: Item = s; i.v = null; }} }} }}\nconst c = new F(items, isFull);\nc[{key}]{read};\nc.go();\n"
        );
        if is_read {
            held_to(&source, "writable-member-invariance");
        } else {
            accepted(&source);
        }
    }
}

/// What a signature returns may be what is being inferred where its call is
/// checked: it is read once nothing is (D-907).
#[test]
fn what_a_signature_gives_back_is_read_after_the_inference() {
    for body in [
        "function pick<S extends Item>(p: (x: Item) => x is S) { return { size: 1, found: null as S | null, again() { return first; } }; }\nexport const first = pick<Item>((x): x is Item => true).size;",
        "function pick<S extends Item>(p: (x: Item) => x is S) { return { size: 1, found(): S | null { return null; }, again() { return first; } }; }\nexport const first = pick(isFull).size;",
        "class Picker<S extends Item> { count = 0; constructor(private readonly p: (x: Item) => x is S) {} total() { return started.count + this.count; } }\nexport const started = new Picker<Item>((x): x is Item => true);",
        "class F<S extends Item> { n = 1; constructor(private readonly p: (x: Item) => x is S) {} twice() { return n * 2; } }\nexport const n = new F(isFull).n;",
    ] {
        accepted(&format!("{ITEMS}{body}\n"));
    }
}

#[test]
fn a_type_parameter_that_a_value_gives_is_held_to_the_profiles_relation() {
    let source = |body: &str| format!("{ITEMS}{body}\n");
    // (`full` is then an `Item` whose `v` is written.)
    let (ours, pin) = both(&source("put(isFull, full);"));
    assert_eq!(pin.len(), 0);
    assert!(!ours.is_empty());
    let (ours, pin) = both(&source(
        "many([full], isFull);\nexport const all: Full[] = [full];\nmany(all, isFull);",
    ));
    assert_eq!(pin.len(), 0);
    assert!(!ours.is_empty());
    // One that another type parameter's constraint names.
    let (ours, pin) = both(&source(
        "function held<S extends Item, B extends { s: S }>(p: (x: Item) => x is S, b: B): void { const i: Item = b.s; i.v = null; }\nexport const box: { s: Full } = { s: full };\nheld(isFull, box);",
    ));
    assert_eq!(pin.len(), 0);
    assert!(!ours.is_empty());
}

// ---------------------------------------------------------------------
// narrowed-reference-own-type (O-435)
// ---------------------------------------------------------------------

/// Rows whose cells may be `null`, and what reads them.
const ROWS: &str = "type Cell = string | null;
function show(row: Cell[]): string { row.push(null); return row.join(); }
function isFull(row: Cell[]): row is string[] { return row.every((c) => c !== null); }
";

#[test]
fn a_narrowed_name_is_related_by_the_type_it_had_before_the_test() {
    for body in [
        // An argument, a `const` of the first type, a return, a member of a
        // literal, an element pushed, an assignment.
        "export function f(row: Cell[]): string { if (row.every((c) => c !== null)) { return show(row); } return \"\"; }",
        "export function f(row: Cell[]): string { if (!isFull(row)) { return \"\"; } return show(row); }",
        "export function f(row: Cell[]): void { if (isFull(row)) { const all: Cell[] = row; all.push(null); } }",
        "export function f(row: Cell[]): Cell[] { if (isFull(row)) { return row; } return []; }",
        "export function f(row: Cell[]): { cells: Cell[] } | null { return isFull(row) ? { cells: row } : null; }",
        "export function f(rows: Cell[][], row: Cell[]): void { if (isFull(row)) { rows.push(row); rows.push([...row]); } }",
        "export function f(row: Cell[]): void { let last: Cell[] = []; if (isFull(row)) { last = row; } last.push(null); }",
        // A path, and a method's receiver's.
        "export function f(t: { readonly row: Cell[] }): string { if (isFull(t.row)) { return show(t.row); } return \"\"; }",
        // With a `!` that asserts nothing, and a `satisfies`.
        "export function f(row: Cell[]): string { if (isFull(row)) { return show(row!); } return \"\"; }",
        "export function f(t: { readonly row: Cell[] }): string { if (isFull(t.row)) { return show(t.row!) + show((t.row)!) + show(t.row satisfies Cell[]); } return \"\"; }",
        // One that may be absent keeps the test of that.
        "export function f(row: Cell[] | null): string { if (row !== null && isFull(row)) { return show(row); } return \"\"; }",
        "export function f(row?: Cell[]): string { if (row && row.every((c) => c !== null)) { return show(row); } return \"\"; }",
        // Past two tests, and an assertion.
        "function full(row: Cell[]): asserts row is string[] { if (!row.every((c) => c !== null)) { throw new Error(\"null\"); } }\nexport function f(row: Cell[]): string { full(row); return show(row); }",
        // The narrowed type is still what is read.
        "export function f(row: Cell[]): number { if (isFull(row)) { show(row); return row[0].length; } return 0; }",
        // The repair of a function that returns it.
        "function run(get: () => Cell[]): void { get().push(null); }\nexport function f(row: Cell[]): void { if (isFull(row)) { run((): Cell[] => row); } }",
    ] {
        accepted(&format!("{ROWS}{body}\n"));
    }
}

/// A narrowed name beside what is made there is of its narrowed type too: a
/// place takes the value that takes it by either (O-435; D-1337).
#[test]
fn a_narrowed_name_beside_a_value_made_there_is_of_both_its_types() {
    for body in [
        // Of the narrowed type, beside a list a call makes for a wider place.
        "export function f(row: Cell[]): unknown { if (isFull(row)) { const x: { list: Cell[]; b: string[] } = { list: mk(), b: row }; return x; } return 0; }",
        "export function f(row: Cell[]): [Cell[], string[]] | null { return isFull(row) ? [mk(), row] : null; }",
        "interface A { v: number | null }\ninterface B { v: number }\nfunction isB(a: A): a is B { return a.v !== null; }\nexport function f(a: A): { l: Cell[]; b: B } | null { return isB(a) ? { l: mk(), b: a } : null; }",
        "function take(x: { list: Cell[]; b: string[] }): void { x.list.push(null); }\nexport function f(row: Cell[]): void { if (isFull(row)) { take({ list: mk(), b: row }); } }",
        "export function f(row: Cell[]): { list: Cell[]; b: string[] }[] { return isFull(row) ? [\"a\"].map((k) => ({ list: mk(), b: row })) : []; }",
        // Of the one before the test.
        "export function f(row: Cell[]): { list: Cell[]; b: Cell[] } | null { return isFull(row) ? { list: mk(), b: row } : null; }",
        "export function f(row: Cell[]): { list: Cell[]; b: Cell[] }[] { return isFull(row) ? [\"a\"].map((k) => ({ list: mk(), b: row })) : []; }",
        "function run(get: () => { list: Cell[]; b: Cell[] }): void { get().b.push(null); }\nexport function f(row: Cell[]): void { if (isFull(row)) { const all: string[] = row; run(() => ({ list: mk(), b: row })); } }",
    ] {
        accepted(&format!(
            "{ROWS}function mk(): string[] {{ return [\"a\"]; }}\n{body}\n"
        ));
    }
}

/// Where a pattern's target takes it, beside a later spread, and at a place of
/// each of its two types (I-1831).
#[test]
fn a_narrowed_name_in_a_pattern_or_beside_a_spread_has_its_first_type_too() {
    for body in [
        "export function f(row: Cell[]): void { let x: Cell[] = []; if (isFull(row)) { [x] = [row]; x.push(null); } }",
        "export function f(row: Cell[]): void { let x: Cell[] = []; if (isFull(row)) { [[x]] = [[row]]; x.push(null); } }",
        "export function f(row: Cell[]): void { let x: Cell[] = []; if (isFull(row)) { ({ cells: x } = { cells: row }); x.push(null); } }",
        "export function f(row: Cell[]): void { let x: Cell[] = []; if (isFull(row)) { for (x of [row, [\"b\"]]) { x.push(null); } } }",
        "export function f(row: Cell[], q: boolean): void { let x: Cell[] = []; if (isFull(row)) { [x = []] = [q ? row : undefined]; x.push(null); } }",
        "export function f(row: Cell[], b: { tag?: string }): { cells: Cell[]; tag?: string } | null { return isFull(row) ? { cells: row, ...b } : null; }",
        "export function f(row: Cell[], q: boolean): { cells: Cell[] } | null { return isFull(row) ? { ...(q ? { cells: row } : { cells: [\"z\"] }) } : null; }",
        // Of both.
        "export function f(row: Cell[]): { a: Cell[]; b: string[]; l: Cell[] } | null { return isFull(row) ? { a: row, b: row, l: mk() } : null; }",
        "export function f(row: Cell[]): [Cell[], string[]] | null { if (isFull(row)) { const p: [Cell[], string[]] = [row, row]; return p; } return null; }",
        "function run(get: () => { a: Cell[]; b: string[] }): void { get().a.push(null); }\nexport function f(row: Cell[]): void { if (isFull(row)) { const all: string[] = row; run(() => ({ a: row, b: row })); } }",
    ] {
        accepted(&format!(
            "{ROWS}function mk(): string[] {{ return [\"a\"]; }}\n{body}\n"
        ));
    }
}

#[test]
fn a_value_of_the_narrowed_type_alone_is_not_of_the_wider() {
    for (body, code, at) in [
        // A new array, a name of the narrowed type.
        (
            "export function f(row: Cell[]): string { const full = row.filter((c) => c !== null); const s: string[] = full; return show(full) + s[0]; }",
            "TS2345",
            "full",
        ),
        (
            "export function f(row: string[]): string { return show(row); }",
            "TS2345",
            "row",
        ),
        // In a pattern, a loop, beside a spread; one beside a narrowed name.
        (
            "export function f(row: string[]): void { let x: Cell[] = []; [x] = [row]; x.push(null); }",
            "TS2322",
            "x",
        ),
        (
            "export function f(row: string[]): void { let x: Cell[] = []; for (x of [row]) { x.push(null); } }",
            "TS2322",
            "x",
        ),
        (
            "export function f(row: Cell[], s: string[]): void { let x: Cell[] = []; if (isFull(row)) { for (x of [row, s]) { x.push(null); } } }",
            "TS2322",
            "x",
        ),
        (
            "export function f(row: string[], b: { tag?: string }): { cells: Cell[]; tag?: string } { return { cells: row, ...b }; }",
            "TS2322",
            "cells",
        ),
        (
            "export function f(row: Cell[], s: string[]): { b: string[]; l: Cell[] } | null { return isFull(row) ? { b: row, l: s } : null; }",
            "TS2322",
            "l",
        ),
        // Another type than the one before the test.
        (
            "function any(xs: unknown[]): void { xs.push(1); }\nexport function f(row: Cell[]): void { if (isFull(row)) { any(row); } }",
            "TS2345",
            "row",
        ),
        (
            "function wide(xs: (Cell | number)[]): void { xs.push(1); }\nexport function f(row: Cell[]): void { if (isFull(row)) { wide(row); } }",
            "TS2345",
            "row",
        ),
    ] {
        rejected(
            &format!("{ROWS}{body}\n"),
            code,
            at,
            Some("array-invariance"),
        );
    }
}

// ---------------------------------------------------------------------
// guard-drops-member (O-437)
// ---------------------------------------------------------------------

#[test]
fn a_guard_s_true_leaves_each_member_that_may_be_of_its_type() {
    let shapes = "type B = { k: \"b\"; y: number | null };
type C = { k: \"c\"; y: number | null };
function hasY(v: { y: number | null }): v is { y: number } { return v.y !== null; }
";
    rejected(
        &format!(
            "{shapes}export function read(v: B | C): \"b\" | \"none\" {{ if (v.k === \"b\" && !hasY(v)) return \"none\"; if (hasY(v)) {{ const k: \"b\" = v.k; return k; }} return \"none\"; }}\n"
        ),
        "TS2322",
        "k",
        None,
    );
    // Both members, each narrowed to the guard's type too.
    accepted(&format!(
        "{shapes}export function read(v: B | C): string {{ if (v.k === \"b\" && !hasY(v)) return \"none\"; if (hasY(v)) {{ const k: \"b\" | \"c\" = v.k; const y: number = v.y; return k + y; }} const c: \"c\" = v.k; return c; }}\n"
    ));
    // And where the guard is `false`, the one that is of its type is gone.
    accepted(
        "type P = { readonly a: number | null; k: 1 };\ntype Q = { readonly a: number; k: 2 };\nfunction num(v: { readonly a: number | null }): v is { readonly a: number } { return v.a !== null; }\nexport function f(v: P | Q): number { if (num(v)) { const k: 1 | 2 = v.k; return k + v.a; } const k: 1 = v.k; return k; }\n",
    );
}

/// A member that is not comparable to the guard's type is left out as TypeScript
/// leaves it (O-437 names the comparable ones; dropped row
/// `guard-drops-incomparable-member`, O-663; I-1828).
#[test]
fn a_guard_s_true_leaves_out_a_member_that_is_not_comparable_to_its_type() {
    for source in [
        "interface An { readonly n: string }\ninterface Dg extends An { readonly w: number }\ntype Af = { k: \"a\"; readonly y: Dg };\ntype U = { k: \"b\"; readonly y: An };\nfunction hasY(v: { readonly y: An }): v is { readonly y: Dg } { return \"w\" in v.y && typeof v.y.w === \"number\"; }\nexport function f(v: Af | U): \"a\" | \"none\" { if (hasY(v)) { const k = v.k; return k; } return \"none\"; }\n",
        "type Ok = { value: number; ms: number };\ntype Err = { error: string };\nfunction hasValue(r: object): r is { value: number } { return \"value\" in r && typeof r.value === \"number\"; }\nexport function f(r: Ok | Err): number { return hasValue(r) ? r.value + r.ms : r.error.length; }\n",
        // At a guard of an index signature, an interface (I-2366).
        "type A = { k: \"a\"; readonly m: Record<string, number> };\ninterface N { n: number }\ntype B = { k: \"b\"; readonly m: N };\nfunction isR(v: { readonly m: object }): v is { readonly m: Record<string, number> } { return Object.values(v.m).every((e) => typeof e === \"number\"); }\nexport function f(v: A | B): \"a\" | \"none\" { if (isR(v)) { const k = v.k; return k; } return \"none\"; }\n",
        // Of a guard's type whose type argument a loop has not told yet.
        "interface None { readonly none: string }\ninterface Some<A> { readonly some: A }\ntype Optional<A> = Some<A> | None;\nconst none: None = { none: \"\" };\nfunction isSome<A>(v: Optional<A>): v is Some<A> { return \"some\" in v; }\nfunction someFrom<A>(some: A): { some: A } { return { some }; }\nexport function f<R>(more: () => boolean, make: () => R): Optional<R> { let r: Optional<R> = none; while (more()) { r = someFrom(isSome(r) ? r.some : make()); } return r; }\n",
    ] {
        accepted(source);
    }
}

#[test]
fn a_guard_s_true_leaves_out_what_is_of_no_value_of_its_type() {
    for source in [
        // A member told apart, a type variable, a class's instance.
        "type A = { k: \"a\"; x: number };\ntype B = { k: \"b\"; x: number };\nfunction isA(v: A | B): v is A { return v.k === \"a\"; }\nexport function f(v: A | B): \"a\" | \"b\" { if (isA(v)) { const k: \"a\" = v.k; return k; } const k: \"b\" = v.k; return k; }\n",
        "export function list<T>(x: T | T[]): T[] { return Array.isArray(x) ? x : [x]; }\n",
        "export function flat<T>(xs: (T | T[])[]): T[] { const out: T[] = []; for (const x of xs) { if (Array.isArray(x)) { out.push(...x); } else { out.push(x); } } return out; }\n",
        "class A { constructor(public x: number) {} a(): void {} }\nclass B { constructor(public x: number | null) {} b(): void {} a(): void {} }\nfunction isA(v: A | B): v is A { return v instanceof A; }\nexport function f(v: A | B): void { if (isA(v)) { const a: A = v; a.a(); } else { v.b(); } }\n",
        "type Json = string | number | boolean | null | Json[] | { [k: string]: Json };\nexport function f(j: Json): number { if (Array.isArray(j)) { const l: Json[] = j; return l.length; } return 0; }\n",
    ] {
        accepted(source);
    }
}

// ---------------------------------------------------------------------
// routed-primitive-view (O-597)
// ---------------------------------------------------------------------

const ROUTED: Option<&str> = Some("routed-primitive-view");

#[test]
fn an_empty_object_type_is_not_of_a_type_of_index_signatures() {
    for (source, code, at) in [
        (
            "const e: {} = 5;\nexport const r: Record<string, unknown> = e;\n",
            "TS2322",
            "r",
        ),
        (
            "const e: {} = 5;\nexport const r: { readonly [k: string]: number } = e;\n",
            "TS2322",
            "r",
        ),
        (
            "const e: {} = 5;\nexport const r: Partial<Record<string, number>> = e;\n",
            "TS2322",
            "r",
        ),
        // What a test leaves of an `unknown`.
        (
            "export function f(v: unknown): Partial<Record<string, number>> { if (!v) { return {}; } return v; }\n",
            "TS2322",
            "return",
        ),
        (
            "function f(r: Record<number, string>): void {}\nexport function g(e: {}): void { f(e); }\n",
            "TS2345",
            "e",
        ),
        // A type parameter whose constraint is empty.
        (
            "export function f<T extends {}>(t: T): Record<string, unknown> { return t; }\n",
            "TS2322",
            "return",
        ),
        // A member of a union, and within an object.
        (
            "export function f(e: {}): Record<string, unknown> | string { return e; }\n",
            "TS2322",
            "return",
        ),
        // A type argument, and the default of a type parameter, as at `object`
        // (O-26).
        (
            "interface Actors<T extends Record<string, unknown>> { readonly all: T }\nexport function f(a: Actors<{}>): void {}\n",
            "TS2344",
            "{}",
        ),
        (
            "export function f<T extends Record<string, unknown> = {}>(t?: T): void {}\n",
            "TS2344",
            "{}",
        ),
        // A variable of a literal's type takes a number too.
        (
            "let e = {};\ne = 5;\nexport const r: Record<string, unknown> = e;\n",
            "TS2322",
            "r",
        ),
    ] {
        rejected(source, code, at, ROUTED);
    }
}

/// An overload that takes an empty object at a type of index signatures is no
/// match where a later one takes the arguments (INT-545, D-2030): the call of
/// `Object.values` and `entries` is of their signature of any object.
#[test]
fn an_overload_that_refuses_an_empty_object_gives_way_to_the_next() {
    for source in [
        "export function f(c: {}): unknown[] { const k = Object.keys(c); return k.length > 0 ? Object.values(c) : []; }\n",
        "export function f(c: {}): [string, unknown][] { return Object.entries(c); }\n",
        "export function f(c: {}): string { return Object.entries(c).map(([k, v]) => k + String(v)).join(); }\n",
        "export function f(c: string[] | {}): unknown[] { return Object.values(c); }\n",
        "export function f<T extends {}>(c: T): unknown[] { return Object.values(c); }\n",
        "interface I { a: string }\nexport function f(c: I, d: object): number { return Object.values(c).length + Object.entries(d).length; }\n",
        // A `const` and a `let`, read once and twice, annotated and not.
        "const c = {};\nexport const n = Object.values(c).length + Object.entries(c).length;\n",
        "const c: {} = 5;\nexport const n = Object.values(c).length;\n",
        "let c = {};\nc = 5;\nexport const n: [string, unknown][] = Object.entries(c);\n",
        "export function f(): unknown[] { const c: {} = { a: 1 }; return Object.values(c); }\n",
        // Beside an object that is written there, which is told as the file ends.
        "export function f(c: {} | null): unknown[] { return Object.values(c ?? {}); }\n",
        "export function f(c?: {}): [string, unknown][] { return Object.entries(c ?? {}); }\n",
        "export function f(c?: {}): unknown[] { return Object.values(c || {}); }\n",
        "export function f(b: boolean, c: {}): unknown[] { return Object.values(b ? c : {}); }\n",
        "export function f(p: { opts?: {} }): string[] { return Object.entries(p.opts ?? {}).map(([k]) => k); }\n",
        "export function f<T>(c: T): unknown[] { return Object.values(c ?? {}); }\n",
        "export function f<T extends object>(c?: T): unknown[] { return Object.values(c ?? {}); }\n",
        "export function f(c: {} | null): unknown[] { return Object.values((c ?? {}) as {}); }\n",
        // Within a relation's own run: a function given to one.
        "export const fs: ((c: {}) => unknown[])[] = [(c) => Object.values(c)];\n",
    ] {
        accepted(source);
    }
    // What the next gives is `unknown`, not what the place asks.
    for (source, at) in [
        (
            "export function f(c: {}): string[] { return Object.values(c); }\n",
            "return",
        ),
        (
            "export function f(c: string[] | {}): string[] { return Object.values(c); }\n",
            "return",
        ),
    ] {
        let (ours, _) = both(source);
        let error = ("TS2322".to_string(), at.to_string(), None);
        assert_eq!(seen(source, &ours), [error], "{source}");
    }
}

/// Where no overload takes the empty object the call has the error of the one
/// TypeScript chose, and so has one whose next overload gives another type, for
/// what the value is is told after the call has its type (I-3836).
#[test]
fn an_empty_object_that_no_overload_takes_is_refused() {
    // (An overload that a program declares is refused beside it, STC0018.)
    let calls = |overloads: &str, call: &str| {
        let source = format!(
            "interface Calls {{ {overloads} }}\nexport function f(g: Calls, c: {{}}, xs: string[]): unknown {{ return {call}; }}\n"
        );
        let (ours, pin) = both(&source);
        assert!(pin.is_empty(), "{source}{pin:#?}");
        let mut seen = seen(&source, &ours);
        seen.retain(|(code, ..)| code != "STC0018");
        seen
    };
    let record = ("TS2345".to_string(), "c".to_string(), ROUTED);
    let array = (
        "TS2345".to_string(),
        "xs".to_string(),
        Some("array-invariance"),
    );
    for (overloads, call, errors) in [
        (
            "(r: Record<string, number>): string; (r: Record<string, string>): string",
            "g(c)",
            vec![record.clone()],
        ),
        (
            "(r: Record<string, number>): string; (r: {}): number",
            "g(c)",
            vec![record],
        ),
        (
            "(r: Record<string, number>): string; (r: {}): string",
            "g(c)",
            Vec::new(),
        ),
        (
            "(r: Record<string, number>): string; (r: Record<string, string>): string; (r: {}): string",
            "g(c)",
            Vec::new(),
        ),
        // Another row's error is no overload passed over.
        (
            "(r: {}, xs: (string | number)[]): string; (r: {}, xs: string): string",
            "g(c, xs)",
            vec![array],
        ),
        // The error is of a member of a literal: of an overload that is asked,
        // and is not the call's, nothing is reported.
        (
            "(r: Record<string, number>, o: { b: {} }): string; (r: {}, o: { b: Record<string, string> }): string; (r: {}, o: { b: {} }): string",
            "g(c, { b: c })",
            Vec::new(),
        ),
        (
            "m(o: { b: Record<string, string> }): string; m(o: { b: {} }): string",
            "g.m({ b: c })",
            Vec::new(),
        ),
        (
            "(r: Record<string, number>, o: { b: {} }): string; (r: {}, o: { b: Record<string, string> }): string",
            "g(c, { b: c })",
            vec![("TS2345".to_string(), "c".to_string(), ROUTED)],
        ),
    ] {
        assert_eq!(calls(overloads, call), errors, "{overloads}");
    }
}

/// A type whose signatures the value lacks is failed by TypeScript's own
/// relation: the error names the row that the union's other member fails by.
#[test]
fn a_type_that_a_value_is_not_of_by_typescript_names_no_row_of_index_signatures() {
    let source = "interface D { d: number }\nexport function f(e: {}): void { const a: { new (): D; [k: string]: unknown } | { a?: number } = e; }\n";
    let (ours, _) = both(source);
    // (A construct signature is refused by the profile beside it.)
    let error = (
        "TS2322".to_string(),
        "a".to_string(),
        Some("optional-member-width"),
    );
    assert_eq!(seen(source, &ours).first(), Some(&error), "{ours:#?}");
}

#[test]
fn an_object_literal_of_no_member_is_of_a_type_of_index_signatures() {
    for source in [
        "export const r: Record<string, number> = {};\n",
        "export function f(r: Record<string, number> = {}): void {}\nf({});\n",
        "export function f(h?: Record<string, number>): void { const a: Record<string, number> = h ?? {}; const b: Record<string, number> = h || {}; f(a); f(b); }\n",
        "export function f(on: boolean, h: Record<string, number>): Record<string, number> { return on ? {} : h; }\n",
        "export const make = (): Record<string, number> => ({});\n",
        "export function f({ env = {} }: { env?: Record<string, string> }): number { return Object.keys(env).length; }\n",
        "export const n = [\"a\"].reduce<Record<string, number>>((m, k) => { m[k] = 1; return m; }, {});\n",
        "export class C { m: Record<string, string> = {}; }\n",
        "export const o: { m: Record<string, Record<string, number>> } = { m: { q: {} } };\n",
        // A `const` of one, read once.
        "const e = {};\nexport const r: Record<string, number> = e;\n",
        // A type literal whose members are known.
        "export function f(t: { readonly a: number }): Readonly<Record<string, number>> { return t; }\n",
        // A guard, the repair.
        "function isRecord(v: unknown): v is Record<string, unknown> { return typeof v === \"object\" && v !== null; }\nexport function f(e: {}): Record<string, unknown> { return isRecord(e) ? e : {}; }\n",
    ] {
        accepted(source);
    }
}

#[test]
fn a_test_of_a_record_s_truth_is_typescripts() {
    // No primitive reaches a record, so its facts are TypeScript's again.
    for source in [
        "export function f(r: Record<string, number>, y: string): string { return r && y; }\n",
        "export function f(m: Record<string, string> | undefined): string | undefined { return m && m[\"a\"]; }\n",
        "export function f(r: Record<string, unknown>): false { return !r; }\n",
        "export function f(r: { [k: string]: number } & { [k: number]: number }, d: string): Record<string, number> { return r || d; }\n",
    ] {
        accepted(source);
    }
}

// ---------------------------------------------------------------------
// The work of the hooks
// ---------------------------------------------------------------------

/// Loops of one place, a long body, and a class of many fields and methods.
#[test]
fn what_a_function_gives_is_read_in_bounded_time() {
    let mut looped = format!(
        "{ITEMS}function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] {{ return (xs) => {{ const out: S[] = [];\n"
    );
    for _ in 0..1000 {
        looped.push_str("  for (const x of xs) { if (p(x)) { out.push(x); } }\n");
    }
    looped.push_str("  return out; }; }\n");
    for _ in 0..200 {
        looped.push_str("only2(isFull)(items);\n");
    }
    let mut class = format!(
        "{ITEMS}class F<S extends Item> {{ constructor(private readonly p: (x: Item) => x is S) {{}}\n"
    );
    // (A type of more members is not read.)
    for index in 0..20 {
        let _ = writeln!(
            class,
            "  private readonly k{index}: S[] = [];\n  m{index}(xs: Item[]): S[] {{ let n = 0; {} this.k{index}.push(...xs.filter(this.p)); return [...this.k{index}]; }}",
            "n = n + 1; ".repeat(500)
        );
    }
    class.push_str("}\n");
    for _ in 0..1000 {
        class.push_str("new F(isFull).m0(items);\n");
    }
    let nested = format!(
        "{ITEMS}function only2<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[] {{ return (xs) => {}xs.filter(p){}; }}\nonly2(isFull)(items);\n",
        "(xs.length > 1 ? [] : ".repeat(150),
        ")".repeat(150)
    );
    for source in [looped, class, nested] {
        let started = Instant::now();
        let (ours, _) = both(&source);
        let time = started.elapsed();
        eprintln!("{time:?} {}", ours.len());
        // (Each is read, not given up on.)
        assert!(ours.is_empty(), "{ours:#?}");
        assert!(time < Duration::from_secs(10), "{time:?}");
    }
}

#[test]
fn the_hooks_cost_what_the_program_does() {
    // A name narrowed 600 times, one test after another, each time given to
    // a function (TypeScript's own limit of a flow is some 2,000 nodes); a
    // union of 400 members a guard narrows; a signature of 200 type
    // parameters that guards give, called 20 times; a path of 800 steps; a
    // union of 200 members, each narrowed, given to a function 200 times.
    let mut tests = String::from(ROWS);
    tests.push_str("export function f(row: Cell[]): void {\n");
    for _ in 0..600 {
        tests.push_str("  if (isFull(row)) { show(row); }\n");
    }
    tests.push_str("}\n");
    let mut nested = String::from(ROWS);
    nested.push_str("export function f(row: Cell[]): void {\n");
    for _ in 0..600 {
        nested.push_str("  if (!isFull(row)) { return; }\n  show(row);\n");
    }
    nested.push_str("}\n");
    let members: Vec<String> = (0..400)
        .map(|index| format!("{{ k: {index}; readonly y: number | null }}"))
        .collect();
    let union = format!(
        "type U = {};\nfunction hasY(v: {{ readonly y: number | null }}): v is {{ readonly y: number }} {{ return v.y !== null; }}\nexport function f(v: U): number {{ if (v.k === 0 && !hasY(v)) return 0; if (hasY(v)) {{ return v.y; }} return 1; }}\n",
        members.join(" | ")
    );
    let mut wide = String::from(
        "interface Item { v: number | null }\ninterface Full { v: number }\nfunction isFull(i: Item): i is Full { return i.v !== null; }\n",
    );
    let names: Vec<String> = (0..200).map(|index| format!("S{index}")).collect();
    let _ = writeln!(
        wide,
        "function all<{}>({}): void {{}}",
        names
            .iter()
            .map(|name| format!("{name} extends Item"))
            .collect::<Vec<_>>()
            .join(", "),
        names
            .iter()
            .map(|name| format!("p{name}: (x: Item) => x is {name}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let call = format!("all({});\n", vec!["isFull"; 200].join(", "));
    for _ in 0..20 {
        wide.push_str(&call);
    }
    let path = format!("t{}.row", ".n".repeat(800));
    let deep = format!(
        "{ROWS}interface T {{ row: Cell[]; n: T }}\nexport function f(t: T): void {{ if ({path}.every((c) => c !== null)) {{ show({path}); }} }}\n"
    );
    let shapes = |v: &str| {
        let members: Vec<String> = (0..200)
            .map(|index| format!("{{ k: {index}; v: {v} }}"))
            .collect();
        members.join(" | ")
    };
    let mut sites = format!(
        "type U = {};\ntype N = {};\nfunction take(u: U): void {{}}\nexport function f(x: U, isN: (u: U) => u is N): void {{\n  if (!isN(x)) {{ return; }}\n",
        shapes("number | null"),
        shapes("number")
    );
    for index in 0..200 {
        let _ = writeln!(sites, "  if (x.k === {index}) {{ take(x); return; }}");
    }
    sites.push_str("}\n");
    for source in [tests, nested, union, wide, deep, sites] {
        let started = Instant::now();
        accepted(&source);
        let time = started.elapsed();
        eprintln!("{time:?}");
        assert!(time < Duration::from_secs(10), "{time:?}");
    }
}

#[test]
fn many_calls_past_an_overload_cost_what_the_program_does() {
    // 2,000 calls of a `{}`, of a parameter and of `const`s read once; and 20
    // calls of a function of 200 overloads, of which the last takes it.
    let mut calls = String::new();
    for index in 0..1_000 {
        let _ = writeln!(
            calls,
            "export function f{index}(c: {{}}): number {{ const d = {{}}; return Object.values(c).length + Object.entries(d).length; }}"
        );
    }
    let mut overloads = String::from("interface Calls {\n");
    for index in 0..199 {
        let _ = writeln!(overloads, "  (r: Record<string, {index}>): string;");
    }
    overloads.push_str("  (r: {}): string;\n}\nexport function f(g: Calls, c: {}): void {\n");
    for _ in 0..20 {
        overloads.push_str("  g(c);\n");
    }
    overloads.push_str("}\n");
    for source in [calls, overloads] {
        let start = Instant::now();
        let (ours, _) = both(&source);
        let time = start.elapsed();
        let mut left = seen(&source, &ours);
        left.retain(|(code, ..)| code != "STC0018");
        assert!(left.is_empty(), "{left:#?}");
        assert!(time < time_limit(Duration::from_secs(10)), "{time:?}");
    }
}
