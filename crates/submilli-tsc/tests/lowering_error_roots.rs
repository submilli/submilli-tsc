//! Errors left of the full lowering, through the API (INT-076, D-517): in
//! a program with errors, the checker's diagnostics come unchanged and the
//! lowering adds none of its own where an error is their root (INT-026);
//! a construct refused for its own reasons is still reported beside them.
//! And the programs whose pin error a suppression directive hid, which
//! hides nothing in `submilli` mode (row `suppression-directives`): an
//! interface that extends itself lowers as TypeScript resolves it, with no
//! base (I-382); an import of a module no package is is the pin's error
//! (I-384).
//! And the rule of row `circular-pattern-read` (O-171, `pattern_rules`,
//! STC0039), after the check in `submilli` mode.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedTypeDecl;
use submilli_front_end::{FileId, TypedAst};

const FILE: FileId = FileId(4);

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

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(at, message)| ((*at).to_string(), (*message).to_string()))
        .collect()
}

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

// ---------------------------------------------------------------------
// A read of a name whose declaration holds an error (I-200, I-264, I-366)
// ---------------------------------------------------------------------

#[test]
fn a_value_typed_through_an_implicit_any_adds_no_error_of_the_lowerings() {
    // The checker's TS7006 alone: the types derived from the parameter's
    // `any` are the error's, wherever the value goes (an object's member,
    // a call's callee, an operator's operand), through other names too.
    for (source, at) in [
        (
            "const f = function (x) { return x; };\nconst o = { f };\nfunction main(): void {}\n",
            "x",
        ),
        (
            "const o = { f: (x) => x };\nfunction main(): void {\n  o.f(1);\n}\n",
            "x",
        ),
        (
            "let t = 1;\nconst f = (x) => x;\nfunction main(): void {\n  t = t + f(1);\n}\n",
            "x",
        ),
        // Through another name, and a function declaration's parameter.
        (
            "const f = (x) => x;\nconst g = f;\nconst o = { g };\nfunction main(): void {}\n",
            "x",
        ),
        (
            "function g(x) {\n  return x;\n}\nconst o = { g };\nfunction main(): void {}\n",
            "x",
        ),
        (
            "function h(x): number {\n  const o = { x };\n  return 1;\n}\nfunction main(): void {}\n",
            "x",
        ),
        // A function of no written return type that returns such a value,
        // read where its result goes; a method's, through its local.
        (
            "const f = (x) => x;\nfunction g() {\n  return f(1);\n}\nfunction main(): void {\n  const r = g();\n}\n",
            "x",
        ),
        (
            "class C {\n  m() {\n    const g = (x) => x;\n    return g(1);\n  }\n}\nfunction main(): void {\n  const r = new C().m();\n}\n",
            "x",
        ),
        // A pattern the checker rejects, whose names are `any`.
        (
            "const [a, b] = 5 as number;\nconst o = { a, b };\nfunction main(): void {}\n",
            "[a, b]",
        ),
        // A pattern's name, read by another name's default.
        (
            "function id<T>(x: T): T {\n  return x;\n}\nconst [[s], t = id(s)] = id([[\"x\"]]);\nfunction main(): void {}\n",
            "s",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}\n{found:#?}");
        assert!(
            found[0].1.contains("implicitly") || found[0].1.contains("iterator"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_construct_whose_reads_hold_no_error_is_refused_beside_the_errors() {
    // An `any` written elsewhere is no derived type: its own error, row
    // `any-ban`'s (STC0065, PRF-015), stays beside the other, and the
    // lowering adds no refusal of it.
    let source = "const f = (x) => x;\nconst z: any = 1;\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "any",
                "The type 'any' is excluded from this language profile."
            )
        ])
    );
    // A function's body, or the value of a variable of a written type, is
    // no part of the type of what it declares: an error there is no root
    // of a construct that reads the name.
    let tail = "const z = [g(), 1 as unknown as symbol];\nfunction main(): void {}\n";
    // An error at a plain name that is no implicit `any` (a property not
    // definitely assigned) is no part of its type either.
    let source = "class K {\n  d: () => number;\n}\nconst g = new K().d;\nconst z = [g(), 1 as unknown as symbol];\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            (
                "d",
                "Property 'd' has no initializer and is not definitely assigned in the constructor."
            ),
            (
                "[g(), 1 as unknown as symbol]",
                &not_lowered("the type `(number | symbol)[]`")
            ),
        ])
    );
    // A local of a function's body that its result does not read is no
    // part of the function's type: the member's refusal stays.
    let source = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(n: number): U {\n  return { includes: (k: string) => [k] };\n}\nfunction g() {\n  const y = (z) => z;\n  return h(1);\n}\nfunction main(): void {\n  const b = g().includes(\"k\");\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].0, "z", "{found:#?}");
    assert_eq!(found[1].0, "g().includes", "{found:#?}");
    // A read inside an operator's operand that is not `any` is the
    // operand's own (D-235): the operator's error stays (since PRF-003
    // row `generic-arithmetic-kind`'s STC0071, which covers the
    // lowering's refusal).
    let source = "const f = (x) => x;\nfunction h<T extends number | bigint>(a: T, b: T): unknown {\n  return (f(1) ? a : a) * b;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "(f(1) ? a : a) * b",
                "TypeScript types '*' of 'T' and 'T' as 'number', though a value may be a bigint; this is excluded from this language profile."
            ),
        ])
    );
    // The body of an arrow function or of a literal's method that writes
    // its return type is no part of the type of what holds it.
    for (declaration, read) in [
        (
            "const f = (): number => {\n  const q: number = \"s\";\n  return 1;\n};\n",
            "f()",
        ),
        (
            "const o = {\n  k: 1,\n  m(): number {\n    const q: number = \"s\";\n    return 1;\n  },\n};\n",
            "o.k",
        ),
    ] {
        // (A union's member the lowering refuses; the operator of a
        // bigint bound is row `generic-arithmetic-kind`'s error since
        // PRF-003, after the check.)
        let source = format!(
            "{declaration}interface G {{ includes<V>(k: V): V[] }}\ninterface H {{ includes(k: string): readonly unknown[] }}\ntype U = G | H;\nfunction h(u: U): unknown {{\n  return ({read} ? u : u).includes(\"k\");\n}}\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "q", "{found:#?}");
        assert_eq!(
            found[1].0,
            format!("({read} ? u : u).includes"),
            "{found:#?}"
        );
    }
    for (declaration, at, error) in [
        (
            "function g(): number {\n  const b: number = \"x\";\n  return 1;\n}\n",
            "b",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "function g() {\n  const b: number = \"x\";\n  return 1;\n}\n",
            "b",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "const v: () => number = () => {\n  const b: number = \"x\";\n  return 1;\n};\nconst g = v;\n",
            "b",
            "Type 'string' is not assignable to type 'number'.",
        ),
    ] {
        let source = format!("{declaration}{tail}");
        assert_eq!(
            located(&source),
            pairs(&[
                (at, error),
                (
                    "[g(), 1 as unknown as symbol]",
                    &not_lowered("the type `(number | symbol)[]`")
                ),
            ]),
            "{source}"
        );
    }
}

#[test]
fn a_read_of_a_literal_whose_arrow_function_declares_this_is_the_errors() {
    // I-264: TS2730 at the parameter; fixed, the program lowers.
    let source =
        "const o = { f: (this: unknown) => 1 };\nfunction main(): number {\n  return o.f();\n}\n";
    assert_eq!(
        located(source),
        pairs(&[(
            "this: unknown",
            "An arrow function cannot have a 'this' parameter."
        )])
    );
    assert!(located(&source.replace("this: unknown", "")).is_empty());
}

#[test]
fn a_class_of_duplicate_type_parameters_has_the_checkers_error_alone() {
    // I-366: TS2300 alone, for the class and for a method of its own; a
    // construct of a member's body refused for its syntax is still found.
    let duplicate = "Duplicate identifier 'T'.";
    assert_eq!(
        located("class A<T, T> {}\nfunction main(): void {}\n"),
        pairs(&[("T", duplicate)])
    );
    assert_eq!(
        located(
            "class A<T> {\n  m<T, T>(x: T): T {\n    return x;\n  }\n}\nfunction main(): void {\n  console.log(String(new A<number>().m(1)));\n}\n"
        ),
        pairs(&[("T", duplicate)])
    );
    let source = "class A<T, T> {\n  m(): number {\n    class L {}\n    return 1;\n  }\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("T", duplicate),
            (
                "class L {}",
                &not_lowered("the class `L` declared below the top level")
            ),
        ])
    );
    // Used where it is declared after it, by its statics, a static
    // accessor's write: the class is refused for its type parameters, the
    // error its root, and the tree of the rest stands (the validator
    // rejected it at the base: a later class undeclared, its statics no
    // globals).
    for source in [
        "class C<T, T> {}\nclass D {\n  v = 1;\n}\nfunction main(): void {\n  const d = new D();\n  const e: D | undefined = d;\n}\n",
        "class A<T, T> {\n  static x: number = 1;\n}\nfunction main(): void {\n  console.log(String(A.x));\n}\n",
        "class C<T, T> {\n  static barBack: string = \"\";\n  static get Bar(): string {\n    return C.barBack;\n  }\n  static set Bar(bar: string) {\n    C.barBack = bar;\n  }\n}\nfunction main(): void {\n  C.Bar = \"barv\";\n}\n",
        "class A<T, T> {\n  v = 1;\n}\nfunction main(): void {\n  const a = new A<number>();\n}\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].1, duplicate, "{source}\n{found:#?}");
    }
    // Searched with no walk: a parameter's reads, `this`, an accessor's
    // and a static block's are no refusals of their own.
    let source = "class A<T, T> {\n  static s = 1;\n  w = 2;\n  v: number = this.w;\n  f = () => this.v;\n  static {\n    console.log(String(this.s));\n  }\n  constructor(p: number) {\n    this.v = p;\n  }\n  m(x: number): number {\n    return x + 1;\n  }\n  get g(): number {\n    return this.v;\n  }\n  set g(v: number) {\n    this.v = v;\n  }\n}\nfunction main(): void {}\n";
    assert_eq!(located(source), pairs(&[("T", duplicate)]));
    // What each kind of member holds that the walk refuses for its syntax:
    // a default's class expression (a method's, a constructor's), a
    // constructor's `return` of a value (and not a method's), an
    // initializer's, a static block's.
    for (member, at, construct) in [
        (
            "m(x: unknown = class {}): number {\n    return 1;\n  }",
            "class {}",
            "a class expression",
        ),
        (
            "constructor(x: unknown = class {}) {}",
            "class {}",
            "a class expression",
        ),
        ("p = class {};", "class {}", "a class expression"),
        (
            "static {\n    class L {}\n  }",
            "class L {}",
            "the class `L` declared below the top level",
        ),
    ] {
        let source = format!("class A<T, T> {{\n  {member}\n}}\nfunction main(): void {{}}\n");
        assert_eq!(
            located(&source),
            pairs(&[("T", duplicate), (at, &not_lowered(construct))]),
            "{source}"
        );
    }
    let source = "class A<T, T> {\n  constructor() {\n    return this;\n  }\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(
        found,
        pairs(&[
            ("T", duplicate),
            (
                "return this;",
                &not_lowered("a `return` of a value in the constructor of the class `A`")
            ),
        ])
    );
    // Under a suppression directive, which hides nothing: the pin's
    // TS2300 alone, which covers the class, its uses through a subclass
    // and its statics.
    let source = "// @ts-ignore\nclass A<T, T> {\n  static x: number = 1;\n  v = 2;\n}\nclass B extends A<number> {\n  static z = A.x;\n}\nfunction main(): void {\n  console.log(String(A.x + B.z + new B().v));\n}\n";
    assert_eq!(
        located(source),
        pairs(&[("T", duplicate), ("// @ts-ignore", IGNORED)])
    );
}

