//! The derived `any`s and composite shapes of the covering walk (INT-108,
//! D-625, D-644; I-525, I-528, I-533): a closure's parameter of no written
//! type that a call types from its context is of the type the context is
//! made of (the callee, its receiver, the arguments no context types, the
//! closures before it), so its `any` is an error's where one of them is of
//! a type an error made; and a type written of a shape the lowering has no
//! form for whatever its parts are (a tuple of a rest element, a
//! constructor type, a type literal of a construct signature or of a call
//! signature beside members), or one that holds itself with no name
//! between, stays refused beside an error in a part. Each case is held to
//! what the fixed program (`f` of a typed parameter) refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

/// Row `any-ban`'s error at a written `any` (STC0065, PRF-015).
const BANNED: &str = "The type 'any' is excluded from this language profile.";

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
/// failure.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
}

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

/// The refusal places of `body` beside `const f = (x) => x;` (whose TS7006
/// is asserted) and of its fixed form (`(x: number) => x`), each checked
/// [`sound`].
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

/// Asserts that `body` beside the error refuses what its fixed program
/// refuses.
fn as_fixed(body: &str) {
    let (found, fixed) = covered_places(body);
    assert_eq!(found, fixed, "{body}");
}

/// Asserts that `body` beside the error refuses what its fixed program
/// refuses, and that this is something (a refusal of its own kept).
fn as_fixed_refusing(body: &str) {
    let (found, fixed) = covered_places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

/// Asserts that `body` beside the error and its fixed program each report
/// row `any-ban`'s error at the written `any` (STC0065) and refuse nothing:
/// the error roots the type, and covers its uses (PRF-015, D-880).
fn banned_as_fixed(body: &str) {
    banned_beside(body, &[]);
}

/// [`banned_as_fixed`], with the refusals `residue` beside the ban's error
/// in both programs: a closure's parameter whose contextual type the
/// written `any` gives through an alias, a variable's declared type or a
/// method's type parameter default, which the error does not cover yet
/// (I-761, a cascade in a program with an error).
fn banned_beside(body: &str, residue: &[&str]) {
    let (found, fixed) = covered_places(body);
    assert_eq!(found, fixed, "{body}");
    assert_eq!(fixed, residue, "{body}");
    for f in ["(x) => x", "(x: number) => x"] {
        let source = program(&format!("const f = {f};\n{body}"));
        let found = located(&source);
        assert!(
            found
                .iter()
                .any(|(text, message)| text == "any" && message == BANNED),
            "{source}\n{found:#?}"
        );
    }
}

const SYM: &str = "(1 as unknown as symbol)";

#[test]
fn a_callbacks_parameter_of_a_receiver_an_error_typed_is_the_errors() {
    // (I-533: the receiver's type arguments type the callback; the base
    // refused `e` for the type `any`.)
    for body in [
        "const a = [f(1)];\na.map((e) => 1);",
        "const a = [f(1)];\na.map((e) => [e]);",
        "const a = [f(1)];\na.forEach((e) => { const z = e; });",
        "const a = [f(1)];\nconst r = a.forEach((e) => {});",
        "const v = f(1);\n[v].map((e) => 1);",
        "const v = f(1);\nconst r = [v].map((e) => [e]).map((q) => [q]);",
        "const v = f(1);\n[v].reduce((acc, e) => acc, 0);",
        "const v = f(1);\nconst g = () => [v].forEach((e) => { const z = [e]; });",
        "const v = f(1);\nfunction h() { return [v].filter((e) => !!e); }",
        "const a = [f(1)];\na.map(({ q }) => q);",
        "const m = new Map([[1, f(1)]]);\nm.forEach((v, k) => {});",
    ] {
        as_fixed(body);
    }
}

#[test]
fn a_callbacks_parameter_of_another_argument_or_the_callee_is_the_errors() {
    for body in [
        // An argument of a generic call (I-533).
        "function app<T>(x: T, g: (t: T) => void): void {}\napp(f(1), (t) => {});",
        "function k<T>(cb: (t: T) => void, x: T): void {}\nconst v = f(1);\nk((t) => { const z = [t]; }, v);",
        // Through parentheses and a conditional's branches.
        "function k<T>(x: T, cb: (t: T) => void): void {}\nconst v = f(1);\nk(v, ((t) => { const z = [t]; }));",
        "function k<T>(x: T, cb: (t: T) => void): void {}\nconst v = f(1);\nconst c = true;\nk(v, c ? (t) => { const z = [t]; } : (t) => {});",
        // Through an array literal's elements.
        "function k<T>(x: T, cbs: ((t: T) => void)[]): void {}\nconst v = f(1);\nk(v, [(t) => { const z = [t]; }]);",
        // A function expression's, an async closure's.
        "function k<T>(x: T, cb: (t: T) => void): void {}\nconst v = f(1);\nk(v, function (t) { const z = [t]; });",
        "function k<T>(x: T, cb: (t: T) => void): void {}\nconst v = f(1);\nk(v, async (t) => { const z = [t]; });",
        // Under a value of a declared type, a literal's member, a loop's head.
        "function k<T>(o: { v: T; cb(t: T): void }): number { return 1; }\nconst v = f(1);\nconst q: number = k({ v, cb(t) { const z = [t]; } });",
        "const a = [f(1)];\nconst o = { r: a.map((e) => [e]) };",
        "const a = [f(1)];\nfor (const x of a.map((e) => [e])) {}",
        // A `new`'s.
        "class B<T> { constructor(x: T, cb: (t: T) => void) {} }\nconst v = f(1);\nconst b = new B(v, (t) => { const z = [t]; });",
        // A callee that is no member (its signature's instance).
        "function mk<T>(x: T): (cb: (t: T) => void) => void { return null!; }\nconst m = mk(f(1));\nm((e) => { const z = [e]; });",
        // A closure no context types is a value the instance is made of.
        "function k<T>(p: () => T, cb: (t: T) => void): void {}\nk(() => f(1), (t) => { const z = [t]; });",
    ] {
        as_fixed(body);
    }
}

#[test]
fn an_object_literal_arguments_closures_are_of_its_other_members() {
    for body in [
        // The pin's `thislessFunctionsNotContextSensitive2.ts` (I-525): a
        // method of no parameter is no context-sensitive one, a value the
        // instance is made of.
        "interface Options<C, D> { context: C; consume(d: D): void; produce(): D; }\nfunction defineOptions<C, D>(o: Options<C, D>): [C, D] { return null!; }\nconst r = defineOptions({ context: 1, consume(_data) {}, produce() { return f(1); } });",
        // A shorthand member, a method and a property's closure.
        "function k<T>(o: { v: T; cb: (t: T) => void }): void {}\nconst v = f(1);\nk({ v, cb: (t) => { const z = [t]; } });",
        "function k<T>(o: { v: T; cb(t: T): void }): void {}\nconst v = f(1);\nk({ v, cb(t) { const z = [t]; } });",
        "function k<T>(o: { v: T; cb(t: T): void }): void {}\nk({ v: f(1), cb(t) { const z = [t]; } });",
    ] {
        as_fixed(body);
    }
    // (A `this` an error types in a method's body is no part of what the
    // method returns where it is no context-sensitive one: the pin's own
    // form refuses nothing beside TS2683, as the program without the
    // `this` read does; I-525's `inner(this: void)` fix refuses its `this`
    // parameter for itself, O-60.)
    let source = program(
        "interface Options<C, D> { context: C; consume(d: D): void; produce(): D; }\nfunction defineOptions<C, D>(o: Options<C, D>): [C, D] { return null!; }\nconst r = defineOptions({ context: 1, consume(_data) {}, produce() { function inner() { return this; } return inner(); } });",
    );
    let found = located(&source);
    sound(&source, &found);
    assert!(refused_at(&found).is_empty(), "{source}\n{found:#?}");
}

#[test]
fn a_closures_parameter_is_of_the_closures_before_it() {
    // (The checker checks the context-sensitive closures in order, each
    // typed by what is inferred before it.)
    as_fixed(
        "function k<T>(x: (a: number) => T, y: (b: T) => void): void {}\nk((a) => f(1), (b) => { const z = [b]; });",
    );
    as_fixed(
        "function k<T, U>(v: T, x: (a: T) => U, y: (b: U) => void): void {}\nconst v = f(1);\nk(v, (a) => a, (b) => { const z = [b]; });",
    );
}

#[test]
fn a_parameter_of_no_any_is_refused_for_its_own_type() {
    // (A parameter whose type holds no `any` is no error's: `s` is of the
    // `symbol` argument, refused as in the fixed program, though the call
    // holds a value an error typed.)
    as_fixed_refusing(&format!(
        "function k<T, U>(x: T, cb: (u: U) => void, y: U): void {{}}\nconst v = f(1);\nk(v, (s) => {{}}, {SYM});"
    ));
    // (So is a closure's own refusal of the fixed program, beside a
    // parameter of the error's.)
    as_fixed_refusing(&format!(
        "const a = [f(1)];\na.forEach((e) => {{ const z = [{SYM}]; }});"
    ));
}

#[test]
fn a_parameter_whose_any_the_instance_does_not_make_is_refused() {
    // (A parameter's `any` written in the signature, through an alias too,
    // given as a type argument, or a type parameter's default where
    // nothing is inferred, is no error's: it is the written `any`'s, row
    // `any-ban`'s STC0065 at the keyword, whose error roots the type and
    // covers the parameter's uses, as in the fixed program, though the
    // call holds a value an error typed (PRF-015, D-880).)
    for (body, residue) in [
        (
            "type A = any;\nfunction n(x: number, cb: (t: A) => void): void {}\nn(f(1), (t) => { const z = [t]; });",
            &["t"][..],
        ),
        (
            "type CB = (t: any) => void;\nfunction k(x: number, cb: CB): void {}\nk(f(1), (t) => { const z = [t]; });",
            &["t"],
        ),
        (
            "function k<T>(x: number, cb: (t: T) => void): void {}\nk<any>(f(1), (t) => { const z = [t]; });",
            &[],
        ),
        (
            "function k<T = any>(x: number, cb: (t: T) => void): void {}\nk(f(1), (t) => { const z = [t]; });",
            &[],
        ),
        (
            "function k<T = any>(x: number, cb: (t: T) => void): void {}\nconst q = f(1);\nk(q, (t) => { const z = [t]; });",
            &[],
        ),
        (
            "function k<T, U = any>(x: T, cb: (t: T, u: U) => void): void {}\nk(f(1), (t, u) => { const z = [u]; });",
            &[],
        ),
        (
            "class B<T> { each<U = any>(cb: (t: T, u: U) => void): void {} }\nconst b = new B<ReturnType<typeof f>>();\nb.each((t, u) => { const z = [u]; });",
            &["u"],
        ),
        (
            "function k<T>(o: { v: T; cb: (t: any) => void }): void {}\nk({ v: f(1), cb: (t) => { const z = [t]; } });",
            &[],
        ),
    ] {
        banned_beside(body, residue);
    }
    // (A type argument written of a type an error made is a source.)
    as_fixed(
        "function k<T>(x: number, cb: (t: T) => void): void {}\nk<ReturnType<typeof f>>(1, (t) => { const z = [t]; });",
    );
    // (A receiver's type argument of the error's beside a parameter of the
    // method's default: the first is the error's, the second the written
    // `any`'s, its refusal beside the ban's error, I-761.)
    banned_beside(
        "class B<T> { each<U = any>(cb: (t: T, u: U) => void): void {} }\nconst b = new B<ReturnType<typeof f>>();\nb.each((t, u) => { const z = [t, u]; });",
        &["u"],
    );
}

#[test]
fn a_shape_of_no_lowering_stays_refused_beside_an_error_in_a_part() {
    // (I-528: the base covered each, the error making a part.)
    for body in [
        "function g(v: [number, ...ReturnType<typeof f>[]]) {}",
        "const h = (v: [ReturnType<typeof f>, ...number[]]) => 1;",
        "function g(v: new () => ReturnType<typeof f>) {}",
        "function g(v: { (): void; p: ReturnType<typeof f> }) {}",
        "function g(v: { new (): ReturnType<typeof f> }) {}",
        "function g(v: { (): void; (x: ReturnType<typeof f>): void }) {}",
        "type A = [number, ...ReturnType<typeof f>[]];\nfunction g(v: A) {}",
        // A tuple of variadic elements the contract does not write
        // (refused with CD-034's note; one variadic element lowers since
        // INT-091).
        "function g<T extends unknown[], U extends unknown[]>(v: [ReturnType<typeof f>, ...T, ...U]) {}",
        "function g<T extends unknown[]>(v: [...T, ReturnType<typeof f>?]) {}",
        // A `this` parameter's (O-60).
        "function g(v: (this: number, y: ReturnType<typeof f>) => void) {}",
        // A cast's written type, of any part of its own (a `symbol`).
        "const v = 1 as unknown as [number, ...ReturnType<typeof f>[]];",
        "const v = 1 as unknown as new () => ReturnType<typeof f>;",
        "const v = 1 as unknown as { a: symbol; b: ReturnType<typeof f> };",
        // Types that hold themselves through a property, a parameter, a
        // tuple's element, an index signature, an intersection's member,
        // a mapped type's member.
        "function rec() { const o = { p: rec, q: f(1) }; return o; }",
        "function rec(cb: typeof rec, q = f(1)) {}",
        "function rec() { const t: [typeof rec, ReturnType<typeof f>] = null!; return t; }",
        "function rec() { const o: { [k: string]: { a: typeof rec; b: ReturnType<typeof f> } } = {}; return o; }",
        "function rec() { const t: { a: number } & { b: typeof rec; c: ReturnType<typeof f> } = null!; return t; }",
        "function rec() { const o: { [K in 'a' | 'b']: K extends 'a' ? typeof rec : ReturnType<typeof f> } = null!; return o; }",
        // A type that holds itself with no name between (the pin's
        // `returnInfiniteIntersection.ts`, fixed `{ p: number }`).
    ] {
        as_fixed_refusing(body);
    }
    // (A written `any` is no part of its own: row `any-ban`'s STC0065 at
    // the keyword roots the type, in both programs, PRF-015, D-880.)
    banned_as_fixed("const v = 1 as unknown as { a: any; b: ReturnType<typeof f> };");
    let source = program(
        "function recursive() { let x = <T>(subkey: T) => recursive(); return x as typeof x & { p }; }",
    );
    let fixed = program(
        "function recursive() { let x = <T>(subkey: T) => recursive(); return x as typeof x & { p: number }; }",
    );
    let (found, fixed_found) = (located(&source), located(&fixed));
    sound(&source, &found);
    assert!(
        found
            .iter()
            .any(|(_, message)| message == "Member 'p' implicitly has an 'any' type."),
        "{found:#?}"
    );
    assert_eq!(refused_at(&found), ["recursive"], "{found:#?}");
    assert_eq!(refused_at(&found), refused_at(&fixed_found));
}

#[test]
fn a_shape_that_lowers_is_the_errors_beside_it() {
    // (A tuple of no rest element, a function type, a type literal of one
    // call signature or of members alone, an intersection of a callable
    // and members, and a type that holds itself through a name: the
    // error's part their only refusal, covered.)
    for body in [
        "function g(v: [number, ReturnType<typeof f>]) {}",
        "function g(v: () => ReturnType<typeof f>) {}",
        "function g(v: { (): ReturnType<typeof f> }) {}",
        "function g(v: { p: ReturnType<typeof f> }) {}",
        "function g(v: ((y: number) => void) & { p: ReturnType<typeof f> }) {}",
        "type L = { n: L | undefined; v: ReturnType<typeof f> };\nfunction g(l: L) {}",
        "function g() { const x = () => f(1); return x; }",
        "const v = 1 as unknown as [number, ReturnType<typeof f>];",
        // A tuple the checker reads as an array, or as an error (TS2574).
        "function g(v: [...ReturnType<typeof f>[]]) {}",
        "function g(v: [...number, ReturnType<typeof f>]) {}",
    ] {
        as_fixed(body);
    }
}

#[test]
fn many_closures_and_members_are_linked_in_linear_time() {
    // A call of 2,000 closure arguments, each typed by the one before it,
    // and a literal argument of 2,000 methods beside a value an error
    // typed: one pseudo-declaration per closure.
    let mut chain =
        String::from("function k<T>(v: T, ...cbs: ((t: T) => T)[]): void {}\nconst v = f(1);\nk(v");
    for index in 0..2_000 {
        write!(chain, ", (t{index}) => t{index}").unwrap();
    }
    chain.push_str(");");
    let mut literal = String::from(
        "function k<T>(o: { v: T; [k: string]: T | ((t: T) => void) }): void {}\nconst v = f(1);\nk({ v",
    );
    for index in 0..2_000 {
        write!(literal, ", m{index}(t) {{}}").unwrap();
    }
    literal.push_str(" });");
    for body in [chain, literal] {
        let started = Instant::now();
        let (found, fixed) = covered_places(&body);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(found, fixed);
    }
}

#[test]
fn a_closures_position_is_its_declared_parameters() {
    // (A `this` parameter is no position: `t` is the declared `t`'s.)
    as_fixed(
        "function k<T>(x: T, cb: (this: number, t: T) => void): void {}\nconst v = f(1);\nk(v, function (this: number, t) { const z = [t]; });",
    );
    // (Past a spread, the arguments' positions are not the declared
    // parameters': a closure there is not taken, so `t`, of the written
    // `symbol` the spread's length puts it at, is refused as in the fixed
    // program, not read as the `number` parameter at its index.)
    as_fixed_refusing(
        "function k<T>(a: T, b: number, cb: (t: symbol) => void): void {}\nconst v = f(1);\nk(...([v, 1] as const), (t) => { const z = [t]; });",
    );
}

#[test]
fn a_calls_links_are_no_value_a_pattern_reads() {
    // (A call of a contextual closure destructured from an array literal:
    // the pattern's element is the call's value, `symbol`, refused as in
    // the fixed program; the call's link of its closure's parameters is no
    // declaration the element names, round 3.)
    for body in [
        "function k<T>(x: T, cb: (t: T) => void): symbol { return 1 as unknown as symbol; }\nconst v = f(1);\nconst [a] = [k(v, (t) => {})];\nconst z = [a];",
        "function k<T>(x: T, cb: (t: T) => void): symbol { return 1 as unknown as symbol; }\nconst v = f(1);\nconst [a] = [(k(v, (t) => {}))];\nconst z = [a];",
        "function k<T>(x: T, cb: (t: T) => void): symbol { return 1 as unknown as symbol; }\nconst v = f(1);\nconst { a } = { a: k(v, (t) => {}) };\nconst z = [a];",
    ] {
        as_fixed_refusing(body);
    }
}

#[test]
fn many_closures_of_a_large_declared_type_are_asked_in_bounded_time() {
    // (Each declared type is asked once, however many closures, members
    // and calls ask it: 505 type parameters defaulted to a 505-member
    // union, of 4,000 closures, 2,000 rest closures, 4,000 calls and a
    // literal of 16,000 methods.)
    let big: Vec<String> = (0..505).map(|index| index.to_string()).collect();
    let parameters: Vec<String> = (0..505).map(|index| format!("T{index} = Big")).collect();
    let tuple: Vec<String> = (0..505).map(|index| format!("T{index}")).collect();
    let head = format!(
        "type Big = {};\nfunction k<{}>(o: [{}] | ((x: T0) => void)[] | {{ [m: string]: (x: [{}]) => void }}): void {{}}\nfunction r<{}>(a: T0, ...cbs: ((x: [{}]) => void)[]): void {{}}\n",
        big.join(" | "),
        parameters.join(", "),
        tuple.join(", "),
        tuple.join(", "),
        parameters.join(", "),
        tuple.join(", "),
    );
    let closures = vec!["(x) => {}"; 4_000].join(", ");
    let rests = vec!["(x) => {}"; 2_000].join(", ");
    let calls = vec!["k([(x) => {}]);"; 4_000].join("\n");
    let methods: Vec<String> = (0..16_000)
        .map(|index| format!("m{index}(x) {{}}"))
        .collect();
    for call in [
        format!("k([{closures}]);"),
        format!("r(f(1), {rests});"),
        calls,
        format!("k({{ {} }});", methods.join(", ")),
    ] {
        let body = format!("{head}{call}");
        let started = Instant::now();
        let source = program(&format!("const f = (x) => x;\n{body}"));
        let found = located(&source);
        sound(&source, &found);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }
}

#[test]
fn a_large_type_beside_an_error_is_asked_in_bounded_time() {
    // (Whether a type holds itself is asked of at most a bounded number of
    // its parts: a union of 5,000 members beside the error's `any`, and a
    // type literal of as many members, end at once.)
    let mut union = String::from("function g(v: ReturnType<typeof f> | ");
    let members: Vec<String> = (0..5_000)
        .map(|index| format!("{{ k{index}: {index} }}"))
        .collect();
    union.push_str(&members.join(" | "));
    union.push_str(") {}");
    let mut literal = String::from("function g(v: { a: ReturnType<typeof f>");
    for index in 0..5_000 {
        write!(literal, "; k{index}: () => {index}").unwrap();
    }
    literal.push_str(" }) {}");
    for body in [union, literal] {
        let started = Instant::now();
        let source = program(&format!("const f = (x) => x;\n{body}"));
        let found = located(&source);
        sound(&source, &found);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }
}
