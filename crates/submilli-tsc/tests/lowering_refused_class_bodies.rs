//! The bodies of a class refused for a covered or rooted member (INT-110,
//! D-629, D-640; I-529, I-534): a class whose build stops at a member an
//! error covers, or at one rooted at a refused alias, is refused, and its
//! members' bodies are walked all the same for the refusals of their own
//! the fixed program reports there: its methods', constructor's and
//! accessors', its fields' initializers, its static blocks. A use of the
//! class there that the fixed program lowers (its `this`, its `super`, a
//! `new` or an `instanceof` of it, a member through it, a type of it) is
//! the stop's, searched past as a use rooted at a refused alias is; a use
//! the fixed program refuses (the class read as a value) is refused as
//! there. Each case is held to what the fixed program refuses: the error
//! fixed (`f` of a typed parameter), or the alias (`type S = number`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, Shape};

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
}

/// The places (source texts) of the refusals of `found`, sorted.
fn refused_at(found: &[(String, String)]) -> Vec<String> {
    let mut places: Vec<String> = found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .map(|(text, _)| text.clone())
        .collect();
    places.sort();
    places
}

/// Asserts that no diagnostic of `found` (of `source`) is an internal
/// failure, and that no refusal of `source` is reported twice at one place.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let mut seen = Vec::new();
    for diagnostic in typecheck_to_typed_ast(source, FILE).1 {
        if !is_refusal(&diagnostic.message) {
            continue;
        }
        let key = (
            diagnostic.span.start,
            diagnostic.span.end,
            diagnostic.message,
        );
        assert!(!seen.contains(&key), "{source}: reported twice\n{found:#?}");
        seen.push(key);
    }
}

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

/// The refusal places of `body` beside `const f = (x) => x;` and of its
/// fixed form (`(x: number) => x`), each checked [`sound`].
fn covered_places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("const f = (x) => x;\n{body}"));
    let found = located(&source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "x" && message == IMPLICIT_ANY),
        "{source}\n{found:#?}"
    );
    sound(&source, &found);
    let fixed = program(&format!("const f = (x: number) => x;\n{body}"));
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

/// The refusal places of `body` beside a refused `type S = symbol` (its
/// own refusal taken out) and once it is fixed (`type S = number`), each
/// checked [`sound`].
fn rooted_places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("type S = symbol;\n{body}"));
    let mut found = located(&source);
    sound(&source, &found);
    let alias = ("symbol".to_string(), not_lowered("the type `symbol`"));
    let Some(position) = found.iter().position(|diagnostic| *diagnostic == alias) else {
        panic!("{source}\n{found:#?}");
    };
    found.remove(position);
    let fixed = program(&format!("type S = number;\n{body}"));
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

const SYM: &str = "(1 as unknown as symbol)";
const CAST: &str = "(1 as unknown as S)";
/// A refusal of a body's own, which the fixed program reports too (the
/// `symbol[]` of the array; an evolving array's `[]` until INT-119).
const OWN_REFUSAL: &str = "const a = [1 as unknown as symbol];";

/// The refusal places of a program and of its fixed form.
type Places = fn(&str) -> (Vec<String>, Vec<String>);

/// A covered member (`a = f(1)`) and a rooted one (`a: S = …`).
const COVERED: &str = "a = f(1);";
const ROOTED: &str = "a: S = (1 as unknown as S);";

/// Asserts that the class `class` (its `MEMBER` the covered member, then
/// the rooted one) refuses what its fixed program refuses, something.
fn class_as_fixed(class: &str) {
    for (member, places) in [(COVERED, covered_places as Places), (ROOTED, rooted_places)] {
        let body = class.replace("MEMBER", member);
        let (found, fixed) = places(&body);
        assert!(
            !fixed.is_empty(),
            "{body}: the fixed program refuses nothing"
        );
        assert_eq!(found, fixed, "{body}");
    }
}

/// `k`, of two numbers, and the base class `B`.
const HEAD: &str = "function k(a: number, b: number): number { return a; }\nclass B { q = 1; static bs = 1; n(): number { return 1; } }\n";