#[test]
fn a_this_of_no_class_in_a_statement_an_error_covers_is_searched() {
    // The search of a covered statement meets a top-level `this`, of no
    // class (`receivers::report_this`): no internal failure (the corpus
    // sweep found one, `globalThisCapture.ts`), the refusal of `this`
    // outside a class beside the error.
    let source = "const g = this.x;\nfunction main(): void {}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal")),
        "{found:#?}"
    );
    assert_eq!(found[0].1, "Object is possibly 'undefined'.", "{found:#?}");
}

#[test]
fn a_member_of_a_refused_nested_class_is_rooted_at_its_refusal() {
    let _fields = common::asserting_fields();
    // I-369: the class's refusal alone (row `nested-classes`, EXT-001).
    for (source, at) in [
        (
            "class B { v = 3; }\nfunction f(): number {\n  class L extends B {}\n  return new L().v;\n}\nfunction main(): void {}\n",
            "class L extends B {}",
        ),
        (
            "class B<T> { v!: T; }\nfunction f(): number {\n  class L extends B<number> {}\n  const l = new L();\n  l.v = 3;\n  return l.v;\n}\nfunction main(): void {}\n",
            "class L extends B<number> {}",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at);
    }
    let source = "class B { v = 3; }\nfunction f(): number {\n  const L = class extends B {};\n  return new L().v;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("class extends B {}", &not_lowered("a class expression"))])
    );
}

// ---------------------------------------------------------------------
// An interface that inherits a refused member through a cycle (I-206)
// ---------------------------------------------------------------------

#[test]
fn an_interface_inheriting_a_refused_member_through_a_cycle_has_one_root() {
    // The base names the interface that extends it: they are built
    // together, and the member's error is the base's alone.
    let source = "interface Base {\n  isSym(x: unknown): x is symbol;\n  other(x: unknown): x is Derived;\n}\ninterface Derived extends Base {\n  n: number;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("x is symbol", &not_lowered("the type `symbol`"))])
    );
    // The base declared first, of no cycle: one error too (the base's).
    let source = "interface B {\n  m(x: unknown): x is symbol;\n}\ninterface I extends B {\n  n: number;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("x is symbol", &not_lowered("the type `symbol`"))])
    );
    // A generic base's member that names none of its type parameters:
    // the same type as the base declares it, one root.
    let source = "interface Base<T> {\n  isSym(x: unknown): x is symbol;\n  d?: Derived;\n}\ninterface Derived extends Base<number> {\n  n: number;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("x is symbol", &not_lowered("the type `symbol`"))])
    );
    // A member the base declares of its own type parameter, as the
    // extending interface's type argument instantiates it: no member of
    // the base as it is, and the extending interface's own error, at its
    // `extends` clause, beside the base's.
    let source = "interface Base<T> {\n  isT(x: unknown): x is (T extends number ? symbol : string);\n  other(): Derived;\n}\ninterface Derived extends Base<number> {\n  n: number;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            (
                "x is (T extends number ? symbol : string)",
                &not_lowered("the type `T extends number ? symbol : string`")
            ),
            ("extends Base<number>", &not_lowered("the type `symbol`")),
        ])
    );
}

// ---------------------------------------------------------------------
// A matched call's own literal error beside a closure (I-251)
// ---------------------------------------------------------------------

