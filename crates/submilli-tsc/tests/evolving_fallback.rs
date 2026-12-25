//! Row `no-evolving-any` (the operator's O-05 and O-177; PRF-015, D-881,
//! D-884): an array declared empty is TypeScript's evolving array only
//! where every reference is on D-884's closed lists (one flow container,
//! seen writes on a statement's own spine, own reads or uses after every
//! write), and `unknown[]` otherwise; a read the flow walk cannot type (the
//! pin's TS7034 and TS7005) is `unknown[]`, or, of a variable nothing
//! assigns after its declaration, the one value it holds.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// Each diagnostic of `source`: the text it spans and its message.
fn found(source: &str) -> Vec<(String, String)> {
    diagnostics(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn at(text: &str, message: &str) -> (String, String) {
    (text.to_string(), message.to_string())
}

const UNKNOWN_TO_NUMBER: &str = "Type 'unknown' is not assignable to type 'number'.";

/// `body` as the body of a `main(): number` the program logs, after
/// `kept` and `keep`, which holds its argument.
fn program(body: &str) -> String {
    format!(
        "let kept: number[] = [];\nfunction keep(a: number[]): number {{ kept = a; return 1; }}\nfunction main(): number {{ {body} }}\nconsole.log(main());\n"
    )
}

/// Whether every error of `source` reads `unknown` (or `{}`, an `unknown`
/// narrowed by `!` or a test), and there is one: the array is held.
fn held(source: &str) -> bool {
    let found = found(source);
    !found.is_empty()
        && found
            .iter()
            .all(|(_, message)| message.contains("unknown") || message.contains("'{}"))
}

/// Asserts that each body in `bodies` holds its array.
fn assert_held(bodies: &[&str]) {
    for body in bodies {
        let source = program(body);
        assert!(held(&source), "{body}: {:#?}", found(&source));
    }
}

/// Asserts that each body in `bodies` keeps TypeScript's type: no error.
fn assert_kept(bodies: &[&str]) {
    for body in bodies {
        assert_eq!(found(&program(body)), [], "{body}");
    }
}

// ---------------------------------------------------------------------
// Clause 1: one flow container
// ---------------------------------------------------------------------

#[test]
fn a_reference_in_another_function_like_node_holds_the_array() {
    // O-177 (a): a closure's read or write, a nested function's, an
    // immediately invoked function of every kind (D-884: the walk's own
    // ones too), a reassignment in a closure.
    for body in [
        "const xs = []; const add = () => { xs.push(\"s\"); }; xs.push(2); add(); const n: number = xs[1]; return n;",
        "const xs = []; const set = () => { xs[1] = \"s\"; }; xs.push(2); set(); const n: number = xs[1]; return n;",
        "const xs = []; [1].forEach(() => { xs.push(\"s\"); }); xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; const g = () => xs.length; xs.push(2); const n: number = xs[0]; return n + g();",
        "const xs = []; function g(): number { return xs.length; } xs.push(2); const n: number = xs[0]; return n + g();",
        "let xs = []; const reset = () => { xs = [\"s\"]; }; xs.push(1); reset(); const n: number = xs[0]; return n;",
        "const xs = []; (() => { xs.push(1); })(); const n: number = xs[0]; return n;",
        "const xs = []; (function () { xs.push(1); })(); const n: number = xs[0]; return n;",
    ] {
        assert_eq!(
            found(&program(body)),
            [at("n", UNKNOWN_TO_NUMBER)],
            "{body}"
        );
    }
    // What it is read as there: an array of `unknown` values.
    assert_kept(&["const xs = []; const g = () => xs.join(\",\"); xs.push(1); return g().length;"]);
    // A parameter's default is in its function (and reads the outer
    // array past the body's name, `useOuterVariableScopeInParameter`).
    assert_held(&[
        "const xs = []; function f(a = xs): number { const xs = 0; a.push(\"s\"); return xs; } xs.push(1); f(); const n: number = xs[1]; return n;",
        "const xs = []; ((a = xs) => { const xs = 0; a.push(\"s\"); return xs; })(); xs.push(1); const n: number = xs[0]; return n;",
    ]);
    // The negative: every reference in the declaring function, and the
    // body's own array in the body.
    assert_kept(&[
        "const xs = []; xs.push(1); const n: number = xs[0]; return n;",
        "const g = (a = 0): number => { const xs = []; xs.push(a); const n: number = xs[0]; return n; }; return g();",
    ]);
}

#[test]
fn a_reference_in_a_class_an_enum_or_a_namespace_holds_the_array() {
    // A field's initializer, a method, a static block, a class's base
    // expression (D-884: everything in a class), an enum member's
    // initializer, a namespace.
    for source in [
        "const xs = [];\nclass C { f = xs.length; }\nxs.push(2);\nconst n: number = xs[0];\nconsole.log(n, new C().f);\n",
        "const xs = [];\nclass C { m(): number { return xs.length; } }\nxs.push(2);\nconst n: number = xs[0];\nconsole.log(n, new C().m());\n",
        "const xs = [];\nclass C { static k = 0; static { C.k = xs.length; } }\nxs.push(2);\nconst n: number = xs[0];\nconsole.log(n, C.k);\n",
        "const xs = [];\nenum E { A = xs.length }\nxs.push(2);\nconst n: number = xs[0];\nconsole.log(n, E.A);\n",
        "const xs = [];\nnamespace N { export const k = xs.length; }\nxs.push(2);\nconst n: number = xs[0];\nconsole.log(n, N.k);\n",
        "const store: number[][] = [];\nclass Base { b = 1; }\nfunction mixin(a: number[]): typeof Base { store.push(a); return Base; }\nconst xs = [];\nxs.push(1);\nclass K extends mixin(xs) {}\nconst n: number = xs[0];\nconsole.log(n, new K().b);\n",
        // (Round 12's rust review.) A class expression's.
        "const store: number[][] = [];\nclass Base { b = 1; }\nfunction mixin(a: number[]): typeof Base { store.push(a); return Base; }\nconst xs = [];\nxs.push(1);\nconst K = class extends mixin(xs) {};\nconst n: number = xs[0];\nconsole.log(n, new K().b);\n",
    ] {
        let found = found(source);
        assert!(
            found.contains(&at("n", UNKNOWN_TO_NUMBER)),
            "{source}: {found:#?}"
        );
    }
    // The negative: a class, an interface or an enum beside the array
    // whose members' names spell the array's, of no reference to it.
    for declaration in [
        "class K { xs = 1; }",
        "class K { set xs(v: number) { console.log(v); } }",
        "class K { get xs(): number { return 1; } }",
        "class K { xs(): number { return 1; } }",
        "interface I { xs: number; }",
        "interface I { xs(): void; }",
        "enum E { xs = 1 }",
    ] {
        let source = format!(
            "const xs = [];\n{declaration}\nxs.push(1);\nconst n: number = xs[0];\nconsole.log(n);\n"
        );
        assert_eq!(found(&source), [], "{declaration}");
    }
    // An array declared in a class member is decided in that member.
    let source = "class A { v: number; constructor() { const target = []; const t = new.target === A ? 1 : 0; target.push(1); const n: number = target[0]; this.v = n + t; } }\nconsole.log(new A().v);\n";
    assert!(
        !found(source).contains(&at("n", UNKNOWN_TO_NUMBER)),
        "{:#?}",
        found(source)
    );
}

#[test]
fn a_reference_before_the_declaration_holds_the_array() {
    // A hoisted `var`'s read before its declaration.
    let body = "if (Math.random() > 2) { console.log(xs.length); } var xs = []; xs.push(1); const n: number = xs[0]; return n;";
    let found = found(&program(body));
    assert!(found.contains(&at("n", UNKNOWN_TO_NUMBER)), "{found:#?}");
    // A variable of two such declarations.
    let body = "var xs = []; var xs = []; xs.push(1); const n: number = xs[0]; return n;";
    let found2 = self::found(&program(body));
    assert!(found2.contains(&at("n", UNKNOWN_TO_NUMBER)), "{found2:#?}");
}

#[test]
fn a_name_that_is_no_reference_neither_shadows_nor_holds() {
    // In a closure: a label and its `break` and `continue`, a method's
    // name, a destructuring's property name, a member's name, a type
    // literal's, a type query (no value that runs).
    assert_kept(&[
        "const xs = []; const g = (): number => { xs: for (const i of [1]) { if (i > 0) { break xs; } continue xs; } return 1; }; xs.push(2); const n: number = xs[0]; return n + g();",
        "const xs = []; const g = () => ({ xs(): number { return 1; } }); xs.push(2); const n: number = xs[0]; return n + g().xs();",
        "const xs = []; const g = (): number => { const { xs: y } = { xs: 1 }; return y; }; xs.push(2); const n: number = xs[0]; return n + g();",
        "const xs = []; const g = (): number => { const o: { xs: number } = { xs: 1 }; return o.xs; }; xs.push(2); const n: number = xs[0]; return n + g();",
        "const xs = []; const g = (): number => { let t: typeof xs | undefined; return t === undefined ? 1 : 0; }; xs.push(2); const n: number = xs[0]; return n + g();",
        // A shadowing parameter or binding element, a member of the array's
        // name.
        "const xs = []; const g = (): number => { const [xs] = [1]; return xs; }; xs.push(2); const n: number = xs[0]; return n + g();",
        "const xs = []; xs.push(1); const g = (xs: string[]) => xs.length; const n: number = xs[0]; return n + g([]);",
        "const xs = []; xs.push(1); const o = { xs: 2 }; const g = () => o.xs; const n: number = xs[0]; return n + g();",
        // A declaration's name of the array's spelling: a type alias's, an
        // interface's, a type parameter's, a function expression's (inside
        // which its own name is the expression).
        "const xs = []; type xs = number; xs.push(1); const n: xs = xs[0]; return n;",
        "const xs = []; interface xs { a: number } xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; const g = <xs,>(v: xs): xs => v; xs.push(1); const n: number = xs[0]; return g(n);",
        "const xs = []; const f = function xs(): number { return 1; }; xs.push(1); const n: number = xs[0]; return n + f();",
        "const xs = []; const f = function xs(k: number): number { return k > 0 ? xs(k - 1) : 1; }; xs.push(1); const n: number = xs[0]; return n + f(2);",
    ]);
    // (Round 12.) A qualified name's right, outside a type: an import
    // alias's `N.xs` names `N`'s member, before every write (beside the
    // gate's errors of `import =` and the lowering's of a namespace; the
    // left cannot be the array, which is no namespace).
    let source = "namespace N { export const xs = 1; }\nconst xs = [];\nimport a = N.xs;\nxs.push(1);\nconst n: number = xs[0];\nconsole.log(n + a);\n";
    let errors = found(source);
    assert!(
        !errors.is_empty()
            && errors
                .iter()
                .all(|(_, message)| !message.contains("unknown")),
        "{source}: {errors:#?}"
    );
    // The negative: a block's type alias or interface of the name binds no
    // value, so the closure's reference is of the array.
    let body = "const xs = []; { type xs = number; const g = (): xs => xs.length; console.log(g()); } xs.push(2); const n: number = xs[0]; return n;";
    assert_eq!(found(&program(body)), [at("n", UNKNOWN_TO_NUMBER)]);
    let body = "const xs = []; { interface xs { a: number } const add = () => { xs.push(\"s\"); }; xs.push(2); add(); } const n: number = xs[1]; return n;";
    assert_eq!(found(&program(body)), [at("n", UNKNOWN_TO_NUMBER)]);
    // (Round 14.) Nor does an alias in an inner scope (an `import =`,
    // beside the gate's error and the lowering's of a namespace): the
    // namespace's write is of the array.
    let source = "namespace Types { export interface T { a: number } }\nconst xs = [];\nxs.push(1);\nnamespace M { import xs = Types.T; export function f(): void { xs.push(\"s\"); } export const t: xs = { a: 1 }; }\nM.f();\nconst n: number = xs[1];\nconsole.log(n);\n";
    let errors = found(source);
    assert!(errors.contains(&at("n", UNKNOWN_TO_NUMBER)), "{errors:#?}");
    // A class expression's name, its own inside it (beside the lowering's
    // refusal of a class expression).
    for body in [
        "const xs = []; const C = class xs { v = 1; }; xs.push(1); const n: number = xs[0]; return n + new C().v;",
        "const xs = []; const C = class xs { static k = 1; v = xs.k; }; xs.push(1); const n: number = xs[0]; return n + new C().v;",
    ] {
        assert!(
            found(&program(body))
                .iter()
                .all(|(_, message)| message.starts_with("this compiler cannot lower")),
            "{body}: {:#?}",
            found(&program(body))
        );
    }
}

#[test]
fn each_array_of_a_file_is_decided_on_its_own() {
    // The file's arrays are found once: two held, and one held beside
    // one its flow walk holds alone.
    let body = "const xs = []; const ys = []; const g = () => xs.length + ys.length; xs.push(1); ys.push(2); const n: number = xs[0]; const m: number = ys[0]; return n + m + g();";
    assert_eq!(
        found(&program(body)),
        [at("n", UNKNOWN_TO_NUMBER), at("m", UNKNOWN_TO_NUMBER)]
    );
    let body = "const xs = []; const ys = []; const g = () => xs.length; xs.push(1); ys.push(2); const n: number = xs[0]; const m: number = ys[0]; return n + m + g();";
    assert_eq!(found(&program(body)), [at("n", UNKNOWN_TO_NUMBER)]);
}

// ---------------------------------------------------------------------
// Clause 2: seen writes on a statement's own spine
// ---------------------------------------------------------------------

#[test]
fn each_seen_write_keeps_typescripts_type() {
    // `xs.push(…)`, `xs.unshift(…)`, `xs[k] = v` and `xs = v`, each a
    // statement of its own, in branches and loops.
    assert_kept(&[
        "const xs = []; xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.unshift(1); const n: number = xs[0]; return n;",
        "const xs = []; xs[0] = 1; xs[1] = 2; const n: number = xs[0]; return n;",
        "let xs = []; xs = []; xs.push(1); const n: number = xs[0]; return n;",
        "let x; x = []; x.push(1); const n: number = x[0]; return n;",
        "let x = null; x = []; x.push(1); const n: number = x[0]; return n;",
        "let xs = []; for (let i = 0; i < 3; i++) { if (i > 0) { xs.push(i); } else { xs[0] = 0; } } const n: number = xs[1]; return n;",
        "const xs = []; xs.push(...[1, 2]); const n: number = xs[0]; return n;",
    ]);
    let source = "function main(k: number): number { const xs = []; switch (k) { case 1: xs.push(1); break; default: xs.push(2); } const n: number = xs[0]; return n; }\nconsole.log(main(3));\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_seen_write_whose_operands_reference_the_array_holds_it() {
    assert_held(&[
        "const xs = []; xs.push(1); xs.push(xs.length); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs.unshift(xs[0]); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[xs.length] = 2; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0] = xs[1]; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); xs = xs.slice(); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs.push(keep(xs)); return kept[1];",
    ]);
}

#[test]
fn every_other_write_holds_the_array() {
    // Not a statement of its own; an optional chain; an element or member
    // written by another operator, a destructuring, a loop head, `delete`;
    // the array assigned by another operator, a destructuring, a loop
    // head, or off a statement; the pin's marker positions
    // (`getReferenceRoot`, `isEvolvingArrayOperationTarget`).
    assert_held(&[
        "const xs = []; const k = xs.push(\"s\"); xs.push(1); const n: number = xs[0]; return n + k;",
        "const xs = []; console.log(xs.push(\"s\")); const n: number = xs[0]; return n;",
        "const xs = []; (xs.push(1), 0); const n: number = xs[0]; return n;",
        "const xs = []; void xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs?.push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.push?.(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0] += 1; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0] ??= 1; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0]++; const n: number = xs[0]; return n;",
        // (Round 12's rust review: each arm of the written positions.)
        "const xs = []; xs.push(1); ++xs[0]; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0]--; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); ({ ...xs } = { a: 2 }); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); [xs[0]] = [2]; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); ({ p: xs[0] } = { p: 2 }); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); for (xs[0] of [2]) { console.log(1); } const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs.length = 0; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); [...xs] = [2]; const n: number = xs[0]; return n;",
        // (Round 11's rust review.) Through `!`, a write the pin's flow walk
        // takes (the binder's `ArrayMutation` of `isNarrowableReference`),
        // after an escape that no counted write follows.
        "const xs = []; const ys = xs; ys.push(\"s\"); xs!.push(1); const n: number = xs[0]; return n;",
        "const xs = []; const ys = xs; ys.push(\"s\"); xs![1] = 1; const n: number = xs[0]; return n;",
        "const xs = []; const ys = xs; ys.push(\"s\"); (xs!).push(1); const n: number = xs[0]; return n;",
        "const xs = []; const ys = xs; ys.push(\"s\"); xs!?.push(1); const n: number = xs[0]; return n;",
        "let x; x = []; const y = x; y.push(\"s\"); x!.push(1); const n: number = x[0]; return n;",
        "let xs = []; xs.push(1); xs ||= [2]; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); [xs] = [[2]]; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); ({ xs } = { xs: [2] }); const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); for (xs of [[2]]) { console.log(xs.length); } const n: number = xs[0]; return n;",
        "let xs = []; const ys: number[] = (xs = []); xs.push(1); const n: number = xs[0]; return n + ys.length;",
        "const xs = []; (xs).push(1); const n: number = xs[0]; return n;",
        "const xs = []; (xs)[0] = 1; const n: number = xs[0]; return n;",
        "const xs = []; (console.log(1), xs).push(1); const n: number = xs[0]; return n;",
    ]);
    // (`delete`, beside the gate's error of a `delete` of an element; an
    // assignment through the receiver's parentheses, whose `[]` is then
    // `never[]` against the held `unknown[]`; an element written through a
    // cast or `!`, beside the lowering's refusal.)
    for body in [
        "const xs = []; xs.push(1); delete xs[0]; const n: number = xs[0]; return n;",
        "let xs = []; (xs = []).push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); (xs[0] as number) = 2; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); (xs[0] satisfies number) = 2; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs[0]! = 2; const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); (<number>xs[0]) = 2; const n: number = xs[0]; return n;",
        // (A method read as a value, beside the lowering's refusal.)
        "const xs = []; xs.push(1); [2].forEach(xs.push); const n: number = xs[0]; return n;",
    ] {
        let found = found(&program(body));
        assert!(
            found.contains(&at("n", UNKNOWN_TO_NUMBER)),
            "{body}: {found:#?}"
        );
    }
}

// ---------------------------------------------------------------------
// Clause 3: own reads, and uses after every write
// ---------------------------------------------------------------------

#[test]
fn each_own_read_before_a_later_write_keeps_typescripts_type() {
    // `xs.length`, an element read, each reading member's call.
    assert_kept(&[
        "const xs = []; for (const i of [1, 2]) { xs.push(i); if (xs.length > 1) { break; } } const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); const v = xs[0]; xs.push(2); const n: number = xs[1]; return n + v;",
        "const xs = []; xs.push(1); const l = xs[\"length\"]; xs.push(2); const n: number = xs[0]; return n + l;",
        "const xs = []; xs.push(1); const s = xs.join(\",\"); xs.push(2); const n: number = xs[0]; return n + s.length;",
        "const xs = []; xs.push(1); const ys = xs.slice(0); xs.push(2); const n: number = xs[0]; return n + ys[0];",
        "const xs = []; xs.push(1); const v = xs.at(0); xs.push(2); const n: number = xs[0]; return n + (v ?? 0);",
        "const xs = []; xs.push(1); const b = xs.includes(1); xs.push(2); const n: number = xs[0]; return n + (b ? 1 : 0);",
        "const xs = []; xs.push(1); const i = xs.indexOf(1); xs.push(2); const n: number = xs[0]; return n + i;",
        "const xs = []; xs.push(1); const i = xs.lastIndexOf(1); xs.push(2); const n: number = xs[0]; return n + i;",
        "const xs = []; xs.push(1); const s = xs.toString(); xs.push(2); const n: number = xs[0]; return n + s.length;",
        "const xs = []; xs.push(1); const v = xs?.[0]; const l = xs?.length; xs.push(2); const n: number = xs[0]; return n + (v ?? 0) + l;",
        // Under an operator, a cast or a literal that writes nothing.
        "const xs = []; xs.push(1); const k = -xs[0] + (!xs.length ? 1 : 0) + (xs[0] as number); xs.push(2); const n: number = xs[0]; return n + k;",
        "const xs = []; xs.push(1); const o = { p: xs[0] }; const [q] = [xs.length]; xs.push(2); const n: number = xs[0]; return n + o.p + q;",
        // A key or arguments that read another value.
        "const ys = [0]; const xs = []; xs.push(1); const v = xs[ys[0]]; xs.push(2); const n: number = xs[1]; return n + v;",
    ]);
    // A `case` test's own read.
    let source = "function main(): number { const xs = []; xs.push(1); switch (2) { case xs.length: break; case xs[0]: break; } xs.push(2); const n: number = xs[1]; return n; }\nconsole.log(main());\n";
    assert_eq!(found(source), []);
}

#[test]
fn an_own_read_off_the_list_before_a_later_write_holds_the_array() {
    // Operands that reference the array; an element or `length` called or
    // a tag; a receiver through parentheses or `!`; a member not on the
    // list.
    assert_held(&[
        "const xs = []; xs.push(1); const v = xs[xs.length - 1]; xs.push(2); const n: number = xs[1]; return n + v;",
        "const xs = []; xs.push(1); const ys = xs.slice(xs.indexOf(1)); xs.push(2); const n: number = xs[1]; return n + ys[0];",
        "const xs = []; xs.push(1); const b = xs.includes(xs[0]); xs.push(2); const n: number = xs[1]; return n + (b ? 1 : 0);",
        "const xs = []; xs.push(() => 1); const k = xs[0](); xs.push(() => 2); const n: number = xs.length; return n + k;",
        "const xs = []; xs.push(1); const l = (xs).length; xs.push(2); const n: number = xs[0]; return n + l;",
        "const xs = []; xs.push(1); const l = xs!.length; xs.push(2); const n: number = xs[0]; return n + l;",
        "const xs = []; xs.push(1); const ys = xs.map((x) => x); xs.push(2); const n: number = xs[0]; return n + ys.length;",
        "const xs = []; xs.push(1); xs.sort(); xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); const ys = xs.concat([2]); xs.push(3); const n: number = xs[0]; return n + ys.length;",
        "const xs = []; xs.push(1); const o = { xs }; xs.push(2); const n: number = xs[0]; return n + o.xs.length;",
    ]);
    // An element as a tag before a later write: `unknown`, no tag; after
    // every write, TypeScript's.
    let body = "const xs = []; xs.push((s: readonly string[]) => s.length); const k = xs[0]`a`; xs.push(() => 2); return k;";
    assert_eq!(
        found(&program(body)),
        [at("xs[0]", "This expression is not callable.")]
    );
    assert_kept(&[
        "const xs = []; xs.push((s: readonly string[]) => s.length); const k = xs[0]`a`; return k;",
    ]);
    // (Round 11's reviews.) An element called or a tag through
    // parentheses, `!` or a cast runs with the array as `this` too: before a
    // later write it holds the array (the later read is `unknown`); after
    // every write, TypeScript's. (A cast is the lowering's refusal either
    // way.)
    let typed = |message: &str| message.contains("unknown") || message.contains("not callable");
    for call in [
        "(xs[0])()",
        "xs[0]!()",
        "(xs[0] as () => number)()",
        "(xs[0] satisfies unknown)()",
        "(<() => number>xs[0])()",
        "(xs?.[0])!()",
        "(xs[0])`a`",
    ] {
        let body = format!(
            "const xs = []; xs.push(() => 1); const k = {call}; xs.push(() => 2); const m: () => number = xs[1]; return m();"
        );
        let errors = found(&program(&body));
        assert!(
            errors.contains(&at(
                "m",
                "Type 'unknown' is not assignable to type '() => number'."
            )) && errors
                .iter()
                .all(|(_, message)| typed(message)
                    || message.contains("cannot be checked at run time")),
            "{body}: {errors:#?}"
        );
        let body = format!(
            "const xs = []; xs.push(() => 1); xs.push(() => 2); const k = {call}; const m: () => number = xs[1]; return m();"
        );
        let errors = found(&program(&body));
        assert!(
            errors.iter().all(|(_, message)| !typed(message)),
            "{body}: {errors:#?}"
        );
    }
    // (Round 12's rust review.) Through an instantiation expression.
    let body = "const xs = []; xs.push(<T,>(a: T): T => a); const k = (xs[0]<number>)(1); xs.push(() => 2); const m: () => number = xs[1]; return m() + k;";
    let errors = found(&program(body));
    assert!(
        errors.contains(&at(
            "m",
            "Type 'unknown' is not assignable to type '() => number'."
        )),
        "{body}: {errors:#?}"
    );
    let body = "const xs = []; xs.push(<T,>(a: T): T => a); xs.push(<T,>(a: T): T => a); const k = (xs[0]<number>)(1); return k;";
    let errors = found(&program(body));
    assert!(
        errors
            .iter()
            .all(|(_, message)| !message.contains("unknown")),
        "{body}: {errors:#?}"
    );
    // (A reading member read as a value, beside the lowering's refusal.)
    // (Round 13.) Or handed to a call as its argument.
    let body = "const xs = []; xs.push(1); const g = (f: unknown) => typeof f; g(xs.indexOf); xs.push(2); const n: number = xs[0]; return n;";
    let errors = found(&program(body));
    assert!(errors.contains(&at("n", UNKNOWN_TO_NUMBER)), "{errors:#?}");
    let body = "const xs = []; xs.push(1); const f = xs.indexOf; xs.push(2); const n: number = xs[0]; return n + f(1);";
    let found = found(&program(body));
    assert!(found.contains(&at("n", UNKNOWN_TO_NUMBER)), "{found:#?}");
}

#[test]
fn a_use_after_every_write_keeps_typescripts_type() {
    // An escape, a `return` after the loop, a spread, a `for…of`, a
    // destructuring, an array made in each round of the loop around its
    // block-scoped declaration, a use in a `finally` after the `try`'s
    // writes, build-then-pass (D-882).
    assert_kept(&[
        "const xs = []; xs.push(1); keep(xs); const n: number = xs[0]; return n;",
        "const out = []; for (const x of [1, 2]) { out.push(x * 2); } return keep(out);",
        "const xs = []; xs.push(1); const ys = [...xs]; ys.push(2); for (const y of xs) { console.log(y); } const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); xs.push(2); const [first] = xs; const n: number = xs[0]; return n + first;",
        "const rs: number[][] = []; for (const r of [1, 2]) { const row = []; row.push(r); row.push(r * 2); rs.push(row); } return rs.length;",
        "const xs = []; try { xs.push(1); } finally { keep(xs); } const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); const o = { xs }; const t = `${xs}`; if (xs && typeof xs === \"object\") { console.log(o, t); } return xs[0];",
        "const xs = []; xs.push(1); xs.splice(0, 1); xs.sort(); const n: number = xs.reverse()[0]; return n;",
        "const xs = []; xs.push(1); const l = (xs).length + xs!.length; return l + keep(xs);",
        // (Round 12.) No marker: the right of an `=`, a shorthand's
        // default in a destructuring (read, not written).
        "const xs = []; xs.push(1); let ys: number[] = []; (ys = xs).push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); const o: { y?: number } = {}; let y = 0; ({ y = xs.length } = o); const n: number = xs[0]; return n + y;",
    ]);
    // (Round 12.) A comma's left is no marker (beside TypeScript's error
    // of an unused left operand).
    let body = "const xs = []; xs.push(1); const ys: number[] = []; (xs, ys).push(2); const n: number = xs[0]; return n;";
    let errors = found(&program(body));
    assert!(
        errors
            .iter()
            .all(|(_, message)| !message.contains("unknown")),
        "{body}: {errors:#?}"
    );
}

#[test]
fn a_use_before_a_write_holds_the_array() {
    // O-177 (b): an alias, an argument, a returned member's call, a stored
    // element, a write through a cast, each before a later write.
    for (body, error) in [
        (
            "const xs = []; xs.push(1); const ys: number[] = xs; xs.push(\"s\"); return ys[1];",
            at(
                "ys",
                "Type 'unknown[]' is not assignable to type 'number[]'.",
            ),
        ),
        (
            "const xs = []; xs.push(1); keep(xs); xs.push(\"s\"); return kept[1];",
            at(
                "xs",
                "Argument of type 'unknown[]' is not assignable to parameter of type 'number[]'.",
            ),
        ),
        (
            "const xs = []; xs.push(1); const ys = xs.sort(); xs.push(\"s\"); const n: number = ys[1]; return n;",
            at("n", UNKNOWN_TO_NUMBER),
        ),
        (
            "const xs = []; xs.push(1); const o = { a: xs }; xs.push(\"s\"); const n: number = o.a[1]; return n;",
            at("n", UNKNOWN_TO_NUMBER),
        ),
        (
            "const xs = []; xs.push(1); const all = [xs]; xs.push(\"s\"); const n: number = all[0][1]; return n;",
            at("n", UNKNOWN_TO_NUMBER),
        ),
        (
            "const xs = []; xs.push(1); (xs as unknown[]).push(\"s\"); xs.push(2); const n: number = xs[1]; return n;",
            at("n", UNKNOWN_TO_NUMBER),
        ),
    ] {
        assert_eq!(found(&program(body)), [error], "{body}");
    }
    // A later write of each kind after an escape.
    for body in [
        "const xs = []; xs.push(1); keep(xs); xs.unshift(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); keep(xs); xs[1] = 2; const n: number = xs[0]; return n;",
        "let xs = []; xs.push(1); keep(xs); xs = []; xs.push(2); const n: number = xs[0]; return n;",
    ] {
        assert!(held(&program(body)), "{body}: {:#?}", found(&program(body)));
    }
}

#[test]
fn a_use_in_a_loop_that_writes_the_array_holds_it() {
    // The loop's next round writes the array the use holds: a use after
    // the write in the source, in a loop around both that does not make a
    // new array each round (no loop around the declaration, a loop head's
    // declaration, a `var`'s).
    assert_held(&[
        "const xs = []; for (const i of [1, 2]) { xs.push(i); keep(xs); } const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); for (;;) { if (xs.length > 3) { xs.push(\"s\"); break; } keep(xs); } return kept[1];",
        "let t = 0; for (let xs = [], i = 0; i < 3; i++) { xs.push(i); t += keep(xs); } return t;",
        "const xs = []; xs.push(1); let t = 0; for (const v of xs) { t += v; if (xs.length < 2) { xs.push(\"s\"); } } return t;",
        // (Round 13.) The outermost loop around the use that does not make
        // a new array, not the innermost: its next round writes.
        "let t = 0; const xs = []; xs.push(1); for (const j of [1, 2]) { if (j > 1) { xs.push(\"s\"); } for (const k of [4]) { t += keep(xs) + k; } } return t + kept[1];",
        // Past a loop that makes a new array each round.
        "let t = 0; for (const i of [1, 2]) { const xs = []; xs.push(i); for (const j of [1, 2]) { if (j > 1) { xs.push(\"s\"); } for (const k of [3]) { t += keep(xs) + k; } } } return t + kept[1];",
    ]);
    // (A `var`'s, beside the gate's error of the `var`.)
    let body =
        "let t = 0; for (const i of [1, 2]) { var ys = []; ys.push(i); t += keep(ys); } return t;";
    let found = found(&program(body));
    assert!(
        found.contains(&at(
            "ys",
            "Argument of type 'unknown[]' is not assignable to parameter of type 'number[]'."
        )),
        "{found:#?}"
    );
    // The negative: a loop around the block-scoped declaration, a loop of
    // no write, a loop that reads it only.
    assert_kept(&[
        "let t = 0; for (const i of [1, 2]) { const ys = []; ys.push(i); t += keep(ys); } return t;",
        "const xs = []; xs.push(1); let t = 0; for (const i of [1, 2]) { t += keep(xs) + i; } return t;",
        "const xs = []; xs.push(1); let t = 0; for (const v of xs) { t += v + xs.length; } return t;",
        // (Round 13.) A loop inside the one that makes a new array, of no
        // write.
        "let t = 0; for (const i of [1, 2]) { const xs = []; xs.push(i); for (const j of [3]) { t += keep(xs) + j; } } return t;",
    ]);
}

#[test]
fn a_use_before_a_finallys_write_holds_the_array() {
    // A `return` (or any use) in a `try` block or a `catch` whose `finally`
    // writes precedes the write in the source.
    for source in [
        "function f(): number[] { const xs = []; xs.push(1); try { return xs; } finally { xs.push(2); } }\nconsole.log(f());\n",
        "function f(): number[] { const xs = []; xs.push(0); try { throw new Error(\"e\"); } catch { return xs; } finally { xs.push(1); } }\nconsole.log(f());\n",
    ] {
        assert_eq!(
            found(source),
            [at(
                "return",
                "Type 'unknown[]' is not assignable to type 'number[]'."
            )],
            "{source}"
        );
    }
    // The negative: a `try` of no write in its `finally`.
    let source = "function f(): number[] { const xs = []; xs.push(0); try { return xs; } finally { console.log(1); } }\nconsole.log(f());\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_use_in_a_case_test_runs_at_the_switchs_start() {
    // Every `case` test runs before the clauses' bodies, a `default`'s
    // written above it too.
    let keep =
        "let kept: number[] = [];\nfunction keep(a: number[]): number { kept = a; return 7; }\n";
    for body in [
        "const xs = []; xs.push(1); switch (k) { default: xs.push(\"s\"); break; case keep(xs): break; } const n: number = kept[1]; return n;",
        "const xs = []; xs.push(1); switch (k) { default: case 2: xs.push(\"s\"); break; case keep(xs): break; } const n: number = kept[1]; return n;",
    ] {
        let source =
            format!("{keep}function main(k: number): number {{ {body} }}\nconsole.log(main(3));\n");
        assert!(
            found(&source).contains(&at(
                "xs",
                "Argument of type 'unknown[]' is not assignable to parameter of type 'number[]'."
            )),
            "{body}: {:#?}",
            found(&source)
        );
    }
    // The negative: a `case` test's use in a switch after every write.
    let source = format!(
        "{keep}function main(k: number): number {{ const xs = []; xs.push(1); switch (k) {{ case keep(xs): break; default: break; }} const n: number = xs[0]; return n; }}\nconsole.log(main(3));\n"
    );
    assert_eq!(found(&source), []);
}

// ---------------------------------------------------------------------
// D-884: the forms the past rounds found unsound are held
// ---------------------------------------------------------------------

#[test]
fn every_form_the_past_rounds_found_unsound_is_held() {
    assert_held(&[
        // Round 1: a write the walk does not see before a seen one; an
        // array a variable typed by its assignments holds.
        "const a = []; a.splice(0, 0, \"s\"); a.push(1); const n: number = a[0]; return n;",
        "const a = []; a.fill(\"s\" as never); a.push(1); const n: number = a[0]; return n;",
        "const a = []; (a.push)(\"s\"); a.push(1); const n: number = a[0]; return n;",
        "const a = []; a.push!(\"s\"); a.push(1); const n: number = a[0]; return n;",
        "const a = []; (a[0]) = \"s\"; a.push(1); const n: number = a[0]; return n;",
        "let x; x = []; const add = () => { x.push(\"s\"); }; x.push(2); add(); const n: number = x[1]; return n;",
        "let x = null; x = []; const add = () => { x.push(\"s\"); }; x.push(2); add(); const n: number = x[1]; return n;",
        "let x; x = []; const y = x; y.push(\"s\"); x.push(5); const n: number = x[0]; return n;",
        // Round 2: an immediately invoked function's `return`, a
        // destructuring assignment's value, a tagged template's
        // substitution; compound element writes, hidden self members.
        "const xs = []; xs.push(1); const ys = (() => { return xs; })(); xs.push(\"s\"); const n: number = ys[1]; return n;",
        "let x; x = []; x.push(1); const ys = (() => { return x; })(); x.push(\"s\"); const n: number = ys[1]; return n;",
        "const xs = []; xs.push(1); let a = 0; const ys = ([a] = xs); xs.push(\"s\"); const n: number = ys[1]; return n + a;",
        "const a = []; a[0] += \"s\"; a.push(1); const n: number = a[0]; return n;",
        "const a = []; a[0] ||= \"s\"; a.push(1); const n: number = a[0]; return n;",
        "const a = []; (a.sort)(); a.push(1); const n: number = a[0]; return n;",
        "const a = []; const b = a.copyWithin(0, 1); a.push(1); const n: number = a[0]; return n + b.length;",
        // Round 3: a write into the array a self member returns.
        "const xs = []; xs.sort().push(\"s\"); xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.reverse()[0] = \"s\"; xs.push(1); const n: number = xs[0]; return n;",
        // Round 4: a member called by its key or as a tag; an escape in an
        // immediately invoked function's arguments; a write after its
        // operands.
        "const xs = []; xs[\"push\"](\"s\"); xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; const k = \"unshift\"; xs[k](\"s\"); xs.push(1); const n: number = xs[0]; return n;",
        "const xs = []; xs.push`s`; xs.push(1); const n: number = xs[1]; return n;",
        "const xs = []; xs.push(1); const ys = ((a: number[]) => { xs.push(\"s\"); return a; })(xs); const n: number = ys[1]; return n;",
        "const xs = []; xs.push(1); xs[1] = keep(xs); return kept[1];",
        // Round 5: a `for…of` while its body writes; a shorthand's default;
        // an instantiation expression.
        "const xs = []; xs.push(1); let t = 0; for (const v of xs.sort()) { t += v; if (xs.length < 2) { xs.push(\"s\"); } } return t;",
        "const xs = []; xs.push(1); let a: number[] = [0]; const o: { a?: number[] } = {}; ({ a = xs } = o); xs.push(\"s\"); const n: number = a[1]; return n;",
        "const xs = []; xs.push(1); const g = (keep(xs), <T,>(v: T): T => v)<number>; xs.push(\"s\"); const n: number = kept[1]; return n + g(1);",
        // Round 6: a `for…of` head's default; a hand-on (row
        // `evolving-array-handed-on`, closed by D-884).
        "const xs = []; xs.push([1]); xs.push([]); let t = 0; for (const [a = (xs.push([\"s\"]), 0)] of xs) { const n: number = a; t += n; } return t;",
        "const xs = []; xs.push(1); let t = 0; for (const x of xs.values()) { const n: number = x; t += n; if (xs.length < 2) xs.push(2); } return t;",
        "const xs = []; xs.push(1); let k: number[] = []; xs.forEach((x, i, arr) => { k = arr; }); xs.push(2); const n: number = k[1]; return n;",
        // Round 8: a logical assignment's value; a destructuring's default.
        "let xs = []; xs.push(1); const zs: number[] = (xs ||= []); xs.push(\"s\"); const n: number = zs[1]; return n;",
        "let xs = []; xs.push(1); const ys = (xs ??= []); ys.push(\"s\"); const n: number = xs[1]; return n;",
        "let xs = []; xs.push(1); (xs ||= []).splice(1, 0, \"s\"); const n: number = xs[1]; return n;",
        "const xs = []; xs.push(1); let ys: number[] = []; const [[b = (xs.push(\"s\"), 0)] = (ys = xs, [undefined])] = [undefined]; return ys[1] + b;",
        // Round 9: a write in a `case` test; a read whose key writes; a
        // read in a destructuring's pattern.
        "const xs = []; xs.push(1); switch (xs.length) { case (xs.push(\"s\"), 5): break; } const v = xs[1]; if (v === undefined) { return 0; } const n: number = v; return n;",
        "const xs = []; xs.push(1); const v = xs[(xs.push(\"s\"), 1)]; const n: number = v!; return n;",
        "const xs = []; xs.push(1); const none: number[] = []; const [a = xs[1]] = (xs.push(\"s\"), none); const n: number = a!; return n;",
        // Round 10: a self member's arguments that write; an assignment's
        // used value; a named or an optional-call immediately invoked
        // function.
        "const xs = []; xs.push(1); const v = xs.sort((xs.push(\"s\"), undefined))[1]; if (v !== undefined) { const n: number = v; return n; } return 0;",
        "let x; const ys = (x = []); x.push(1); const n: number = x[0]; return n + ys.length;",
        "const xs = []; xs.push(1); let r = 0; (function f(k: number): void { if (k > 0) { xs.push(\"s\"); return; } f(1); const v = xs[1]; if (v !== undefined) { const n: number = v; r = n; } })(0); return r;",
        "const xs = []; xs.push(1); let r = 0; ((k: number): void => { const v = xs[1]; if (v !== undefined) { const n: number = v; r = n + k; } })?.((xs.push(\"s\"), 0)); return r;",
    ]);
}

#[test]
fn d884_holds_forms_typescript_types_soundly() {
    // D-884's over-approximation (stated in row `no-evolving-any`): a form
    // off the lists is `unknown[]` though TypeScript's type is sound; the
    // program gets a type error, never a wrong run. Past tests asserted
    // TypeScript's type for each.
    assert_held(&[
        // A statement's test or operand before a later write.
        "const xs = []; xs.push(1); while (xs) { break; } xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); void xs; xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); if (xs) { console.log(1); } xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); console.log(typeof xs); xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); for (const k in xs) { console.log(k); } xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(1); const t = `${xs}`; xs.push(2); const n: number = xs[1]; return n + t.length;",
        "const xs = []; xs.push(1); let a = 0; [a] = xs; xs.push(2); const n: number = xs[1]; return n + a;",
        // A dropped self member's call, a `return` a later write follows in
        // the source only, a write through the receiver's parentheses.
        "const xs = []; xs.push(1); xs.sort(); xs.push(2); const n: number = xs[0]; return n;",
        "const xs = []; xs.push(0); if (kept.length > 9) { return keep(xs); } xs.push(1); return xs[0];",
        "const xs = []; (xs).push(\"s\"); xs.push(1); const s: string | number = xs[0]; return 1;",
        // An immediately invoked function's write, its return with no
        // later write.
        "const xs = []; (function (): void { xs.push(1); })(); (() => { xs.push(2); })(); const n: number = xs[1]; return n;",
        "const xs = []; xs.push(1); const ys = (function () { return xs; })(); const n: number = ys[0]; return n;",
        // A logical assignment of a dropped value.
        "let xs = []; xs.push(1); (xs ||= []).push(2); const n: number = xs[1]; return n;",
        // A member call that hands the array on before a later write.
        "const xs = []; xs.push(1); let a = 0; xs.reduce((s, x, i, arr) => { a = arr.length; return s; }, 0); xs.push(2); const n: number = xs[1]; return n + a;",
    ]);
}

#[test]
fn many_arrays_and_references_are_decided_in_linear_time() {
    // One walk of the file for every array declared empty in it, each
    // reference resolved through the scopes the walk keeps, and each
    // array's references, writes and uses sorted once.
    let timed = |count: usize| {
        let mut body = String::new();
        for index in 0..count {
            write!(
                body,
                "const a{index} = []; a{index}.push({index}); if (a{index}.length > 9) {{ a{index}.push(1); }} keep(a{index}); "
            )
            .unwrap();
        }
        body.push_str("return 0;");
        let start = Instant::now();
        let found = diagnostics(&program(&body));
        (start.elapsed(), found.len())
    };
    let (small, small_found) = timed(250);
    let (large, large_found) = timed(2_000);
    assert_eq!((small_found, large_found), (0, 0));
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} for 250, {large:?} for 2,000"
    );
    // One array of many references: writes, then own reads and uses in
    // one expression (the pin's flow walk of each is then one step).
    let one = |count: usize| {
        let mut body = String::from("const xs = []; ");
        for index in 0..50 {
            write!(body, "xs.push({index}); ").unwrap();
        }
        body.push_str("const all = [");
        for _ in 0..count {
            body.push_str("xs.length, xs[0], xs.indexOf(1), ...xs, ");
        }
        body.push_str("]; return keep(xs) + all.length;");
        let start = Instant::now();
        let found = diagnostics(&program(&body));
        (start.elapsed(), found.len())
    };
    let (small, small_found) = one(250);
    let (large, large_found) = one(2_000);
    assert_eq!((small_found, large_found), (0, 0));
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} for 250, {large:?} for 2,000"
    );
    // Deep blocks, each declaring an array and a shadowing name.
    let deep = |depth: usize| {
        let mut body = String::new();
        for index in 0..depth {
            write!(
                body,
                "{{ const a{index} = []; const b = {index}; a{index}.push(b); "
            )
            .unwrap();
        }
        for _ in 0..depth {
            body.push('}');
        }
        body.push_str(" return 0;");
        let start = Instant::now();
        let found = diagnostics(&program(&body));
        (start.elapsed(), found.len())
    };
    let (small, small_found) = deep(100);
    let (large, large_found) = deep(800);
    assert_eq!((small_found, large_found), (0, 0));
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} at depth 100, {large:?} at depth 800"
    );
}