/// A use `R` that refuses a part of its own after a use of the class.
fn r() -> String {
    format!("[{SYM}].length")
}

#[test]
fn each_body_of_a_class_refused_for_a_covered_or_rooted_member_is_walked() {
    // A method's, a constructor's, an accessor's, a static method's body,
    // an instance field's closure, a static field's initializer, a static
    // block, a generic class's method, two members' each.
    for class in [
        format!("class C {{ MEMBER m() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER constructor() {{ {OWN_REFUSAL} }} }}"),
        format!("class C {{ MEMBER get g() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER set s(v: number) {{ {OWN_REFUSAL} }} }}"),
        format!("class C {{ MEMBER b = () => {{ {OWN_REFUSAL} return 1; }}; }}"),
        format!("class C {{ MEMBER static m() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER static b = (() => {{ {OWN_REFUSAL} return 1; }})(); }}"),
        format!("class C {{ MEMBER static {{ {OWN_REFUSAL} }} }}"),
        format!("class C {{ MEMBER static b = [{SYM}]; }}"),
        format!("class C<T> {{ MEMBER m(t: T) {{ {OWN_REFUSAL} return 1; }} }}"),
        format!(
            "class C {{ MEMBER m() {{ {OWN_REFUSAL} return 1; }} n() {{ const z = [{SYM}]; return 1; }} }}"
        ),
        format!("class C {{ m() {{ {OWN_REFUSAL} return 1; }} MEMBER }}"),
        format!("class C {{ MEMBER }}\nconst c = new C();\nconst z = [{SYM}];"),
        // A method's own type parameters, a field of no initializer, an
        // empty member, an abstract method and a bodyless optional one
        // (no overloads) beside the walked bodies.
        format!("class C {{ MEMBER m<U>(u: U) {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER c!: number; m() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER ; m() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!(
            "abstract class C {{ MEMBER abstract n(): number; m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!("class C {{ MEMBER n?(): number; m() {{ {OWN_REFUSAL} return 1; }} }}"),
    ] {
        class_as_fixed(&class);
    }
}

#[test]
fn a_methods_covered_type_parameter_bound_stops_it_at_once() {
    // Asked first, as its build asks it, and left out with its stop
    // (I-540, INT-112): the method's header and body are walked past it,
    // as the fixed program lowers them, and no part of its header is
    // refused as its own (`t: T` of the error's bound).
    let body = format!("class C {{ m<T extends typeof f>(t: T) {{ {OWN_REFUSAL} return 1; }} }}");
    let (found, fixed) = covered_places(&body);
    assert_eq!(found, fixed);
    assert_eq!(fixed, ["[1 as unknown as symbol]".to_string()]);
}

#[test]
fn a_body_after_a_covered_or_rooted_header_part_of_the_class_is_walked() {
    // The member the build stopped at is walked too: a method's body after
    // a covered parameter (I-529), after a rooted result or parameter, and
    // a field's closure after a rooted type (I-534).
    for body in [
        format!("class C {{ m(y = f(1)) {{ {OWN_REFUSAL} return 1; }} }}"),
        format!(
            "class C {{ m(y = f(1)) {{ {OWN_REFUSAL} return 1; }} n() {{ const z = [{SYM}]; return 1; }} }}"
        ),
    ] {
        let (found, fixed) = covered_places(&body);
        assert!(!fixed.is_empty(), "{body}");
        assert_eq!(found, fixed, "{body}");
    }
    for body in [
        format!("class C {{ m(): S {{ const z = [{SYM}]; return {CAST}; }} }}"),
        format!("class C {{ m(x: S) {{ const z = [{SYM}]; return 1; }} }}"),
        format!("class C {{ {ROOTED} g = () => {{ const z = [{SYM}]; return 1; }}; }}"),
        format!("class C {{ {ROOTED} m() {{ const z = [{SYM}, this.a]; return 1; }} }}"),
    ] {
        let (found, fixed) = rooted_places(&body);
        assert!(!fixed.is_empty(), "{body}");
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn a_class_refused_for_a_refusal_of_its_own_is_not_walked() {
    // Its refusal is the root, which the fixed program has too: its bodies
    // stay unwalked, as at the base.
    let source = program(&format!(
        "class C {{ a: symbol = {SYM}; m() {{ {OWN_REFUSAL} return 1; }} }}"
    ));
    let found = located(&source);
    sound(&source, &found);
    assert_eq!(refused_at(&found), ["symbol".to_string()], "{found:#?}");
    // So is one whose build reports a refusal of its own beside a covered
    // or rooted member (a member's type, a method's result): the fixed
    // program refuses the class there and lowers no body.
    for class in [
        format!("class C {{ MEMBER s: symbol = {SYM}; m() {{ {OWN_REFUSAL} return 1; }} }}"),
        format!("class C {{ MEMBER m(): symbol {{ {OWN_REFUSAL} return {SYM}; }} }}"),
        format!("class C {{ m(): symbol {{ {OWN_REFUSAL} return {SYM}; }} MEMBER }}"),
    ] {
        class_as_fixed(&class);
        let (found, _) = covered_places(&class.replace("MEMBER", COVERED));
        assert!(
            !found.contains(&"[1 as unknown as symbol]".to_string()),
            "{class}: {found:?}"
        );
    }
    // What a rooted member's search finds under it is no such refusal:
    // the fixed program builds the class and lowers its bodies.
    for body in [
        format!(
            "class C {{ a: S = ([{SYM}].length as unknown as S); m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!(
            "class C {{ a: S = (() => {{ const z = [{SYM}]; return {CAST}; }})(); m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
    ] {
        let (found, fixed) = rooted_places(&body);
        assert!(
            found.contains(&"[1 as unknown as symbol]".to_string()),
            "{body}: {found:?}"
        );
        assert_eq!(found, fixed, "{body}");
    }
    let (found, fixed) = covered_places(&format!(
        "class C {{ m(y = f(1)): symbol {{ return {SYM}; }} }}"
    ));
    assert_eq!(found, ["symbol".to_string()]);
    assert_eq!(found, fixed);
}

#[test]
fn a_class_of_overloads_is_refused_for_their_syntax_alone() {
    // The fixed program refuses the overloads at the first (D-635 (10))
    // and walks no body: nor does the class past its stop.
    for (member, places) in [(COVERED, covered_places as Places), (ROOTED, rooted_places)] {
        for (overloads, first) in [
            (
                format!("m(): number; m(x?: number) {{ {OWN_REFUSAL} return 1; }}"),
                "m(): number;",
            ),
            (
                format!("constructor(x: number); constructor(x?: number) {{ {OWN_REFUSAL} }}"),
                "constructor(x: number);",
            ),
        ] {
            let body =
                format!("class C {{ {member} {overloads} n() {{ {OWN_REFUSAL} return 1; }} }}");
            let (found, fixed) = places(&body);
            assert_eq!(found, [first.to_string()], "{body}");
            assert_eq!(found, fixed, "{body}");
        }
    }
}

#[test]
fn a_member_left_to_a_stopped_one_is_walked_with_its_parameters_set_aside() {
    // An accessor's other half, whose type is the stopped half's; a field
    // typed by a stopped one's type.
    for body in [
        format!("class C {{ get a() {{ return f(1); }} set a(v) {{ {OWN_REFUSAL} }} }}"),
        format!(
            "class C {{ get a() {{ return f(1); }} set a(v) {{ {OWN_REFUSAL} }} m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!("class C {{ a = f(1); b: C[\"a\"] = (() => {{ {OWN_REFUSAL} return 1; }})(); }}"),
        "class C { get a() { return f(1); } set a(v) { const w = [v, 1 as unknown as symbol]; } }"
            .to_string(),
    ] {
        let (found, fixed) = covered_places(&body);
        assert!(!fixed.is_empty(), "{body}");
        assert_eq!(found, fixed, "{body}");
    }
    for body in [
        format!("class C {{ get a(): S {{ return {CAST}; }} set a(v) {{ {OWN_REFUSAL} }} }}"),
        format!(
            "class C {{ {ROOTED} b: C[\"a\"] = (() => {{ {OWN_REFUSAL} return {CAST}; }})(); }}"
        ),
    ] {
        let (found, fixed) = rooted_places(&body);
        assert!(!fixed.is_empty(), "{body}");
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn uses_of_the_class_in_its_bodies_are_its_stops() {
    // Through its `this` (reads, calls, writes, updates, patterns,
    // `for…of` targets, optional chains, `!`, tags, arrows), its `super`,
    // a cast of `this`, a `new` and an `instanceof` of it, its statics by
    // name and through `this`, a type of it (a local's annotation, a
    // union, an argument, an object's member, an array of `this`), a
    // parameter of its type, a method written: each lowered by the fixed
    // program, past which the statement is searched.
    let r = r();
    let z = format!("const z = [{SYM}];");
    for form in [
        format!("m() {{ return k(this.b, {r}); }}"),
        format!("m() {{ return k(this.n2(), {r}); }} n2() {{ return 1; }}"),
        format!("m() {{ this.b = {r}; }}"),
        format!("m() {{ this.b++; return k(this.b--, {r}); }}"),
        format!("m() {{ [this.b] = [{r}]; }}"),
        format!("m() {{ for (this.b of [{r}]) {{}} }}"),
        format!("m() {{ const {{ b }} = this; return k(b, {r}); }}"),
        format!("m() {{ return k(this?.b, {r}); }}"),
        format!("m() {{ return (this!).b + {r}; }}"),
        format!("m() {{ const g = () => () => k(this.b, {r}); return 1; }}"),
        format!("m() {{ return super.n() + {r}; }}"),
        format!("m() {{ return k(super.q, {r}); }}"),
        format!("m() {{ return (this as C).q + {r}; }}"),
        format!("m() {{ (this as C).b = {r}; }}"),
        format!("m() {{ return k(new C().b, {r}); }}"),
        format!("m() {{ const c = new C(); {z} return 1; }}"),
        format!("m() {{ new C().n = () => {r}; }}"),
        format!("m() {{ this.n = () => {r}; }}"),
        format!("m(o: object) {{ return o instanceof C ? {r} : 1; }}"),
        format!("m() {{ return k(C.t, {r}); }} static t = 1;"),
        format!("m() {{ return k((C).t, {r}); }} static t = 1;"),
        format!("m() {{ return k(C['t'], {r}); }} static t = 1;"),
        format!("m() {{ return k(C.bs, {r}); }}"),
        format!("static s() {{ return k(C.t, {r}); }} static t = 1;"),
        format!("static s() {{ C.t = {r}; }} static t = 1;"),
        format!("static s() {{ this.t = {r}; }} static t = 1;"),
        format!("static {{ this.t += {r}; }} static t = 1;"),
        format!("static {{ C.t = {r}; }} static t = 1;"),
        format!("static t = 1; static u = C.t + {r};"),
        format!("m() {{ const c: C = this; {z} return 1; }}"),
        format!("m() {{ const u: C | undefined = this; return k(u!.b, {r}); }}"),
        format!("m() {{ const a: Array<C> = [this]; return k(a[0].b, {r}); }}"),
        format!("m() {{ const o = {{ c: this }}; return k(o.c.b, {r}); }}"),
        format!("m() {{ const a = [this]; {z} return 1; }}"),
        format!("m(c: C) {{ return k(c.b, {r}); }}"),
        format!("m() {{ const g = () => new C(); {z} return 1; }}"),
        format!("static s() {{ return k(new this().b, {r}); }}"),
        format!("m() {{ const v = Object.assign(this, {{ z: 1 }}); return k(v.b, {r}); }}"),
        format!("m(o: this & {{ z: number }}) {{ return k(o.b, {r}); }}"),
        format!("m() {{ const g = function () {{ return this; }}; {z} }}"),
        format!(
            "m() {{ return k(this.t2`x`, {r}); }} t2(s: TemplateStringsArray): number {{ return 1; }}"
        ),
        format!("m() {{ return k((C as any).t, {r}); }} static t = 1;"),
        format!("static t?: number; static s() {{ delete C.t; {z} }}"),
        format!("static u() {{ return 1; }} static s() {{ C.u = () => {r}; }}"),
        // Locals, loop heads and a catch's variable read in the bodies
        // (the class's syntax search is the walk's, D-640).
        format!("m() {{ const w = 1; return k(w, {r}); }}"),
        format!("m() {{ for (let i = 0; i < 3; i++) {{ k(i, {r}); }} }}"),
        format!("m() {{ try {{ return 1; }} catch (e) {{ return k(e as number, {r}); }} }}"),
        format!("m() {{ let q: typeof this.b = 1; return k(q, {r}); }}"),
        format!("g = () => {{ let t = 0; t = t + {r}; return t; }};"),
        format!("static {{ for (const v of [1]) {{ k(v, {r}); }} }}"),
        // Types naming the class through `keyof` and indexed accesses.
        format!("m(k2: keyof this) {{ {z} return 1; }}"),
        format!("m(k2: keyof C) {{ {z} return 1; }}"),
        format!("m(k2: C['b']) {{ {z} return 1; }}"),
        // A static read through a subclass's name; methods called through
        // `this` in other ways, and statics read as values.
        format!("m() {{ return k(D.t, {r}); }} static t = 1;"),
        format!("m() {{ return k(this.n.call(this), {r}); }}"),
        format!("m() {{ return k(this.n!(), {r}); }}"),
        format!("m() {{ return k((this.n!)(), {r}); }}"),
        format!("m() {{ return k(this.n.bind(this)(), {r}); }}"),
        format!("m() {{ return k(this.n().toFixed().length, {r}); }}"),
        format!("m() {{ return k(this!.b, {r}); }}"),
        format!(
            "static sm() {{ return 1; }} static s() {{ const g = this.sm; return k(g(), {r}); }}"
        ),
    ] {
        class_as_fixed(&format!(
            "{HEAD}class C extends B {{ MEMBER b = 1; n(): number {{ return 1; }} {form} }}\nclass D extends C {{}}"
        ));
    }
}

#[test]
fn a_method_read_as_a_value_through_this_or_super_is_refused_as_in_the_fixed_program() {
    // JavaScript's unbound method: the class's own, an inherited one, one
    // through `super`, under `typeof`, in an array; each at the access.
    let r = r();
    for (form, place) in [
        (
            format!("m() {{ const g = this.n; return k(g(), {r}); }}"),
            "this.n",
        ),
        (
            format!("m() {{ const g = this.bn; return k(g(), {r}); }}"),
            "this.bn",
        ),
        (
            format!("m() {{ const g = this['n']; return k(g(), {r}); }}"),
            "this['n']",
        ),
        (
            format!("m() {{ const g = super.n; return k(g(), {r}); }}"),
            "super.n",
        ),
        (
            format!("m() {{ return typeof this.n === 'function' ? {r} : 1; }}"),
            "this.n",
        ),
        (format!("m() {{ return [this.n][0]() + {r}; }}"), "this.n"),
        // A built-in's method inherited through `Object`, and a method
        // read as the receiver of an access (its receiver lowered first).
        (
            format!("m() {{ const g = this.toString; return k(g(), {r}); }}"),
            "this.toString",
        ),
        (
            format!("m() {{ return k(this.toString.length, {r}); }}"),
            "this.toString",
        ),
        (format!("m() {{ return k(this.n.length, {r}); }}"), "this.n"),
        (
            format!("m() {{ return k(this.n['length'], {r}); }}"),
            "this.n",
        ),
        (
            format!("m() {{ return k((this.n)!.length, {r}); }}"),
            "this.n",
        ),
        (
            format!("m() {{ const g = this.n!; return k(g(), {r}); }}"),
            "this.n",
        ),
    ] {
        let class = format!(
            "{HEAD}class B2 extends B {{ bn(): number {{ return 1; }} }}\nclass C extends B2 {{ MEMBER b = 1; n(): number {{ return 1; }} {form} }}"
        );
        class_as_fixed(&class);
        let (found, _) = covered_places(&class.replace("MEMBER", COVERED));
        assert!(found.contains(&place.to_string()), "{class}: {found:?}");
    }
}

#[test]
fn a_parameter_property_of_the_class_is_a_member_of_it() {
    // Declared by its constructor's parameter: read through a `new`.
    class_as_fixed(&format!(
        "{HEAD}class C {{ MEMBER constructor(public p: number) {{}} m() {{ return k(new C(1).p, {}); }} }}",
        r()
    ));
}

#[test]
fn the_class_read_as_a_value_in_its_bodies_is_refused_as_in_the_fixed_program() {
    // Row `class-values` (EXT-001): its name alone, a cast of it whose
    // static is read, its prototype; each at the place the fixed program
    // refuses, not hidden as a use of the class.
    let r = r();
    for (form, place) in [
        (format!("m() {{ const K = C; const z = [{SYM}]; }}"), "C"),
        (
            format!("static s() {{ return (C as typeof C).bs + {r}; }}"),
            "(C as typeof C)",
        ),
        (
            format!("static s() {{ return (C as typeof C).t + {r}; }} static t = 1;"),
            "(C as typeof C)",
        ),
        (format!("m() {{ return k(C.prototype.b, {r}); }}"), "C"),
    ] {
        let class = format!("{HEAD}class C extends B {{ MEMBER b = 1; {form} }}");
        class_as_fixed(&class);
        let (found, _) = covered_places(&class.replace("MEMBER", COVERED));
        assert!(found.contains(&place.to_string()), "{class}: {found:?}");
    }
}

#[test]
fn a_use_of_another_refused_class_stays_its_refusals() {
    // A class refused for a member of its own, used in the walked bodies
    // of another: its refusal is the root, as in a top-level function's
    // body (no search past it); a `new` of it, an `instanceof` of it, its
    // member, its static, a type of it.
    for form in [
        format!("() {{ return k(new D().d, [{SYM}].length); }}"),
        format!("(o: object) {{ return o instanceof D ? [{SYM}].length : 1; }}"),
        format!("(d: D) {{ return k(d.d, [{SYM}].length); }}"),
        format!("() {{ return k(D.s, [{SYM}].length); }}"),
        format!("() {{ const d: D | undefined = undefined; const z = [{SYM}]; }}"),
    ] {
        let declared = format!("{HEAD}class D {{ d = 1; static s = 1; e: symbol = {SYM}; }}\n");
        let (found, _) = covered_places(&format!("{declared}class C {{ {COVERED} m{form} }}"));
        let (top_level, _) = covered_places(&format!("{declared}function g{form}"));
        assert!(found.contains(&"symbol".to_string()), "{form}: {found:?}");
        assert_eq!(found, top_level, "{form}");
    }
}

#[test]
fn a_walked_bodys_tree_parts_are_taken_back() {
    // The class has no entry: a shape a walked body met, and a closure it
    // lifted, are no parts of the tree; the fixed program's are.
    let has_shape = |source: &str| {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.contains("internal")),
            "{diagnostics:#?}"
        );
        typed_ast.shapes.iter().any(|shape| {
            matches!(shape, Shape::Object { fields, .. }
                if fields.contains_key("q7") && fields.contains_key("r7"))
        })
    };
    for class in [
        "class C { MEMBER m() { const o = { q7: 1, r7: \"a\" }; return o.q7; } }",
        "class C { MEMBER static s = { q7: 1, r7: \"a\" }; }",
        "class C { MEMBER static { const o = { q7: 1, r7: \"a\" }; } }",
        "class C { MEMBER g = () => ({ q7: 1, r7: \"a\" }); }",
    ] {
        let covered = class.replace("MEMBER", COVERED);
        assert!(
            !has_shape(&program(&format!("const f = (x) => x;\n{covered}"))),
            "{class}"
        );
        assert!(
            has_shape(&program(&format!("const f = (x: number) => x;\n{covered}"))),
            "{class}"
        );
        let rooted = class.replace("MEMBER", ROOTED);
        assert!(
            !has_shape(&program(&format!("type S = symbol;\n{rooted}"))),
            "{class}"
        );
    }
}

// ---------------------------------------------------------------------
// Bounds and failures
// ---------------------------------------------------------------------

fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    found
}

#[test]
fn many_members_and_long_chains_of_the_class_are_walked_in_bounded_time() {
    // Many members, each of a use of the class and a refusal of its own;
    // a long chain through `this`, decided once along it; deep arrows.
    let mut source = String::from(
        "const f = (x) => x;\nfunction k(a: number, b: number): number { return a; }\nclass C {\n  a = f(1);\n  b = 1;\n",
    );
    let members = 2_000;
    for index in 0..members {
        let _ = writeln!(
            source,
            "  m{index}() {{ return k(this.b, [{SYM}].length); }}"
        );
    }
    source.push_str("}\nfunction main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(refused_at(&found).len(), members, "{:?}", found.last());

    let depth = 3_000;
    let mut source = String::from(
        "const f = (x) => x;\nclass C {\n  a = f(1);\n  s: C = this;\n  m() { return this",
    );
    for _ in 0..depth {
        source.push_str(".s");
    }
    source.push_str(".a + [1 as unknown as symbol].length; }\n}\nfunction main(): void {}\n");
    let found = bounded(&source);
    sound(&source, &found);
    assert_eq!(refused_at(&found), ["[1 as unknown as symbol]".to_string()]);

    let depth = 200;
    let mut source =
        String::from("const f = (x) => x;\nclass C {\n  a = f(1);\n  b = 1;\n  m() { return ");
    for _ in 0..depth {
        source.push_str("(() => ");
    }
    source.push_str("this.b + [1 as unknown as symbol].length");
    for _ in 0..depth {
        source.push(')');
    }
    source.push_str("; }\n}\nfunction main(): void {}\n");
    let found = bounded(&source);
    sound(&source, &found);
}

#[test]
fn a_type_of_many_parts_is_asked_for_the_class_within_a_bound() {
    // A local's type of the class beside many other parts: past the bound
    // the type is taken as the class's declaration's (its refusal the
    // root, as at the base), so the statement is not searched past it.
    let local = |parts: usize| {
        let mut source = String::from(
            "const f = (x) => x;\nfunction k(a: number, b: number): number { return a; }\nclass C {\n  a = f(1);\n  b = 1;\n  m(o: { c: C; ",
        );
        for index in 0..parts {
            let _ = write!(source, "p{index}: {index}; ");
        }
        source.push_str("}) { return k(o.c.b, [1 as unknown as symbol].length); }\n}\nfunction main(): void {}\n");
        source
    };
    let found = bounded(&local(100));
    assert_eq!(refused_at(&found), ["[1 as unknown as symbol]".to_string()]);
    let found = bounded(&local(400));
    sound(&local(400), &found);
    assert!(refused_at(&found).is_empty(), "{found:?}");
}

/// Asserts that `source` fails at the type limit, no placeholder taking
/// the limit's place.
fn fails_at_the_type_limit(source: &str) {
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(_, message)| message.contains("exceeds the compiler limit")),
        "{:?}",
        found.iter().map(|(_, message)| message).collect::<Vec<_>>()
    );
}

#[test]
fn a_limit_in_a_walked_body_fails_the_program() {
    // The walk passes an internal failure or a limit on: of a method's
    // body, a constructor's, an instance field's, a static field's, a
    // static block's.
    let nested = format!("{}1{}", "[".repeat(1_100), "]".repeat(1_100));
    for member in [
        "m() { const a = NESTED; return 1; }",
        "constructor() { const a = NESTED; }",
        "b = NESTED;",
        "static b = NESTED;",
        "static { const a = NESTED; }",
    ] {
        let member = member.replace("NESTED", &nested);
        for stopped in [COVERED, ROOTED] {
            fails_at_the_type_limit(&format!(
                "type S = symbol;\nconst f = (x) => x;\nclass C {{ {stopped} {member} }}\nfunction main(): void {{}}\n"
            ));
        }
    }
}