#[test]
fn a_matched_calls_own_literal_error_keeps_the_closures_refusals() {
    // The literal's own errors (TS1117, TS18004, TS2352) are no failed
    // argument: the call matched, and its closure is lowered, whose
    // refusal comes beside the error.
    let declarations = "function f<T>(o: { a: T }, k: (x: T) => number): number {\n  return k(o.a);\n}\nfunction g<T>(o: T[], k: (x: T) => number): number {\n  return k(o[0]);\n}\n";
    for (call, at, error) in [
        (
            "f({ a: 1, a: 2 }, (x) => {\n    const z: number | symbol = 1;\n    return x;\n  })",
            "a",
            "An object literal cannot have multiple properties with the same name.",
        ),
        (
            "f({ a }, (x) => {\n    const z: number | symbol = 1;\n    return 1;\n  })",
            "a",
            "No value exists in scope for the shorthand property 'a'. Either declare one or provide an initializer.",
        ),
        (
            "g([1, 2 as string], (x) => {\n    const z: number | symbol = 1;\n    return 1;\n  })",
            "2 as string",
            "Conversion of type 'number' to type 'string' may be a mistake because neither type sufficiently overlaps with the other. If this was intentional, convert the expression to 'unknown' first.",
        ),
    ] {
        let source = format!("{declarations}function main(): void {{\n  {call};\n}}\n");
        let found = located(&source);
        assert_eq!(
            found,
            pairs(&[
                (at, error),
                (
                    "number | symbol",
                    &not_lowered("the type `number | symbol`")
                )
            ]),
            "{source}"
        );
    }
    // A failed argument the pin elaborates into the literal: the call
    // matched no signature, and its closure is searched for its syntax
    // alone (D-343).
    let source = format!(
        "{declarations}function h(o: {{ a: number }}, k: (x: number) => number): number {{\n  return k(o.a);\n}}\nfunction main(): void {{\n  h({{ a: \"s\" }}, (x) => {{\n    const z: number | symbol = 1;\n    return x;\n  }});\n}}\n"
    );
    let found = located(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert_eq!(
        found[0].1,
        "Type 'string' is not assignable to type 'number'."
    );
}

// ---------------------------------------------------------------------
// Errors at a wrapper, at a modifier, at a union callee
// ---------------------------------------------------------------------

#[test]
fn an_error_at_a_callee_in_parentheses_or_a_cast_is_the_calls_root() {
    // I-436: TS2722 at the parentheses alone.
    let source = "type H = { at?: (i: number) => unknown };\nfunction t(x: { h: H } | undefined): unknown {\n  return (x?.h.at)(1);\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[(
            "(x?.h.at)",
            "Cannot invoke an object which is possibly 'undefined'."
        )])
    );
    // I-440: TS2352 at the cast alone.
    for target in ["(x: string) => string", "(x: string) => number"] {
        let source = format!(
            "class C {{\n  m(x: number): number {{\n    return x;\n  }}\n}}\nfunction main(): void {{\n  const c = new C();\n  console.log(String((c.m as ({target}))(\"s\")));\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].1.starts_with("Conversion of type"), "{found:#?}");
    }
    // A cast TypeScript rejects of a method used as a value, no callee:
    // the method read as a value stays refused beside the error (it is
    // refused once the cast is fixed).
    let source = "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): void {\n  const c = new C();\n  const f = c.m as ((x: string) => string);\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found[0].1.starts_with("Conversion of type"), "{found:#?}");
    assert_eq!(
        found[1],
        (
            "c.m".to_string(),
            not_lowered("the method `m` of the class `C` read as a value")
        )
    );
    // The method read as a value with no error around it is refused.
    let source = "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): void {\n  const c = new C();\n  const f = (c.m);\n}\n";
    assert_eq!(
        located(source),
        pairs(&[(
            "c.m",
            &not_lowered("the method `m` of the class `C` read as a value")
        )])
    );
}

#[test]
fn a_gates_error_at_a_modifier_is_the_statements_root() {
    // I-383: STC0032 alone, as without `export`.
    let declare = "`declare` is not allowed in a script";
    for source in [
        "export declare const d: number;\nfunction main(): number {\n  return 1;\n}\n",
        "export declare function g(): number;\nfunction main(): number {\n  return 1;\n}\n",
        "declare const d: number;\nfunction main(): number {\n  return 1;\n}\n",
    ] {
        assert_eq!(located(source), pairs(&[("declare", declare)]), "{source}");
    }
}

#[test]
fn a_call_of_a_union_typescript_cannot_call_has_its_error_alone() {
    // I-406: TS2349 alone; the rule of generic union callees (STC0036)
    // finds no call the runtime makes.
    for (source, at) in [
        (
            "function g(k: \"from\" | \"of\"): number[] {\n  return Array[k]([1, 2] as number[]);\n}\nfunction main(): void {}\n",
            "Array[k]",
        ),
        (
            "function one<T>(x: T): T[] {\n  return [x];\n}\nfunction two<T, U>(x: T[], y?: U): T[] {\n  return x;\n}\nfunction g(b: boolean): number[] {\n  const f = b ? one : two;\n  return f([1, 2] as number[]);\n}\nfunction main(): void {}\n",
            "f",
        ),
    ] {
        assert_eq!(
            located(source),
            pairs(&[(at, "This expression is not callable.")]),
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// Programs whose pin error a directive hides (I-382, I-384)
// ---------------------------------------------------------------------

/// The `extends` of each interface `typed_ast` declares, by its name.
fn interface_bases(typed_ast: &TypedAst) -> Vec<(String, usize)> {
    typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Interface(interface) => {
                Some((interface.name.name.clone(), interface.extends.len()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn an_interface_that_extends_itself_has_the_bases_typescript_resolves() {
    // TS2310, which no suppression directive hides: TypeScript resolves
    // no base that reaches back.
    for (source, bases, errors) in [
        (
            "// @ts-ignore\ninterface I extends I { a: number }\nfunction main(): void {\n  const i = { a: 1 } as I;\n  console.log(String(i.a));\n}\n",
            vec![("I".to_string(), 0)],
            vec!["I"],
        ),
        (
            "interface I { a: number }\n// @ts-ignore\ninterface I extends I { b: number }\nfunction main(): void {\n  const i = { a: 1, b: 2 } as I;\n  console.log(String(i.a + i.b));\n}\n",
            vec![("I".to_string(), 0)],
            vec!["I"],
        ),
        // `B` resolves `A` as its base; `A` none.
        (
            "// @ts-ignore\ninterface A extends B { a: number }\n// @ts-ignore\ninterface B extends A { b: number }\nfunction main(): void {\n  const i = { a: 1, b: 2 } as A;\n  console.log(String(i.a));\n}\n",
            vec![("A".to_string(), 0), ("B".to_string(), 1)],
            vec!["A", "B"],
        ),
    ] {
        let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
        let mut expected: Vec<(String, String)> = errors
            .iter()
            .map(|name| {
                (
                    (*name).to_string(),
                    format!("Type '{name}' recursively references itself as a base type."),
                )
            })
            .collect();
        expected.extend(
            errors
                .iter()
                .map(|_| ("// @ts-ignore".to_string(), IGNORED.to_string())),
        );
        assert_eq!(located(source), expected, "{source}");
        assert_eq!(interface_bases(&typed_ast), bases, "{source}");
    }
}

#[test]
fn an_import_of_a_module_no_package_is_is_the_pins_error() {
    // TS2307 covers the refusal, under a directive too, which hides
    // nothing (row `suppression-directives`).
    let not_found = "Cannot find module 'nope' or its corresponding type declarations.";
    let side_effect = "Cannot find module or type declarations for side-effect import of 'nope'.";
    for (statement, error) in [
        ("export * from \"nope\";", not_found),
        ("export { zz } from \"nope\";", not_found),
        ("import \"nope\";", side_effect),
        ("import { zz } from \"nope\";\nconsole.log(zz);", not_found),
    ] {
        let source =
            format!("// @ts-ignore\n{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        assert_eq!(
            located(&source),
            pairs(&[("\"nope\"", error), ("// @ts-ignore", IGNORED)]),
            "{source}"
        );
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        assert_eq!(located(&source), pairs(&[("\"nope\"", error)]), "{source}");
    }
    // A type-only import of it, and one whose names no value reads, are
    // erased (TypeScript's import elision, I-385), and load nothing: the
    // pin's error alone; an import of a prelude namespace from it is
    // forgiven (row `prelude-import-noop`).
    for statement in [
        "// @ts-ignore\nimport type { Zz } from \"nope\";",
        "// @ts-ignore\nimport { zz } from \"nope\";",
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        assert_eq!(
            located(&source),
            pairs(&[("\"nope\"", not_found), ("// @ts-ignore", IGNORED)]),
            "{source}"
        );
    }
    let source =
        "import { Temporal } from \"temporal\";\nfunction main(): number {\n  return 1;\n}\n";
    assert!(located(source).is_empty(), "{source}");
}

#[test]
fn a_class_implementing_an_aliased_object_type_lowers() {
    // Found by INT-076's rust review, round 3 (the base fails internally,
    // "a construct was refused for a declaration that has no error"): the
    // alias's object type is no interface the class lists.
    for alias in [
        "type T1 = { x: string };",
        "type T0 = { x: string };\ntype T1 = T0;",
    ] {
        let source = format!(
            "{alias}\nclass C1 implements T1 {{\n  x: string = \"\";\n}}\nfunction main(): void {{\n  console.log(new C1().x);\n}}\n"
        );
        assert!(located(&source).is_empty(), "{source}");
    }
    // A refused interface it implements is still the class's root.
    let source = "interface I {\n  s: symbol;\n}\nclass C1 implements I {\n  s = Symbol();\n}\nfunction main(): void {}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(_, message)| *message == not_lowered("the type `symbol`")),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// The rule of row `circular-pattern-read` (O-171)
// ---------------------------------------------------------------------

const CIRCULAR: &str = "is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value reaches a place of another type";

#[test]
fn a_circular_pattern_read_that_reaches_a_place_of_another_type_is_rejected() {
    // At the read, with its repair; the lowering's refusal is covered.
    let id = "function id<T>(x: T): T {\n  return x;\n}\n";
    for (pattern, at) in [
        ("const [s, t = id<{ k: number }>(s).k] = id([\"x\"]);", "s"),
        ("const [s, t = id<number>((s))] = id([\"x\"]);", "s"),
        // An object pattern, a parameter's pattern, an exported one.
        (
            "const { a, b = id<string>(a) } = id({ a: 5 } as { a: number; b?: string });",
            "a",
        ),
        ("export const [s, t = id<number>(s)] = id([\"x\"]);", "s"),
    ] {
        let source = format!("{id}{pattern}\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].message, format!("`{at}` {CIRCULAR}"));
        let start = usize::try_from(diagnostics[0].span.start).unwrap();
        let end = usize::try_from(diagnostics[0].span.end).unwrap();
        assert_eq!(&source[start..end], at, "{source}");
        assert_eq!(diagnostics[0].help.len(), 2);
        assert!(diagnostics[0].help[1].contains("annotate the pattern"));
    }
    // A read whose value an argument takes at its resolved type is sound:
    // no rule error, and it lowers (the plain read of its slot).
    for pattern in [
        "const [s, t = id(s)] = id([\"x\"]);",
        "const { a, b = id(a) } = id({ a: 5 } as { a: number; b?: number });",
    ] {
        let source = format!("{id}{pattern}\nfunction main(): void {{}}\n");
        assert!(located(&source).is_empty(), "{source}");
    }
    // A read in another place that takes its resolved type by
    // TypeScript's criterion there is sound too (INT-088, D-523, I-454):
    // no rule error, and it lowers (`lowering_generic_operators`).
    for read in ["s as string", "s + \"!\"", "s satisfies string", "s.length"] {
        let source = format!(
            "{id}export const [s, t = id({read})] = id([\"x\"]);\nfunction main(): void {{}}\n"
        );
        assert!(located(&source).is_empty(), "{source}");
    }
    // Annotated, the pattern's names have their types: nothing circular.
    // (Read-only: a mutable tuple relates `id`'s `[string]` invariantly,
    // rows `array-invariance`, O-20, and `index-variance`, O-47, PRF-020.)
    let source = format!(
        "{id}const [s, t = id<number>(s.length)]: readonly [string, number?] = id([\"x\"]);\nfunction main(): void {{}}\n"
    );
    assert!(located(&source).is_empty(), "{source}");
}

// ---------------------------------------------------------------------
// The error forms left of the full lowering (INT-094, D-557)
// ---------------------------------------------------------------------

const POSSIBLY_UNDEFINED: &str = "Cannot invoke an object which is possibly 'undefined'.";

/// A program of TS2722's forms: `g` calls `call` of `x: receiver`.
fn nullish_call_program(receiver: &str, call: &str) -> String {
    format!(
        "class A {{\n  f(): number {{\n    return 1;\n  }}\n}}\nclass B {{\n  f(): number {{\n    return 2;\n  }}\n}}\ninterface G {{ includes<V>(k: V): V[] }}\ninterface J {{ includes(k: string): readonly unknown[] }}\ninterface K {{ includes?(k: string): readonly unknown[] }}\ntype U = G | J;\ntype O = {{ has: (k: string) => boolean }} | {{ has: (k: string) => boolean; n: number }};\ntype H = {{ at?: (i: number) => unknown }};\nfunction g(x: {receiver}): unknown {{\n  return {call};\n}}\nfunction main(): void {{}}\n"
    )
}

#[test]
fn a_plain_call_of_a_chain_that_may_find_no_value_is_refused_as_its_fix_is() {
    // I-455: under TS2722 the call is lowered as its fix, `(…!)(…)`: what
    // that refuses is reported beside the error, what it lowers is not.
    let program = nullish_call_program;
    // The union's own refusal stays once the error is fixed: beside it.
    let (receiver, callee, member) = ("{ u: U } | undefined", "(x?.u.includes)", "x?.u.includes");
    let source = program(receiver, &format!("{callee}(\"a\")"));
    assert_eq!(
        located(&source),
        pairs(&[
            (callee, POSSIBLY_UNDEFINED),
            (
                member,
                &not_lowered(&format!(
                    "a call of `{member}`, a member some values of a union hold by name as a generic method"
                ))
            ),
        ]),
        "{source}"
    );
    // Its fix is refused too, by the rule of row
    // `generic-value-conversions` (O-141) at the call.
    let call = format!("{}!)(\"a\")", &callee[..callee.len() - 1]);
    let fixed = program(receiver, &call);
    let found = located(&fixed);
    assert!(
        matches!(found.as_slice(), [(at, message)]
            if *at == call && message.contains("which has the generic member")),
        "{fixed}\n{found:?}"
    );
    // The fix lowers: the error alone (I-436's `at?`, a member every value
    // has, two classes, two object types, one `Map`, a `Map` or a `Set`,
    // classes since SUB-489, told apart by class, D-444).
    for (receiver, call) in [
        (
            "{ u: Map<string, number> | Set<string> } | undefined",
            "(x?.u.has)(\"a\")",
        ),
        (
            "{ m?: Map<string, number> | Set<string> }",
            "(x.m?.has)(\"a\")",
        ),
        ("{ h: H } | undefined", "(x?.h.at)(1)"),
        (
            "{ h: { at: (i: number) => unknown } } | undefined",
            "(x?.h.at)(1)",
        ),
        ("{ u: A | B } | undefined", "(x?.u.f)()"),
        ("{ u: O } | undefined", "(x?.u.has)(\"a\")"),
        (
            "{ u: Map<string, number> } | undefined",
            "(x?.u.has)(\"a\")",
        ),
        (
            "{ u: Map<string, number> } | undefined",
            "((x?.u.has))(\"a\")",
        ),
    ] {
        let source = program(receiver, call);
        let callee = &call[..call.rfind('(').unwrap()];
        assert_eq!(
            located(&source),
            pairs(&[(callee, POSSIBLY_UNDEFINED)]),
            "{source}"
        );
    }
}

#[test]
fn a_plain_call_of_no_chain_is_the_calls_own_and_under_a_directive_the_errors() {
    let program = nullish_call_program;
    // Under a directive, which hides nothing (row
    // `suppression-directives`): the error alone, as without it.
    let source = "type H = { at?: (i: number) => unknown };\nfunction t(x: { h: H } | undefined): unknown {\n  // @ts-ignore\n  return (x?.h.at)(1);\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("(x?.h.at)", POSSIBLY_UNDEFINED),
            ("// @ts-ignore", IGNORED)
        ])
    );
    // No chain, a union's own refusal: beside the error, as its `!` fix
    // keeps it.
    let source = program("{ u: G | K }", "(x.u.includes)(\"a\")");
    assert_eq!(
        located(&source),
        pairs(&[
            ("(x.u.includes)", POSSIBLY_UNDEFINED),
            (
                "x.u.includes",
                &not_lowered(
                    "a call of `x.u.includes`, a member some values of a union hold by name as a generic method"
                )
            ),
        ])
    );
    // No chain: the call's own route, the error alone.
    for (receiver, call) in [
        ("{ h?: (i: number) => number }", "(x.h)(1)"),
        (
            "{ at?: (i: number) => number } | { at: (i: number) => number }",
            "(x.at)(1)",
        ),
    ] {
        let source = program(receiver, call);
        let callee = &call[..call.rfind('(').unwrap()];
        assert_eq!(
            located(&source),
            pairs(&[(callee, POSSIBLY_UNDEFINED)]),
            "{source}"
        );
    }
}

#[test]
fn a_type_written_through_a_refused_alias_is_rooted_at_the_alias() {
    // I-456: the alias's refusal alone, wherever the alias is used and in
    // whatever order.
    let refusal = not_lowered("the type `symbol`");
    for source in [
        "type S = symbol;\ninterface Base {\n  f(x: S): void;\n}\nfunction main(): void {}\n",
        "interface Base {\n  f(x: S): void;\n}\ntype S = symbol;\nfunction main(): void {}\n",
        "type S = symbol;\nfunction isS(x: unknown): x is S {\n  return typeof x === \"symbol\";\n}\nfunction main(): void {}\n",
        "type S = symbol;\ntype T = S;\nfunction f(x: T): void {}\nfunction main(): void {}\n",
        "type S = symbol;\nfunction f(x: S[]): void {}\nfunction g(x: S | number): void {}\nfunction main(): void {\n  const v: S | undefined = undefined;\n}\n",
        "function main(): void {\n  type S = symbol;\n  let v: S | undefined;\n}\n",
        "type S = symbol;\nfunction main(): void {\n  const v = 1 as unknown as S;\n  let w = undefined as S | undefined;\n}\n",
    ] {
        assert_eq!(located(source), pairs(&[("symbol", &refusal)]), "{source}");
    }
    // An alias that stood: a use refused for its own type is its own.
    let source = "type N = number;\nfunction f(x: N | symbol): void {}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("N | symbol", &not_lowered("the type `number | symbol`"))])
    );
}

#[test]
fn an_error_that_does_not_decide_a_declarations_type_roots_no_refusal_of_its_reads() {
    // I-457: an argument's error leaves the call at its declared type, so
    // the reads of what it initializes are refused as without the error.
    let union = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(n: number): U {\n  return { includes: (k: string) => [k] };\n}\n";
    let mismatch = "Argument of type 'string' is not assignable to parameter of type 'number'.";
    let source =
        format!("{union}const u = h(\"a\");\nfunction main(): void {{\n  u.includes(\"k\");\n}}\n");
    assert_eq!(
        located(&source),
        pairs(&[
            ("\"a\"", mismatch),
            (
                "u.includes",
                &not_lowered(
                    "a call of `u.includes`, a member some values of a union hold by name as a generic method"
                )
            ),
        ])
    );
    let source = format!(
        "{union}function k(n: number): number {{\n  return n;\n}}\nfunction g(p = k(\"a\")): U {{\n  return h(p);\n}}\nfunction main(): void {{\n  g().includes(\"k\");\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("\"a\"", mismatch),
            (
                "g().includes",
                &not_lowered(
                    "a call of `g().includes`, a member some values of a union hold by name as a generic method"
                )
            ),
        ])
    );
    let source = "function f(n: number): number {\n  return n;\n}\nconst x = f(\"a\");\nconst z = [x, 1 as unknown as symbol];\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("\"a\"", mismatch),
            (
                "[x, 1 as unknown as symbol]",
                &not_lowered("the type `(number | symbol)[]`")
            ),
        ])
    );
    // An argument's error inside a spread's operand: the spread's elements
    // are the call's.
    let source = "function k(n: number): number[] {\n  return [n];\n}\nconst xs = [...k(\"a\")];\nconst o = [xs, 1 as unknown as symbol];\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("\"a\"", mismatch),
            (
                "[xs, 1 as unknown as symbol]",
                &not_lowered("the type `(symbol | number[])[]`")
            ),
        ])
    );
    // An error that makes the value's type: the error alone (an
    // unresolved name, a missing member, a cast to an unresolved type).
    for (source, at) in [
        (
            "const u = nope;\nconst o = { u };\nfunction main(): void {}\n",
            "nope",
        ),
        (
            "const t = { a: 1 };\nconst u = t.b;\nconst o = { u };\nfunction main(): void {}\n",
            "b",
        ),
        (
            "const u = 1 as unknown as Nope;\nconst o = { u };\nfunction main(): void {}\n",
            "Nope",
        ),
        (
            "function g(p = nope) {\n  return p;\n}\nconst o = { g };\nfunction main(): void {}\n",
            "nope",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}\n{found:#?}");
    }
}