// ---------------------------------------------------------------------
// The fallback (O-05) and the modules
// ---------------------------------------------------------------------

#[test]
fn a_variable_typed_by_its_assignments_is_held_by_the_same_criterion() {
    // An escape to a callee that keeps it before a later write.
    let body =
        "let x; x = []; x.push(1); keep(x); x.push(\"s\"); const n: number = x[1]; return n;";
    assert_eq!(
        found(&program(body)),
        [
            at(
                "x",
                "Argument of type 'unknown[]' is not assignable to parameter of type 'number[]'."
            ),
            at("n", UNKNOWN_TO_NUMBER)
        ]
    );
    // (Round 13.) Each initializer TypeScript types by its assignments:
    // none, `null`, `undefined`, through parentheses.
    for init in [
        "",
        " = null",
        " = undefined",
        " = (null)",
        " = (undefined)",
        " = ((undefined))",
    ] {
        let body = format!(
            "let x{init}; x = []; const add = () => {{ x.push(\"s\"); }}; x.push(2); add(); const n: number = x[1]; return n;"
        );
        let errors = found(&program(&body));
        assert!(
            errors.contains(&at("n", UNKNOWN_TO_NUMBER)),
            "{body}: {errors:#?}"
        );
        assert_kept(&[&format!(
            "let x{init}; x = []; x.push(1); keep(x); const n: number = x[0]; return n;"
        )]);
    }
    // The negative: the array the walk holds alone.
    assert_kept(&["let x; x = []; x.push(1); keep(x); const n: number = x[0]; return n;"]);
}

