//! Errors left of the full lowering, through the API (INT-076, D-517): in
//! a program with errors, the checker's diagnostics come unchanged and the
//! lowering adds none of its own where an error is their root (INT-026);
//! a construct refused for its own reasons is still reported beside them.
//! And the programs whose pin error a suppression directive hides: an
//! interface that extends itself lowers as TypeScript resolves it, with no
//! base (I-382); an import of a module no package is is refused (I-384).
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
    // An `any` written elsewhere is no derived type: its refusal stays.
    let source = "const f = (x) => x;\nconst z: any = 1;\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[("x", IMPLICIT_ANY), ("any", &not_lowered("the type `any`"))])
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
    let source = "type U = Map<string, number> | { has: (k: string) => boolean };\nfunction h(n: number): U {\n  return new Map();\n}\nfunction g() {\n  const y = (z) => z;\n  return h(1);\n}\nfunction main(): void {\n  const b = g().has(\"k\");\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].0, "z", "{found:#?}");
    assert_eq!(found[1].0, "g().has", "{found:#?}");
    // A read inside an operator's operand that is not `any` is the
    // operand's own (D-235): the operator's refusal stays.
    let source = "const f = (x) => x;\nfunction h<T extends number | bigint>(a: T, b: T): unknown {\n  return (f(1) ? a : a) * b;\n}\nfunction main(): void {}\n";
    assert_eq!(
        located(source),
        pairs(&[
            ("x", IMPLICIT_ANY),
            (
                "(f(1) ? a : a) * b",
                &not_lowered("the operator `*` on `T` and `T`")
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
        let source = format!(
            "{declaration}function h<T extends number | bigint>(a: T, b: T): unknown {{\n  return ({read} ? a : a) * b;\n}}\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "q", "{found:#?}");
        assert_eq!(found[1].1, not_lowered("the operator `*` on `T` and `T`"));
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
    // I-264: TS2730 alone; fixed, the program lowers.
    let source =
        "const o = { f: (this: void) => 1 };\nfunction main(): number {\n  return o.f();\n}\n";
    assert_eq!(
        located(source),
        pairs(&[(
            "this: void",
            "An arrow function cannot have a 'this' parameter."
        )])
    );
    assert!(located(&source.replace("this: void", "")).is_empty());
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
    // Under a suppression directive that hides the pin's TS2300: the
    // class's planned refusal (PRF-002), its uses through a subclass and
    // its statics rooted at it.
    let source = "// @ts-ignore\nclass A<T, T> {\n  static x: number = 1;\n  v = 2;\n}\nclass B extends A<number> {\n  static z = A.x;\n}\nfunction main(): void {\n  console.log(String(A.x + B.z + new B().v));\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        not_lowered("the class `A` of two type parameters of one name")
    );
    assert!(
        diagnostics[0].notes[0]
            .1
            .contains("row `suppression-directives`"),
        "{diagnostics:#?}"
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
            "f({ a: 1, a: 2 }, (x) => {\n    const z: any = 1;\n    return x;\n  })",
            "a",
            "An object literal cannot have multiple properties with the same name.",
        ),
        (
            "f({ a }, (x) => {\n    const z: any = 1;\n    return 1;\n  })",
            "a",
            "No value exists in scope for the shorthand property 'a'. Either declare one or provide an initializer.",
        ),
        (
            "g([1, 2 as string], (x) => {\n    const z: any = 1;\n    return 1;\n  })",
            "2 as string",
            "Conversion of type 'number' to type 'string' may be a mistake because neither type sufficiently overlaps with the other. If this was intentional, convert the expression to 'unknown' first.",
        ),
    ] {
        let source = format!("{declarations}function main(): void {{\n  {call};\n}}\n");
        let found = located(&source);
        assert_eq!(
            found,
            pairs(&[(at, error), ("any", &not_lowered("the type `any`"))]),
            "{source}"
        );
    }
    // A failed argument the pin elaborates into the literal: the call
    // matched no signature, and its closure is searched for its syntax
    // alone (D-343).
    let source = format!(
        "{declarations}function h(o: {{ a: number }}, k: (x: number) => number): number {{\n  return k(o.a);\n}}\nfunction main(): void {{\n  h({{ a: \"s\" }}, (x) => {{\n    const z: any = 1;\n    return x;\n  }});\n}}\n"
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
            "function g(b: boolean): number[] {\n  const f = b ? Array.from : Array.of;\n  return f([1, 2] as number[]);\n}\nfunction main(): void {}\n",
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
    // TS2310, hidden: TypeScript resolves no base that reaches back.
    for (source, bases) in [
        (
            "// @ts-ignore\ninterface I extends I { a: number }\nfunction main(): void {\n  const i = { a: 1 } as I;\n  console.log(String(i.a));\n}\n",
            vec![("I".to_string(), 0)],
        ),
        (
            "interface I { a: number }\n// @ts-ignore\ninterface I extends I { b: number }\nfunction main(): void {\n  const i = { a: 1, b: 2 } as I;\n  console.log(String(i.a + i.b));\n}\n",
            vec![("I".to_string(), 0)],
        ),
        // `B` resolves `A` as its base; `A` none.
        (
            "// @ts-ignore\ninterface A extends B { a: number }\n// @ts-ignore\ninterface B extends A { b: number }\nfunction main(): void {\n  const i = { a: 1, b: 2 } as A;\n  console.log(String(i.a));\n}\n",
            vec![("A".to_string(), 0), ("B".to_string(), 1)],
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert_eq!(interface_bases(&typed_ast), bases, "{source}");
    }
}

#[test]
fn an_import_of_a_module_no_package_is_is_refused() {
    // TS2307 covers the refusal; under a directive that hides it, the
    // refusal is planned until PRF-002 (row `suppression-directives`).
    for (statement, construct) in [
        (
            "export * from \"nope\";",
            "a re-export of the module `nope` of no package",
        ),
        (
            "export { zz } from \"nope\";",
            "a re-export of the module `nope` of no package",
        ),
        (
            "import \"nope\";",
            "an import of the module `nope` of no package",
        ),
        (
            "import { zz } from \"nope\";",
            "an import of the module `nope` of no package",
        ),
    ] {
        let source =
            format!("// @ts-ignore\n{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].message, not_lowered(construct));
        assert!(
            diagnostics[0].notes[0]
                .1
                .contains("row `suppression-directives`"),
            "{diagnostics:#?}"
        );
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, "\"nope\"", "{found:#?}");
    }
    // A type-only import of it is erased, and loads nothing; an import of a
    // prelude namespace from it is forgiven (row `prelude-import-noop`).
    for statement in [
        "// @ts-ignore\nimport type { Zz } from \"nope\";",
        "import { Temporal } from \"temporal\";",
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 1;\n}}\n");
        assert!(located(&source).is_empty(), "{source}");
    }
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
    // A read in another place no rule decides: the lowering's planned
    // refusal, with its owner (I-454), and no rule error.
    for read in ["s as string", "s + \"!\"", "s satisfies string", "s.length"] {
        let source = format!(
            "{id}export const [s, t = id({read})] = id([\"x\"]);\nfunction main(): void {{}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        // (A member's receiver is refused by the member's route first.)
        if read == "s.length" {
            assert!(
                diagnostics[0]
                    .message
                    .starts_with("this compiler cannot lower"),
                "{diagnostics:#?}"
            );
            continue;
        }
        assert_eq!(
            diagnostics[0].message,
            not_lowered(
                "a read of `s` that TypeScript types `any`, its type circular where the read is checked"
            )
        );
        assert!(
            diagnostics[0].notes[0].1.contains("owner INT-088"),
            "{diagnostics:#?}"
        );
    }
    // Annotated, the pattern's names have their types: nothing circular.
    let source = format!(
        "{id}const [s, t = id<number>(s.length)]: [string, number?] = id([\"x\"]);\nfunction main(): void {{}}\n"
    );
    assert!(located(&source).is_empty(), "{source}");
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