#[test]
fn a_derived_any_through_a_return_a_loop_head_an_evolving_let_or_a_generic_call_is_the_errors() {
    // I-458: the implicit `any` the error made, through the places it
    // reaches a construct by: the error alone.
    let f = "const f = (x) => x;\n";
    for body in [
        "for (const e of [f(1)]) {\n    const o = { e };\n  }",
        "for (const [e] of [[f(1)]]) {\n    const o = { e };\n  }",
        "let v;\n  v = f(1);\n  const o = { v };",
        "let v;\n  (v) = f(1);\n  const o = { v };",
        "const m = new Map([[1, f(1)]]);",
        "const r = [1, 2].map(() => f(1));",
    ] {
        let source = format!("{f}function main(): void {{\n  {body}\n}}\n");
        assert_eq!(located(&source), pairs(&[("x", IMPLICIT_ANY)]), "{source}");
    }
    // An error of the iteration of a value (TS2488) at a spread's operand
    // or a loop head's value: its elements' `any`, the error's.
    let iterated = "Type '5' must have a '[Symbol.iterator]()' method that returns an iterator.";
    for source in [
        "const n = 5;\nconst xs = [...n];\nconst o = { xs };\nfunction main(): void {}\n",
        "function main(): void {\n  const n = 5;\n  for (const e of n) {\n    const o = { e };\n  }\n}\n",
    ] {
        assert_eq!(located(source), pairs(&[("n", iterated)]), "{source}");
    }
    // `this` of an implicit `any`, returned from a body of no return
    // type; a closure returned so.
    let source =
        "function g() {\n  return this.x;\n}\nconst o = { g };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "this", "{found:#?}");
    let source =
        "function g() {\n  return (x) => x;\n}\nconst o = { g };\nfunction main(): void {}\n";
    assert_eq!(located(source), pairs(&[("x", IMPLICIT_ANY)]));
    // What the error does not reach is refused beside it: a generic call
    // whose type arguments are written, a loop over a value of no error, an
    // evolving `let` assigned a value of none, a returned value of a written
    // return type, an error not returned.
    let source = format!(
        "{f}function main(): void {{\n  const m = new Map<number, symbol>([[1, f(1)]]);\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "new Map<number, symbol>([[1, f(1)]])",
                // (A class's type argument since SUB-489, refused as
                // itself.)
                &not_lowered("the type `symbol`")
            ),
        ])
    );
    // A loop over a value of no error: its variable's refusal.
    let source = format!(
        "{f}function main(): void {{\n  for (const e of [1 as unknown as symbol]) {{\n    const w = f(1);\n  }}\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            ("e", &not_lowered("the type `symbol`")),
            (
                "[1 as unknown as symbol]",
                &not_lowered("the type `symbol[]`")
            ),
        ])
    );
    // An evolving `let` assigned a value of no error: its use's refusal.
    let source = format!(
        "{f}function main(): void {{\n  let v;\n  v = 1 as unknown as symbol;\n  const w = f(1);\n  const o = [v];\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            ("1 as unknown as symbol", &not_lowered("the type `symbol`")),
            ("[v]", &not_lowered("the type `symbol[]`")),
        ])
    );
    let source = format!(
        "{f}function g(): symbol {{\n  f(1);\n  return 1 as unknown as symbol;\n}}\nfunction main(): void {{}}\n"
    );
    let found = located(&source);
    assert_eq!(found.len(), 2, "{source}\n{found:#?}");
    assert_eq!(found[0], ("x".to_string(), IMPLICIT_ANY.to_string()));
    assert_eq!(found[1].1, not_lowered("the type `symbol`"), "{found:#?}");
    let source = "function g() {\n  const y = this.x;\n  return 1 as unknown as symbol;\n}\nfunction main(): void {\n  g();\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].0, "this", "{found:#?}");
    assert_eq!(found[1].1, not_lowered("the type `symbol`"), "{found:#?}");
}