#[test]
fn a_read_the_flow_walk_cannot_type_is_the_fallback() {
    // O-05: an array never written is `unknown[]` at a read TypeScript
    // types `any[]` (TS7034, TS7005).
    let source = "function f(a: number[]): number { return a.length; }\nfunction main(): number { const xs = []; return xs.length + f(xs); }\nconsole.log(main());\n";
    assert_eq!(
        found(source),
        [at(
            "xs",
            "Argument of type 'unknown[]' is not assignable to parameter of type 'number[]'."
        )]
    );
    let source = "function main(): number { const xs = []; const ys: unknown[] = xs; return ys.length; }\nconsole.log(main());\n";
    assert_eq!(found(source), []);
    // A variable nothing assigns after its declaration holds its one value.
    for source in [
        "let b = null;\nfunction g() { return b; }\nconst n: null = g();\nconsole.log(n);\n",
        "let b;\nfunction g() { return b; }\nconst n: undefined = g();\nconsole.log(n);\n",
        "let b = undefined;\nfunction g() { return b; }\nconst n: undefined = g();\nconsole.log(n);\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
    // One something assigns is `unknown` (row
    // `evolving-variable-fallback`, O-186): not `null`, which it no longer
    // holds.
    let source = "let b = null;\nb = 5;\nfunction g() { return b; }\nconsole.log(g());\n";
    assert_eq!(found(source), []);
    let source = "let b = null;\nb = 5;\nfunction g() { return b; }\nconst n: null = g();\nconsole.log(n);\n";
    assert_eq!(
        found(source),
        [at("n", "Type 'unknown' is not assignable to type 'null'.")]
    );
}

#[test]
fn a_vars_fallback_keeps_typescripts_errors() {
    // (Round 1's behavior review.) The pin marks no assignment of a `var`,
    // so the one value it holds is not known: TS7034 and TS7005 stay
    // (beside the gate's error of the `var`).
    let source = "var v = null;\nv = 1;\nfunction g() { return v; }\nconst n: null = g();\nconsole.log(n);\n";
    let codes: Vec<String> = diagnostics(source)
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .filter(|message| message.contains("implicitly has"))
        .collect();
    assert_eq!(codes.len(), 2, "{codes:?}");
}

#[test]
fn a_parenthesized_null_is_the_one_value_too() {
    // `let b = (null)` is TypeScript's evolving variable as `let b = null`
    // is (`isNullOrUndefined` skips parentheses).
    let source =
        "let b = (null);\nfunction g() { return b; }\nconst n: null = g();\nconsole.log(n);\n";
    assert_eq!(found(source), []);
    let source =
        "let b = (null);\nfunction g() { return b; }\nconst n: undefined = g();\nconsole.log(n);\n";
    assert_eq!(
        found(source),
        [at(
            "n",
            "Type 'null' is not assignable to type 'undefined'."
        )]
    );
}

#[test]
fn an_element_write_the_walk_does_not_take_keeps_typescripts_errors() {
    // (Round 2's behavior review.) The walk takes `xs[k] = v` as the
    // array's write only of a key of a number type
    // (`getTypeAtFlowArrayMutation`): of another, the read there keeps the
    // pin's TS7034 and TS7005, as a later write would type the array alone.
    let errors = [
        at(
            "xs",
            "Variable 'xs' implicitly has type 'any[]' in some locations where its type cannot be determined.",
        ),
        at("xs", "Variable 'xs' implicitly has an 'any[]' type."),
    ];
    let body = "const xs = []; xs[\"0\"] = \"s\"; xs.push(1); const n: number = xs[0]; return n;";
    assert_eq!(found(&program(body)), errors);
    let source = "function main(k: `${number}`): number { const xs = []; xs[k] = \"s\"; xs.push(1); const n: number = xs[0]; return n; }\nconsole.log(main(\"0\"));\n";
    assert_eq!(found(source), errors);
    // A number key: the walk's write.
    let body = "const xs = []; xs[0] = 1; xs.push(2); const n: number = xs[0]; return n;";
    assert_eq!(found(&program(body)), []);
}

/// The messages of the package whose modules are `modules` (its root
/// `lib`), checked with every feature.
fn package_messages(modules: &[(&str, &str)]) -> Vec<String> {
    package_diagnostics(modules)
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

fn package_diagnostics(modules: &[(&str, &str)]) -> Vec<Diagnostic> {
    use submilli_front_end::{
        FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest, PackageSurface,
        Sources,
    };
    let mut sources = Sources::new();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let files: Vec<FileId> = modules
        .iter()
        .map(|(path, text)| sources.add(*path, *text).unwrap())
        .collect();
    let modules: Vec<PackageModule<'_>> = paths
        .iter()
        .zip(&files)
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    let result = submilli_tsc::FeaturedFrontEnd(Features::ALL).check_package(&PackageRequest {
        name: "@acme/p",
        root_module: &root,
        modules: &modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    });
    match result {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    }
}

#[test]
fn an_exported_array_is_held_by_the_modules_that_import_it() {
    // (Round 7's rust review.) An exported binding is written by an
    // importer no walk of its file sees.
    let importer = "import { xs, ys } from \"./a\";\nxs.push(\"s\");\nexport function f(): number { return ys[1]; }\n";
    for exporter in [
        "const xs = [];\nxs.push(1);\nexport const ys: number[] = xs;\nexport { xs };\n",
        "let xs = [];\nxs.push(1);\nexport const ys: number[] = xs;\nexport { xs as xs };\n",
        "let x;\nx = [];\nx.push(1);\nexport const ys: number[] = x;\nexport { x as xs };\n",
    ] {
        let messages = package_messages(&[("lib", importer), ("a", exporter)]);
        assert!(
            messages
                .iter()
                .any(|message| message.contains("'unknown[]'")),
            "{exporter}: {messages:#?}"
        );
    }
    // An array the module keeps to itself: the walk's own.
    let exporter = "const xs = [];\nxs.push(1);\nexport const ys: number[] = xs;\n";
    let importer = "import { ys } from \"./a\";\nexport function f(): number { return ys[0]; }\n";
    assert_eq!(
        package_messages(&[("lib", importer), ("a", exporter)]),
        Vec::<String>::new()
    );
}

#[test]
fn a_re_export_or_a_type_only_export_holds_no_local_array() {
    // (Round 8's reviews.) `export { xs } from "./b"` names `b`'s binding;
    // a type-only export exports no value.
    let other = "export const xs: number[] = [];\n";
    for tail in [
        "export { xs } from \"./b\";\n",
        "export { xs as ys } from \"./b\";\n",
        // (Round 12: an exported name of the array's spelling.)
        "const k = 1;\nexport { k as xs };\n",
        "export type { xs };\n",
        "export { type xs };\n",
    ] {
        let module =
            format!("const xs = [];\nxs.push(1);\nexport const m: number = xs[0];\n{tail}");
        let lib = "import { m } from \"./a\";\nexport function f(): number { return m; }\n";
        assert_eq!(
            package_messages(&[("lib", lib), ("a", &module), ("b", other)]),
            Vec::<String>::new(),
            "{tail}"
        );
    }
    // (Round 12.) An imported name of the array's spelling, before the
    // declaration: no reference.
    for head in [
        "import { xs as y } from \"./b\";\n",
        "import { type xs as z } from \"./b\";\n",
    ] {
        let module = format!(
            "{head}const xs = [];\nxs.push(1);\nexport const m: number = xs[0];\nexport const k = {};\n",
            if head.contains("type") {
                "0"
            } else {
                "y.length"
            }
        );
        let lib = "import { m } from \"./a\";\nexport function f(): number { return m; }\n";
        assert_eq!(
            package_messages(&[("lib", lib), ("a", &module), ("b", other)]),
            Vec::<String>::new(),
            "{head}"
        );
    }
}

#[test]
fn an_imported_variable_of_no_type_is_unknown_where_its_module_assigns_it() {
    // Row `evolving-variable-fallback` (O-186): the binding an import
    // names is the exporting module's `let`, which something there assigns.
    // An exported binding counts as assigned where nothing assigns it too,
    // as TypeScript marks it (`markNodeAssignments`, an export specifier).
    let importer = "import { b } from \"./a\";\nexport function f(): string { return b; }\n";
    for exporter in [
        "let b = null;\nb = \"a\";\nexport { b };\n",
        "let b = null;\nexport function set(): void { b = \"a\"; }\nexport { b as b };\n",
        "let b = null;\nexport { b };\n",
    ] {
        assert_eq!(
            package_messages(&[("lib", importer), ("a", exporter)]),
            ["Type 'unknown' is not assignable to type 'string'."],
            "{exporter}"
        );
    }
    // The note's repair is of the declaration's name, not the import's.
    let importer = "import { b as c } from \"./a\";\nexport const s: string = c;\n";
    let diagnostics = package_diagnostics(&[
        ("lib", importer),
        ("a", "let b = null;\nb = 1;\nexport { b };\n"),
    ]);
    let noted = format!("{diagnostics:?}");
    for text in [
        "`c` is declared with no type",
        "`let b: string | null = null`",
        "`b` is declared here with no type",
    ] {
        assert!(noted.contains(text), "{noted}");
    }
    // Narrowed by the importer's tests.
    let importer = "import { b } from \"./a\";\nexport function f(): string { const v = b; return typeof v === \"string\" ? v : \"\"; }\n";
    assert_eq!(
        package_messages(&[
            ("lib", importer),
            ("a", "let b = null;\nb = \"a\";\nexport { b };\n")
        ]),
        Vec::<String>::new()
    );
    // Read off the module's namespace, which no walk types: TypeScript
    // reads an `any` with no error.
    let exporter = "let b = null;\nb = 1;\nexport { b };\n";
    for (read, target) in [
        ("export const x: null = ns.b;", "null"),
        (
            "export function f(): { q: string } { return ns.b; }",
            "{ q: string; }",
        ),
        ("export function f(): string { return ns.b; }", "string"),
    ] {
        assert_eq!(
            package_messages(&[
                ("lib", &format!("import * as ns from \"./a\";\n{read}\n")),
                ("a", exporter)
            ]),
            [format!(
                "Type 'unknown' is not assignable to type '{target}'."
            )],
            "{read}"
        );
    }
    // By a key and in a pattern too, where the lowering reads no namespace
    // as a value yet.
    for read in [
        "export const x: null = ns[\"b\"];",
        "const { b } = ns;\nexport const x: null = b;",
        "export function g(): null { if (ns[\"b\"]) { return ns[\"b\"]; } return null; }",
    ] {
        let importer = format!("import * as ns from \"./a\";\n{read}\n");
        let messages = package_messages(&[("lib", &importer), ("a", exporter)]);
        assert_eq!(
            messages.first().map(String::as_str),
            Some("Type 'unknown' is not assignable to type 'null'."),
            "{messages:?}"
        );
    }
    // By a key of several names it is TypeScript's `any`, which the ban
    // rejects.
    let importer = "import * as ns from \"./a\";\nexport function g(k: \"b\" | \"c\"): null { return ns[k]; }\n";
    let exporter_of_two = "let b = null;\nb = 1;\nexport const c = 1;\nexport { b };\n";
    let messages = package_messages(&[("lib", importer), ("a", exporter_of_two)]);
    assert!(
        messages.iter().any(|message| message.contains("'any'")),
        "{messages:?}"
    );
    // Of a written type, and in a `const` that narrows it.
    for (read, exporter) in [
        (
            "export const x: number | null = ns.b;",
            "let b: number | null = null;\nb = 1;\nexport { b };\n",
        ),
        (
            "const v = ns.b;\nexport const x: number = typeof v === \"number\" ? v : 0;",
            exporter,
        ),
    ] {
        assert_eq!(
            package_messages(&[
                ("lib", &format!("import * as ns from \"./a\";\n{read}\n")),
                ("a", exporter)
            ]),
            Vec::<String>::new(),
            "{read}"
        );
    }
}