#[test]
fn a_member_a_merged_interface_declares_of_a_refused_class_is_rooted_at_it() {
    let _fields = common::asserting_fields();
    // I-459: the class of duplicate type parameters is refused (covered
    // by TS2300), the interface merged with it too (O-73); the uses of
    // the interface's members are rooted at the class.
    let source = "class A<T, T> {\n  x!: T;\n  m(): number {\n    return 1;\n  }\n}\ninterface A<T, T> {\n  y: number;\n  n(): number;\n}\nfunction main(): void {\n  const a = new A<number, number>();\n  a.y;\n  a.n();\n  a.m();\n  a.x;\n}\n";
    let found = located(source);
    assert!(
        found.iter().all(|(_, message)| !message
            .contains("cannot lower a `PropertyAccessExpression`")
            && !message.contains("`a.")),
        "{found:#?}"
    );
    assert_eq!(
        found.last().unwrap().1,
        common::merged_with_class("A"),
        "{found:#?}"
    );
    // The interface declared before the class: the same.
    let source = "interface A<T, T> {
  y: number;
}
class A<T, T> {
  x!: T;
}
function main(): void {
  const a = new A<number, number>();
  a.y;
}
";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower a `PropertyAccessExpression`")),
        "{found:#?}"
    );
    // An accessor the interface declares: the same (INT-094's rust
    // review, round 9).
    let source = "class A<T, T> {\n  x!: T;\n}\ninterface A<T, T> {\n  get w(): number;\n}\nfunction main(): void {\n  const a = new A<number, number>();\n  a.w;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower a `PropertyAccessExpression`")),
        "{found:#?}"
    );
    // A setter declared before its getter, whose read takes the setter as
    // the member's first declaration: the same (round 10).
    let source = "class A<T, T> {\n  x!: T;\n}\ninterface A<T, T> {\n  set w(v: number);\n  get w(): number;\n}\nfunction main(): void {\n  const a = new A<number, number>();\n  const r = a.w;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower a `PropertyAccessExpression`")),
        "{found:#?}"
    );
    // A class that stood: the interface's refusal alone (the base's).
    let source = "class A {\n  x = 1;\n}\ninterface A {\n  y: number;\n}\nfunction main(): void {\n  const a = new A();\n  a.y;\n  a.x;\n}\n";
    assert_eq!(
        located(source),
        pairs(&[("A", &common::merged_with_class("A"))])
    );
}

#[test]
fn only_a_variable_the_checker_types_by_its_assignments_is_decided_by_them() {
    // I-458's evolving `let` is TypeScript's auto type
    // (`getTypeForVariableLikeDeclaration`): no annotation, no initializer
    // or one of `null` or `undefined`, no catch clause's. Each program has
    // TS7006 at `x`.
    let f = "const f = (x) => x;\n";
    // Auto typed: the error alone (an initializer of `null` or `undefined`
    // is of its own type, its slot `unknown`, I-485).
    for body in [
        "let v;\n  v = f(1);\n  const o = { v };",
        "let v = null;\n  v = f(1);\n  const o = { v };",
        "let v = undefined;\n  v = f(1);\n  const o = { v };",
    ] {
        let source = format!("{f}function main(): void {{\n  {body}\n}}\n");
        assert_eq!(located(&source), pairs(&[("x", IMPLICIT_ANY)]), "{source}");
    }
    // Not auto typed: the variable keeps its type, its uses' refusals stay.
    let source = format!(
        "{f}function main(): void {{\n  let v: symbol | undefined;\n  v = f(1);\n  const o = [v];\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "symbol | undefined",
                &not_lowered("the type `symbol | undefined`")
            ),
            ("[v]", &not_lowered("the type `(symbol | undefined)[]`")),
        ])
    );
    let source = format!(
        "{f}function main(): void {{\n  let v = 1 as unknown as symbol;\n  v = f(1);\n  const o = [v];\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            ("1 as unknown as symbol", &not_lowered("the type `symbol`")),
            ("[v]", &not_lowered("the type `symbol[]`")),
        ])
    );
}

#[test]
fn a_variable_the_checker_does_not_type_by_its_assignments_keeps_its_uses_refusals() {
    let f = "const f = (x) => x;\n";
    // A loop head's own variable, a catch clause's, a parameter, a member
    // target and a loop over a variable declared elsewhere: none is
    // decided by the assignment.
    for (body, refused) in [
        (
            "for (let v of [1 as unknown as symbol]) {\n    v = f(1);\n    const o = [v];\n  }",
            "[v]",
        ),
        (
            "try {\n  } catch (e) {\n    e = f(1);\n    const o = [e as symbol];\n  }",
            "[e as symbol]",
        ),
    ] {
        let source = format!("{f}function main(): void {{\n  {body}\n}}\n");
        let found = located(&source);
        assert_eq!(
            found[0],
            ("x".to_string(), IMPLICIT_ANY.to_string()),
            "{source}"
        );
        assert!(
            found.iter().any(|(at, _)| at == refused),
            "{source}\n{found:#?}"
        );
    }
    let source = format!(
        "{f}function g(p: number): number {{\n  p = f(1);\n  const o = [p, 1 as unknown as symbol];\n  return 1;\n}}\nfunction main(): void {{}}\n"
    );
    let found = located(&source);
    assert!(
        found
            .iter()
            .any(|(at, _)| at == "[p, 1 as unknown as symbol]"),
        "{found:#?}"
    );
    let source = format!(
        "{f}function main(): void {{\n  const o = {{ v: 1 as unknown as symbol }};\n  o.v = f(1);\n  const w = [o.v];\n}}\n"
    );
    let found = located(&source);
    assert!(found.iter().any(|(at, _)| at == "[o.v]"), "{found:#?}");
    let source = format!(
        "{f}function main(): void {{\n  let e: symbol | undefined;\n  for (e of [f(1)]) {{\n    const o = [e];\n  }}\n}}\n"
    );
    let found = located(&source);
    assert!(found.iter().any(|(at, _)| at == "[e]"), "{found:#?}");
    // An implicit `any[]` of an evolving array read (TS7005): the error's.
    let source = "function main(): void {\n  let x;\n  x = [];\n  let y = x;\n  x.push(5);\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower")),
        "{found:#?}"
    );
    // An evolving variable's read of the type a later assignment gives it
    // (TypeScript's flow type `symbol`): its refusal stays.
    let source = format!(
        "{f}function main(): void {{\n  let v;\n  v = f(1);\n  v = 1 as unknown as symbol;\n  const o = [v];\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            ("1 as unknown as symbol", &not_lowered("the type `symbol`")),
            ("[v]", &not_lowered("the type `symbol[]`")),
        ])
    );
}

#[test]
fn an_error_of_a_value_inside_a_body_decides_only_what_the_value_decides() {
    // An error in a loop head's value or an evolving `let`'s assignment
    // inside a body of no written return type marks the variables, not
    // the function: its own refusals stay beside the error.
    for body in [
        "for (const e of [nope]) {}",
        "let v;\n  v = nope;",
        "const v = nope;",
    ] {
        let source = format!(
            "function g() {{\n  {body}\n  return 1 as unknown as symbol;\n}}\nconst o = {{ g }};\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "nope", "{source}\n{found:#?}");
        assert!(
            found.iter().any(|(at, message)| at == "{ g }"
                && *message == not_lowered("the type `{ g: () => symbol; }`")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_error_under_a_value_of_a_declared_type_decides_nothing() {
    // F2 of INT-094's review: an error typed with the error type under a
    // call of a declared return type, a cast or a comma's left operand.
    let union = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(n: number): U {\n  return { includes: (k: string) => [k] };\n}\n";
    for initializer in ["h(nope)", "(nope, h(1))"] {
        let source = format!(
            "{union}const u = {initializer};\nfunction main(): void {{\n  u.includes(\"k\");\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "nope", "{source}\n{found:#?}");
        assert_eq!(
            found.last().unwrap(),
            &(
                "u.includes".to_string(),
                not_lowered(
                    "a call of `u.includes`, a member some values of a union hold by name as a generic method"
                )
            ),
            "{source}\n{found:#?}"
        );
    }
    let source = "const v = nope as unknown as symbol;\nconst o = [v];\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found[0].0, "nope", "{found:#?}");
    assert!(found.iter().any(|(at, _)| at == "[v]"), "{found:#?}");
    // A generic call whose type arguments the error infers: the error's.
    let source = "function id<T>(t: T): T {\n  return t;\n}\nconst u = id(nope);\nconst o = { u };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
}

#[test]
fn an_application_of_a_generic_alias_is_no_use_of_its_refusal() {
    // The instance is the checker's, refused for itself.
    let source = "type First<T extends unknown[]> = T extends [infer H, ...unknown[]] ? H : never;\nfunction f(x: First<[symbol, string]>): void {}\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        (
            "First<[symbol, string]>".to_string(),
            not_lowered("the type `symbol`")
        )
    );
    // Of an alias of a defaulted type parameter, written bare.
    let source = "type G<T = symbol> = T extends string ? symbol : T;\nfunction f(x: G): void {}\nfunction main(): void {}\n";
    let found = located(source);
    assert!(found.iter().any(|(at, _)| at == "G"), "{found:#?}");
    // A value written through the alias outside a type node (an object
    // literal's member of a cast to it) is a use of it too (I-482):
    // `lowering_roots_outside_the_walk`.
    let source =
        "type S = symbol;\nconst o = { k: 1 as unknown as S };\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("symbol", &not_lowered("the type `symbol`"))])
    );
    // A refused alias inside an application of the global scope's
    // generic, and a call's written type arguments: the alias's.
    for source in [
        "type S = symbol;\nfunction f(x: Array<S>): void {}\nfunction main(): void {}\n",
        "type S = symbol;\nfunction main(): void {\n  const m = new Map<string, S>();\n}\n",
    ] {
        assert_eq!(
            located(source),
            pairs(&[("symbol", &not_lowered("the type `symbol`"))]),
            "{source}"
        );
    }
}

#[test]
fn an_error_under_a_call_a_new_a_tag_or_a_cast_of_a_type_of_its_own_decides_nothing() {
    // INT-094's rust review, round 2: each node of a type of its own that
    // `covering`'s `declares_its_type` names, and a closure passed to one.
    let declared = "class K {\n  n = 1;\n  constructor(a: number) {}\n}\nfunction id<T>(t: T): T {\n  return t;\n}\nfunction tag(s: readonly string[], ...v: unknown[]): K {\n  return new K(1);\n}\n";
    for value in ["new K(nope)", "tag`${nope}`", "<K>nope", "id<K>(nope)"] {
        let source = format!(
            "{declared}const k = {value};\nconst o = [k, 1 as unknown as symbol];\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "nope", "{source}\n{found:#?}");
        assert_eq!(
            found.last().unwrap(),
            &(
                "[k, 1 as unknown as symbol]".to_string(),
                not_lowered("the type `(symbol | K)[]`")
            ),
            "{source}\n{found:#?}"
        );
    }
    let union = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\n";
    for closure in ["() => nope", "() => {\n  return nope;\n}"] {
        let source = format!(
            "{union}function h(g: () => number): U {{\n  return {{ includes: (k: string) => [k] }};\n}}\nconst u = h({closure});\nfunction main(): void {{\n  u.includes(\"k\");\n}}\n"
        );
        let found = located(&source);
        assert_eq!(
            found.last().unwrap(),
            &(
                "u.includes".to_string(),
                not_lowered(
                    "a call of `u.includes`, a member some values of a union hold by name as a generic method"
                )
            ),
            "{source}\n{found:#?}"
        );
    }
    // A comma's left operand in a computed property name: the name is `"k"`.
    let source = format!(
        "{union}function h(): U {{\n  return {{ includes: (k: string) => [k] }};\n}}\nconst o = {{ [(nope, \"k\")]: h() }};\nfunction main(): void {{\n  o.k.includes(\"a\");\n}}\n"
    );
    let found = located(&source);
    assert_eq!(
        found.last().unwrap(),
        &(
            "o.k.includes".to_string(),
            not_lowered(
                "a call of `o.k.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
}

#[test]
fn an_evolving_arrays_read_and_an_assignments_target_are_told_apart() {
    // A read of an evolving array of the `any` an error made: the error's.
    let f = "const f = (x) => x;\n";
    let source =
        format!("{f}function main(): void {{\n  let x;\n  x = [f(1)];\n  const o = {{ x }};\n}}\n");
    assert_eq!(located(&source), pairs(&[("x", IMPLICIT_ANY)]));
    // The target of an evolving variable's assignment is no read of it: a
    // refusal of the assignment's own value stays.
    let source = format!(
        "{f}interface G {{ includes<V>(k: V): V[] }}\ninterface H {{ includes(k: string): readonly unknown[] }}\ntype U = G | H;\nfunction h(): U {{\n  return {{ includes: (k: string) => [k] }};\n}}\nfunction main(): void {{\n  let v;\n  v = f(1);\n  (v = h()).includes(\"k\");\n}}\n"
    );
    assert_eq!(
        located(&source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "(v = h()).includes",
                &not_lowered(
                    "a call of `(v = h()).includes`, a member some values of a union hold by name as a generic method"
                )
            ),
        ])
    );
}

#[test]
fn a_call_of_a_chain_that_may_be_null_is_lowered_as_its_fix_too() {
    // TS2723 and TS2721: the error alone, as `(…!)()` lowers.
    for (receiver, callee, message) in [
        (
            "{ u: { f: (() => number) | null } } | undefined",
            "(x?.u.f)",
            "Cannot invoke an object which is possibly 'null' or 'undefined'.",
        ),
        (
            "{ f: (() => number) | null }",
            "(x?.f)",
            "Cannot invoke an object which is possibly 'null'.",
        ),
    ] {
        let source = format!(
            "function g(x: {receiver}): number {{\n  return {callee}();\n}}\nfunction main(): void {{}}\n"
        );
        assert_eq!(located(&source), pairs(&[(callee, message)]), "{source}");
    }
}

#[test]
fn a_type_a_cast_or_a_tag_writes_through_a_refused_alias_is_rooted_at_it() {
    // `<S>`, `satisfies S` (beside the cast's own `symbol`), a tag's written
    // type argument, and a local alias of a generic function's block.
    let refusal = not_lowered("the type `symbol`");
    for source in [
        "type S = symbol;\nconst w = <S>(1 as unknown);\nfunction main(): void {}\n",
        "type S = symbol;\nfunction tg<T>(s: readonly string[]): T[] {\n  return [];\n}\nconst w = tg<S>`a`;\nfunction main(): void {}\n",
        "function g<T>(t: T): void {\n  type L = symbol;\n  let v: L | undefined;\n}\nfunction main(): void {}\n",
    ] {
        assert_eq!(located(source), pairs(&[("symbol", &refusal)]), "{source}");
    }
    let source = "type S = symbol;\nconst w = (1 as unknown as symbol) satisfies S;\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("symbol", &refusal), ("1 as unknown as symbol", &refusal)])
    );
}

#[test]
fn a_value_an_assignment_or_a_called_closure_decides_counts_its_errors_wherever_it_is() {
    // INT-094's behavior fix check, round 3: the value an evolving
    // variable is assigned decides the variable under a call of a declared
    // return type, a cast or a comma's left operand too, and the callee of
    // such a call (a closure called where it is written) is no part of its
    // arguments. TS2488 alone in each: the fixed `[...[5]]` lowers.
    let h = "function h(x: unknown): number {\n  return 1;\n}\n";
    for body in [
        "const x = (() => [...5])();\n  const o = { x };",
        "const x = (function () {\n    return [...5];\n  })();\n  const o = { x };",
        "let v;\n  const n = h(v = [...5]);\n  const o = { v };",
        "let v;\n  const n = (v = [...5]) as unknown as number;\n  const o = { v };",
        "let v;\n  (v = [...5], 0);\n  const o = { v };",
    ] {
        let source = format!("{h}function main(): void {{\n  {body}\n}}\n");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "5", "{source}\n{found:#?}");
    }
    let source = "let v;\n(v = [...5], 0);\nconst o = { v };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    // A called closure's arguments are still the call's: an error there
    // decides nothing of the closure's declared result.
    let source = "const x = ((n: number) => 1 as unknown as symbol)(nope);\nconst o = [x];\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found[0].0, "nope", "{found:#?}");
    assert_eq!(
        found.last().unwrap(),
        &("[x]".to_string(), not_lowered("the type `symbol[]`")),
        "{found:#?}"
    );
}

#[test]
fn an_error_at_a_declaration_counts_where_its_value_decides_a_type() {
    // INT-094's rust review, round 3: an error at a declaration's own span
    // (TS18004 at a shorthand) counts in a value part that decides a type,
    // and not under a value of a declared type.
    let source = "const o = { nope };\nconst q = { o };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "nope", "{found:#?}");
    let source = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(n: number): U {\n  return { includes: (k: string) => [k] };\n}\nconst o = h({ nope } as unknown as number);\nfunction main(): void {\n  o.includes(\"k\");\n}\n";
    let found = located(source);
    assert_eq!(found[0].0, "nope", "{found:#?}");
    assert_eq!(
        found.last().unwrap(),
        &(
            "o.includes".to_string(),
            not_lowered(
                "a call of `o.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
}

#[test]
fn a_signature_decides_its_type_by_what_it_writes_and_a_property_by_its_value() {
    // A method signature's written type decides it: an error there is the
    // root of its uses (the return `any` the error makes).
    let source = "interface I {\n  m(): Nope;\n}\nconst i: I = { m() { return 1; } };\nfunction main(): void {\n  const r = i.m();\n  const o = [r];\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "Nope", "{found:#?}");
    // A signature of no written return type is of an implicit `any`: the
    // pin's TS7010, which no suppression directive hides, is the root of
    // its uses, beside an error of its type parameter's constraint and in
    // the fixed program (`type Nope = number;`) alike: no refusal of them.
    let signature = "interface I {\n  m<T extends\n    Nope>();\n}\nconst i: I = { m() { return 1; } };\nfunction main(): void {\n  const r = i.m();\n  const o = [r];\n}\n";
    let implicit = "'m', which lacks return-type annotation, implicitly has an 'any' return type.";
    assert_eq!(
        located(signature),
        pairs(&[
            ("m<T extends\n    Nope>();", implicit),
            ("Nope", "Cannot find name 'Nope'.")
        ])
    );
    assert_eq!(
        located(&format!("type Nope = number;\n{signature}")),
        pairs(&[("m<T extends\n    Nope>();", implicit)])
    );
    // An object literal's property decides by its value: an argument's
    // error under a call of a declared type decides nothing of it.
    let source = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(n: number): U {\n  return { includes: (k: string) => [k] };\n}\nconst i = { p: h(\"a\") };\nfunction main(): void {\n  i.p.includes(\"k\");\n}\n";
    let found = located(source);
    assert_eq!(found[0].0, "\"a\"", "{found:#?}");
    assert_eq!(
        found.last().unwrap(),
        &(
            "i.p.includes".to_string(),
            not_lowered(
                "a call of `i.p.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
}

#[test]
fn an_evolving_assignment_under_a_value_of_a_declared_type_decides_only_its_variable() {
    // INT-094's behavior fix check, round 4: the assigned value decides
    // `v`, not the declaration around a call or a cast of a type of its
    // own: `u.includes`'s refusal stays, as it does once `[...5]` is fixed.
    let union = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(): U {\n  return { includes: (k: string) => [k] };\n}\nfunction h2(x: unknown): U {\n  return { includes: (k: string) => [k] };\n}\nlet v;\n";
    for initializer in [
        "h2(v = [...5])",
        "(v = [...5]) as unknown as U",
        "h2(() => (v = [...5]))",
        "(v = [...5], h())",
    ] {
        let source = format!(
            "{union}const u = {initializer};\nfunction main(): void {{\n  u.includes(\"k\");\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "5", "{source}\n{found:#?}");
        assert_eq!(
            found.last().unwrap(),
            &(
                "u.includes".to_string(),
                not_lowered(
                    "a call of `u.includes`, a member some values of a union hold by name as a generic method"
                )
            ),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_evolving_arrays_read_is_the_errors_only_of_an_element_an_error_made() {
    // INT-094's rust review, round 4: a variable an error marked, read
    // later as an array of elements of the checker's own type: the read's
    // refusal stays.
    let source = "const f = (x) => x;\nfunction main(): void {\n  let v;\n  v = f(1);\n  v = [1 as unknown as symbol];\n  const o = [v];\n}\n";
    let found = located(source);
    assert_eq!(
        found.last().unwrap(),
        &("[v]".to_string(), not_lowered("the type `symbol[][]`")),
        "{found:#?}"
    );
}

#[test]
fn only_a_commas_left_operand_is_no_part_of_its_value() {
    // INT-094's rust review, round 4: a comma's right operand and another
    // operator's left operand are parts of the value they make.
    for source in [
        "const u = (0, [...5]);\nconst o = { u };\nfunction main(): void {}\n",
        "const u = [...5] || [];\nconst o = { u };\nfunction main(): void {}\n",
    ] {
        let found = located(source);
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
            "{source}\n{found:#?}"
        );
        assert!(
            found.iter().any(|(at, _)| at == "5"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn only_an_iterations_error_at_a_value_iterated_decides_its_elements() {
    // INT-094's rust review, round 3: an error of the iteration (TS2488)
    // at a spread's operand or a loop head's value makes its
    // elements `any`; any other error there (TS2448 of a use before its
    // declaration) does not, nor does an object spread, which iterates
    // nothing; nor an assignment's value, which is not iterated.
    for source in [
        "const n = 5;\nconst a = [...n];\nconst o = { a };\nfunction main(): void {}\n",
        "const n = 5;\nfunction main(): void {\n  for (const e of n) {\n    const p = { e };\n  }\n}\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "n", "{source}\n{found:#?}");
    }
    for (source, refused, construct) in [
        (
            "const o = { ...w };\nlet w = { a: 1 as unknown as symbol };\nconst p = [o.a];\nfunction main(): void {}\n",
            "[o.a]",
            "the type `symbol[]`",
        ),
        (
            "const o = [...w];\nlet w = [1 as unknown as symbol];\nconst p = [o[0]];\nfunction main(): void {}\n",
            "[o[0]]",
            "the type `symbol[]`",
        ),
        (
            "for (const e of w) {\n  const p = [e];\n}\nlet w = [1 as unknown as symbol];\nfunction main(): void {}\n",
            "[e]",
            "the type `symbol[]`",
        ),
        (
            "let v;\nconst z = (v = w);\nlet w = 1 as unknown as symbol;\nconst o = [z];\nfunction main(): void {}\n",
            "[z]",
            "the type `symbol[]`",
        ),
    ] {
        let found = located(source);
        assert_eq!(found[0].0, "w", "{source}\n{found:#?}");
        assert!(
            found
                .iter()
                .any(|(at, message)| at == refused && *message == not_lowered(construct)),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_calls_written_type_argument_through_a_refused_alias_is_rooted_at_it_and_no_other_declaration_is()
 {
    // INT-094's rust review, round 5: a call's written type argument is
    // rooted at the refused alias, as the global scope's `new Map<…, S>()`.
    let source = "type S = symbol;\nfunction mk<T>(): T[] {\n  return [];\n}\nfunction main(): void {\n  const w = mk<S>();\n}\n";
    assert_eq!(
        located(source),
        pairs(&[("symbol", &not_lowered("the type `symbol`"))])
    );
    // Only an alias is a type that its use is: a refused enum or interface
    // written in a union is refused at the union too, as without its own
    // refusal.
    for (source, union) in [
        (
            "enum E {\n  A = \"a\",\n  B = 1,\n}\nfunction f(x: E | symbol): void {}\nfunction main(): void {}\n",
            "E | symbol",
        ),
        (
            "interface I {\n  s: symbol;\n}\nfunction f(x: I | symbol): void {}\nfunction main(): void {}\n",
            "I | symbol",
        ),
    ] {
        let found = located(source);
        assert!(found.len() >= 2, "{source}\n{found:#?}");
        assert!(
            found
                .iter()
                .any(|(at, message)| at == union
                    && message.starts_with("this compiler cannot lower")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn only_a_closure_called_where_it_is_written_decides_its_calls_type_by_its_body() {
    // INT-094's rust review, round 5: a tag written as a closure decides
    // its template's type by what it returns, as a called closure does;
    // and one called through a conditional or a comma (the behavior fix
    // check, round 6: the signature the call resolved to is the closure's).
    for value in [
        "((s: readonly string[]) => [...5])`a`",
        "(c ? () => [...5] : () => [1])()",
        "(0, () => [...5])()",
    ] {
        let source = format!(
            "const c = Math.random() > 0.5;\nfunction main(): void {{\n  const x = {value};\n  const o = {{ x }};\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "5"),
            "{source}\n{found:#?}"
        );
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
            "{source}\n{found:#?}"
        );
    }
    // A callee whose signature writes its return type leaves the call at
    // it: the refusal of what reads it stays, as once `nope` is fixed.
    let classes = "class K {\n  n = 1;\n  constructor(a: number) {}\n}\nconst g1 = (n: number): K => new K(n);\nconst g2 = (n: number): K => new K(n);\n";
    for value in ["(nope ? g1 : g2)(1)", "new (nope ? K : K)(1)"] {
        let source = format!(
            "{classes}const k = {value};\nconst o = [k, 1 as unknown as symbol];\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "nope", "{source}\n{found:#?}");
        assert_eq!(
            found.last().unwrap(),
            &(
                "[k, 1 as unknown as symbol]".to_string(),
                not_lowered("the type `(symbol | K)[]`")
            ),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_error_beside_a_nullish_call_at_its_callee_covers_nothing_of_the_call() {
    // INT-094's rust review, round 5: TS2532 of the chain's `undefined`
    // beside TS2722 at `(x?.u.includes)`: the call is lowered as its fix, and
    // the union member's refusal stays, as in `(x?.u.includes!)("a")`.
    let source = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction g(x: { u: U } | undefined): unknown {\n  const r = (x?.u.includes)(\"a\");\n  return [r];\n}\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found[0].0, "(x?.u.includes)", "{found:#?}");
    assert!(
        found.iter().any(|(at, message)| at == "x?.u.includes"
            && *message == not_lowered("a call of `x?.u.includes`, a member some values of a union hold by name as a generic method")),
        "{found:#?}"
    );
}

#[test]
fn a_variable_of_an_empty_array_is_decided_by_its_assignments() {
    // INT-094's rust review, round 6: `let v = [];` is TypeScript's auto
    // array type, whose slot is `unknown[]` (INT-119, D-665). Each program
    // has TS7006 at `x`.
    let f = "const f = (x) => x;\n";
    let source = format!(
        "{f}function main(): void {{\n  let v = [];\n  v = f(1);\n  const o = {{ v }};\n}}\n"
    );
    assert_eq!(located(&source), pairs(&[("x", IMPLICIT_ANY)]));
    // Assigned a value of no error: its reads' refusals stay.
    let source = format!(
        "{f}function main(): void {{\n  let v = [];\n  v = f(1);\n  v = [1 as unknown as symbol];\n  const o = [v];\n}}\n"
    );
    let found = located(&source);
    assert_eq!(
        found.last().unwrap(),
        &("[v]".to_string(), not_lowered("the type `symbol[][]`")),
        "{found:#?}"
    );
}

#[test]
fn an_arrow_functions_expression_body_decides_it_only_where_it_writes_no_return_type() {
    // The guard audit before INT-094's round 7: an arrow function's
    // expression body is what it returns, whose error makes its type
    // where no return type is written; past a written one, it decides
    // nothing, and the refusal of what holds the function stays.
    let class = "class K {\n  n = 1;\n}\n";
    let source =
        format!("{class}const g = () => nope;\nconst o = {{ g }};\nfunction main(): void {{}}\n");
    assert_eq!(
        located(&source),
        pairs(&[("nope", "Cannot find name 'nope'.")])
    );
    let source = format!(
        "{class}const g = (): K => nope;\nconst o = [g, 1 as unknown as symbol];\nfunction main(): void {{}}\n"
    );
    let found = located(&source);
    assert_eq!(found[0].0, "nope", "{found:#?}");
    assert_eq!(
        found.last().unwrap(),
        &(
            "[g, 1 as unknown as symbol]".to_string(),
            not_lowered("the type `(symbol | (() => K))[]`")
        ),
        "{found:#?}"
    );
}

#[test]
fn only_the_closures_a_callee_is_decide_its_call_not_the_rest_of_the_callee() {
    // INT-094's behavior fix check, round 7: of a callee of no written
    // return type, a condition or a receiver decides nothing of the call's
    // type: `[x]`'s refusal stays, as once `nope` is fixed.
    let functions = "function f1(n: number) {\n  return 1 as unknown as symbol;\n}\nfunction f2(n: number) {\n  return 1 as unknown as symbol;\n}\nconst ob = { m(n: number) {\n  return 1 as unknown as symbol;\n} };\nconst ob2 = ob;\n";
    for value in ["(nope ? f1 : f2)(1)", "(nope ? ob : ob2).m(1)"] {
        let source = format!(
            "{functions}function main(): void {{\n  const x = {value};\n  const o = [x];\n}}\n"
        );
        let found = located(&source);
        assert_eq!(
            found.last().unwrap(),
            &("[x]".to_string(), not_lowered("the type `symbol[]`")),
            "{source}\n{found:#?}"
        );
    }
    // A closure of a written return type, and a comma's left operand,
    // decide nothing of the call: `[x]`'s refusal stays (INT-094's rust
    // fix check, round 7).
    let k = "class K {\n  n = 1;\n}\nconst c = Math.random() > 0.5;\n";
    for value in [
        "(c ? () => new K() : (): K => nope)()",
        "((() => new K()) ?? ((): K => nope))()",
        "((() => nope), () => new K())()",
    ] {
        let source = format!(
            "{k}function main(): void {{\n  const x = {value};\n  const o = [x, 1 as unknown as symbol];\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "nope"),
            "{source}\n{found:#?}"
        );
        assert_eq!(
            found.last().unwrap(),
            &(
                "[x, 1 as unknown as symbol]".to_string(),
                not_lowered("the type `(symbol | K)[]`")
            ),
            "{source}\n{found:#?}"
        );
    }
    // A conditional's condition, and the operand of a logical operator
    // TypeScript's type does not hold (a closure is never falsy or
    // nullish), decide nothing of the call: `[x]`'s refusal stays, as
    // once `[...5]` is fixed (INT-094's rust review, round 8).
    let symbols = "const g1 = (n: number) => 1 as unknown as symbol;\nconst g2 = (n: number) => 1 as unknown as symbol;\n";
    for value in [
        "((() => [...5]) ? g1 : g2)(1)",
        "((() => [...5]) && (() => 1 as unknown as symbol))()",
        "((() => 1 as unknown as symbol) || (() => [...5]))()",
        "((() => 1 as unknown as symbol) ?? (() => [...5]))()",
    ] {
        let source = format!(
            "{symbols}function main(): void {{\n  const x = {value};\n  const o = [x];\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "5"),
            "{source}\n{found:#?}"
        );
        assert_eq!(
            found.last().unwrap(),
            &("[x]".to_string(), not_lowered("the type `symbol[]`")),
            "{source}\n{found:#?}"
        );
    }
    // An assignment's right operand is the callee's value.
    let source = "const box = { f: () => [1] };\nfunction main(): void {\n  const x = (box.f = () => [...5])();\n  const o = { x };\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
        "{found:#?}"
    );
    // The closures of the operands of a logical operator its type holds
    // decide it: `||`'s left closure, `&&`'s right one, `||`'s right one
    // beside a left of no closure (whose callee's own refusal, of a type
    // the error made, is I-491's).
    for value in [
        "((() => [...5]) || (() => [1]))()",
        "((() => [1]) && (() => [...5]))()",
        "((c ? () => [1] : null) || (() => [...5]))()",
    ] {
        let source = format!(
            "const c = Math.random() > 0.5;\nfunction main(): void {{\n  const x = {value};\n  const o = {{ x }};\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "5"),
            "{source}\n{found:#?}"
        );
        assert!(
            found.iter().all(|(at, _)| at != "{ x }"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_iterations_error_at_a_value_of_a_declared_type_decides_its_elements() {
    // INT-094's rust review, round 7: TS2488 at a spread's operand or a
    // loop head's value that is a call or a cast of a declared type makes
    // the elements `any` all the same.
    let k = "function k(): number {\n  return 1;\n}\n";
    for body in [
        "const xs = [...k()];\n  const o = { xs };",
        "const xs = [...1 as number];\n  const o = { xs };",
        "for (const e of k()) {\n    const o = { e };\n  }",
    ] {
        let source = format!("{k}function main(): void {{\n  {body}\n}}\n");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    }
    // Under a call of a declared type around it, it decides nothing there.
    let source = format!(
        "{k}interface G {{ includes<V>(k: V): V[] }}\ninterface H {{ includes(k: string): readonly unknown[] }}\ntype U = G | H;\nfunction h(x: unknown): U {{\n  return {{ includes: (k: string) => [k] }};\n}}\nconst u = h([...k()]);\nfunction main(): void {{\n  u.includes(\"a\");\n}}\n"
    );
    let found = located(&source);
    assert_eq!(
        found.last().unwrap(),
        &(
            "u.includes".to_string(),
            not_lowered(
                "a call of `u.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
}

#[test]
fn a_declaration_under_a_value_of_a_declared_type_marks_nothing_around_it() {
    // INT-094's rust review, round 7: a closure's parameter default passed
    // to a call of a declared return type: `u.includes`'s refusal stays, as in
    // `h(() => nope)` and once `nope` is fixed.
    let source = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(c: (x?: number) => number): U {\n  return { includes: (k: string) => [k] };\n}\nfunction main(): void {\n  const u = h((x = nope) => 1);\n  u.includes(\"a\");\n}\n";
    let found = located(source);
    assert_eq!(found[0].0, "nope", "{found:#?}");
    assert_eq!(
        found.last().unwrap(),
        &(
            "u.includes".to_string(),
            not_lowered(
                "a call of `u.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
}

#[test]
fn a_logical_assignments_closure_decides_its_call_as_typescript_types_it() {
    // INT-094's rust review, round 9: of `??=`, `||=` and `&&=` the right
    // closure is the callee's value; the error in its body is the call's.
    for (declaration, operator) in [
        ("let g = null;", "??="),
        ("let g = null;", "||="),
        ("let g: () => any[] = () => [];", "&&="),
    ] {
        let source = format!(
            "function main(): void {{\n  {declaration}\n  const x = (g {operator} () => [...5])();\n  const o = {{ x }};\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "5"),
            "{source}\n{found:#?}"
        );
        assert!(
            found.iter().all(|(at, _)| at != "{ x }"),
            "{source}\n{found:#?}"
        );
    }
    // A right closure of a written return type decides nothing: `[x]`'s
    // refusal stays, as once `nope` is fixed.
    for operator in ["??=", "||=", "&&="] {
        let source = format!(
            "function main(): void {{\n  let g = (() => 1 as unknown as symbol) as (() => symbol) | undefined;\n  const x = (g {operator} (): symbol => nope)();\n  const o = [x];\n}}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(at, _)| at == "nope"),
            "{source}\n{found:#?}"
        );
        assert_eq!(
            found.last().unwrap(),
            &("[x]".to_string(), not_lowered("the type `symbol[]`")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_evolving_variables_read_typed_by_flow_keeps_its_refusal_beside_its_implicit_any() {
    // INT-094's behavior fix check, round 9: TS7034 at a captured evolving
    // variable decides no read the checker types by flow at a type no
    // error made: the read's refusal stays, as with `let k: U |
    // undefined;`. (A read of a type holding the error's `any` deeper,
    // `k = () => k; { k }`, is I-494's.)
    let union = "interface G { includes<V>(k: V): V[] }\ninterface H { includes(k: string): readonly unknown[] }\ntype U = G | H;\nfunction h(): U {\n  return { includes: (k: string) => [k] };\n}\n";
    let source = format!(
        "{union}function main(): void {{\n  let k;\n  function g() {{\n    return k;\n  }}\n  k = h();\n  k.includes(\"a\");\n}}\n"
    );
    let found = located(&source);
    assert_eq!(
        found.last().unwrap(),
        &(
            "k.includes".to_string(),
            not_lowered(
                "a call of `k.includes`, a member some values of a union hold by name as a generic method"
            )
        ),
        "{found:#?}"
    );
    let source = "function main(): void {\n  let k;\n  const g = () => k;\n  k = 1 as unknown as symbol;\n  const o = [k];\n}\n";
    let found = located(source);
    assert_eq!(
        found.last().unwrap(),
        &("[k]".to_string(), not_lowered("the type `symbol[]`")),
        "{found:#?}"
    );
}

#[test]
fn a_closures_error_inside_a_body_is_no_part_of_the_bodys_function() {
    // INT-094's rust review, round 10: a closure that declares nothing,
    // inside a body of no written return type, decides nothing of the
    // body's function: `g`'s and `[g()]`'s refusals stay, as with `() => 1`.
    for closure in ["() => nope", "() => {\n    return nope;\n  }"] {
        let source = format!(
            "function g() {{\n  [1].forEach({closure});\n  return 1 as unknown as symbol;\n}}\nconst x = [g()];\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found[0].0, "nope", "{source}\n{found:#?}");
        assert_eq!(
            found.last().unwrap(),
            &("[g()]".to_string(), not_lowered("the type `symbol[]`")),
            "{source}\n{found:#?}"
        );
    }
    // A returned closure is what the body returns: the error's.
    let source =
        "function g() {\n  return () => nope;\n}\nconst o = { g };\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
}

// ---------------------------------------------------------------------
// Time bounds
// ---------------------------------------------------------------------

#[test]
fn the_reads_of_names_whose_declarations_hold_errors_are_found_in_linear_time() {
    // A chain of names, each read by the next, the first of an implicit
    // `any`, each read inside a nested arrow function: every declaration
    // is marked once, and every read noted once. Four times the chain
    // costs about four times the time, not sixteen.
    let chain = |count: usize| {
        let mut source = String::from("const v0 = (x) => x;\n");
        for index in 1..count {
            let before = index - 1;
            writeln!(
                source,
                "const v{index} = () => [v{before}, (y: number) => y + 1];"
            )
            .unwrap();
        }
        let last = count - 1;
        writeln!(
            source,
            "const o = {{ v{last} }};\nfunction main(): void {{}}"
        )
        .unwrap();
        source
    };
    let timed = |count: usize| {
        let source = chain(count);
        let started = std::time::Instant::now();
        let found = located(&source);
        assert_eq!(found.len(), 1, "{found:#?}");
        started.elapsed()
    };
    let small = timed(4_000);
    let large = timed(16_000);
    assert!(
        large < small * 8 + std::time::Duration::from_secs(2),
        "{small:?} for 4,000 names, {large:?} for 16,000"
    );
}

#[test]
fn the_places_a_derived_any_reaches_and_the_uses_of_a_refused_alias_are_found_in_linear_time() {
    // Many evolving `let`s, loop heads and uses of a refused alias: each
    // pseudo-declaration is marked once, each type written walked once.
    let program = |count: usize| {
        let mut source =
            String::from("const f = (x) => x;\ntype S = symbol;\nfunction main(): void {\n");
        for index in 0..count {
            writeln!(
                source,
                "  let v{index};\n  v{index} = f({index});\n  for (const e{index} of [v{index}]) {{\n    const o{index} = {{ e{index} }};\n  }}\n  let s{index}: S | number[] | undefined;"
            )
            .unwrap();
        }
        source.push_str("}\n");
        source
    };
    let timed = |count: usize| {
        let source = program(count);
        let started = std::time::Instant::now();
        let found = located(&source);
        assert_eq!(found.len(), 2, "{:#?}", &found[..found.len().min(5)]);
        started.elapsed()
    };
    // Eight times the forms: about eight times the time (a quadratic walk
    // would take sixty-four).
    let small = timed(2_000);
    let large = timed(16_000);
    assert!(
        large < small * 16 + std::time::Duration::from_secs(1),
        "{small:?} for 2,000 forms, {large:?} for 16,000"
    );
}
