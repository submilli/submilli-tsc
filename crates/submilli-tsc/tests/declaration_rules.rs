//! Rows `required-initializer` (the operator's O-02 as D-083 revised it),
//! `definite-assignment-assertion` (O-03, D-872) and `void-position`
//! (O-07 as D-920 revised it; PRF-002, PRF-022, `declaration_rules`), and
//! `definite-assignment-field` (O-593; PRF-158): a
//! module-level `let` of a type that excludes `undefined` and no
//! initializer is rejected (STC0062) at its name; a variable's `!`
//! (STC0063) at the `!`, and a class field's; a member `void` of a union outside a return type,
//! written or through an alias (STC0064), at the member. Each has the
//! row's repair; none where the pin reports an error within the
//! declaration or the union.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{
    Diagnostic, FileId, FrontEnd as _, GenericParameters, ModulePath, PackageDeclaration,
    PackageModule, PackageRequest, PackageSurface, Severity, Sources, Span, Type, TypeKind,
    TypeSymbol, mangle,
};
use submilli_tsc::{FeaturedFrontEnd, Features};

const FILE: FileId = FileId(0);

const INITIALIZER: &str = "A module-level 'let' whose type excludes 'undefined' requires an initializer in this language profile.";
const ASSERTION: &str =
    "A definite assignment assertion on a variable is excluded from this language profile.";
const ASSERTION_REPAIR: &str = "remove the `!` and assign the variable before it is read: TypeScript then checks every read of a function's `let`, and a module-level `let` needs an initializer or a type that holds `undefined`";
const FIELD: &str =
    "A definite assignment assertion on a class field is excluded from this language profile.";
const VOID: &str =
    "A union with 'void' outside a return type is excluded from this language profile.";
const VOID_THIS_REPAIR: &str = "the union is a `this` parameter's type: write `this: unknown` (a plain call passes `void` as `this`, which `undefined` does not hold), or remove the parameter";
const VOID_REPAIR: &str = "write `undefined` in place of `void` where the value is absent (a parameter that calls leave out: an optional one, `x?: T`), or `unknown` for the whole union where it holds what a `void` function returns: a `void` value may hold any value, and narrowing the union takes it for `undefined`";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

type Found = (String, String, Vec<String>);

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(source: &str) -> Vec<Found> {
    diagnostics(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// The diagnostics of `source` that are the rules'.
fn rules(source: &str) -> Vec<Found> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| [INITIALIZER, ASSERTION, FIELD, VOID].contains(&message.as_str()))
        .collect()
}

fn initializer(name: &str, ty: &str) -> Found {
    initializer_or(name, ty, &format!("{ty} | undefined"))
}

/// The finding at `name` of the written type `ty`, whose repair declares
/// `or_undefined`.
fn initializer_or(name: &str, ty: &str, or_undefined: &str) -> Found {
    (
        name.to_string(),
        INITIALIZER.to_string(),
        vec![format!(
            "initialize it, `let {name}: {ty} = <value>;`, or declare a type that holds `undefined`, `let {name}: {or_undefined};`"
        )],
    )
}

fn assertion() -> Found {
    (
        "!".to_string(),
        ASSERTION.to_string(),
        vec![ASSERTION_REPAIR.to_string()],
    )
}

fn void() -> Found {
    (
        "void".to_string(),
        VOID.to_string(),
        vec![VOID_REPAIR.to_string()],
    )
}

/// The finding at the union's member `alias`, a reference whose type is
/// `void` or a union with it.
fn void_alias(alias: &str) -> Found {
    (
        alias.to_string(),
        VOID.to_string(),
        vec![format!(
            "`{alias}` is `void` or a union with it here: write `undefined` in place of its `void` where the value is absent (a parameter that calls leave out: an optional one, `x?: T`), or `unknown` for the whole union where it holds what a `void` function returns: a `void` value may hold any value, and narrowing the union takes it for `undefined`"
        )],
    )
}

#[test]
fn a_module_level_let_of_a_type_without_undefined_needs_an_initializer() {
    let source = "let n: number;\nexport let s: string;\nlet p: number, q: number | undefined, r: { a: number };\nn = 1;\ns = \"\";\np = 2;\nr = { a: 1 };\nconsole.log(n, s, p, q, r);\n";
    assert_eq!(
        found(source),
        [
            initializer("n", "number"),
            initializer("s", "string"),
            initializer("p", "number"),
            initializer("r", "{ a: number }"),
        ]
    );
}

#[test]
fn the_repairs_union_with_undefined_is_the_whole_written_type() {
    // `| undefined` after a function, a constructor or a conditional type
    // would join its return or its false branch: the repair puts the type
    // in parentheses, and the repaired declaration is accepted.
    let source = "let f: () => number;\nlet g: new () => object;\nlet h: number extends 1 ? string : boolean;\nlet k: (() => number);\nf = () => 1;\ng = Object;\nh = true;\nk = () => 2;\nconsole.log(f, g, h, k);\n";
    assert_eq!(
        rules(source),
        [
            initializer_or("f", "() => number", "(() => number) | undefined"),
            initializer_or("g", "new () => object", "(new () => object) | undefined"),
            initializer_or(
                "h",
                "number extends 1 ? string : boolean",
                "(number extends 1 ? string : boolean) | undefined"
            ),
            initializer("k", "(() => number)"),
        ]
    );
    let repaired = "let f: (() => number) | undefined;\nlet g: (new () => object) | undefined;\nlet h: (number extends 1 ? string : boolean) | undefined;\nlet k: (() => number) | undefined;\nf = () => 1;\ng = Object;\nh = true;\nk = () => 2;\nconsole.log(f, g, h, k);\n";
    assert_eq!(rules(repaired), []);
}

#[test]
fn a_namespace_bodys_let_is_a_module_level_let() {
    // A namespace's body runs once where the module is loaded, and a
    // function reads its `let` with no definite assignment check, as a
    // module's (D-876); a nested namespace's too. An ambient namespace's
    // `let` declares a value, no slot to fill.
    let source = "namespace N {\n  export let x: number;\n  export function get(): number { return x; }\n  namespace M {\n    let y: string;\n    console.log(y);\n  }\n}\ndeclare namespace D {\n  let z: number;\n}\nN.x = 1;\nconsole.log(N.get());\n";
    assert_eq!(
        rules(source),
        [initializer("x", "number"), initializer("y", "string")]
    );
    // A dotted namespace's body runs at load too.
    let source = "namespace A.B {\n  export let d: number;\n}\nA.B.d = 1;\nconsole.log(A.B.d);\n";
    assert_eq!(rules(source), [initializer("d", "number")]);
    // A namespace in a function (the pin's TS1235), a module of a quoted
    // name and the global scope's augmentation are the pin's errors, and
    // their `let`s run at no module's load: none of the rule's.
    for source in [
        "function g(): void {\n  namespace N {\n    let h: number;\n  }\n}\ng();\n",
        "module \"m2\" {\n  let b: number;\n}\n",
        "global {\n  let r: number;\n}\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_let_with_an_initializer_a_type_of_undefined_or_below_the_top_level_is_typescripts() {
    // An initializer, a type `undefined` is assignable to (a union with it,
    // `unknown`, `any`, an optional of a pattern's), no type (an evolving
    // `let`), a `const`, a function's and a block's `let` (TypeScript's
    // definite assignment checks their reads), and a `let` of a loop head.
    // (A module-level `var` of no initializer is the syntax gate's error
    // alone, row `var`, below.)
    let source = "let a: number = 1;\nlet b: number | undefined;\nlet c: unknown;\nlet d;\nd = 1;\nconst e: number = 2;\nfunction f(): number {\n  let x: number;\n  x = 1;\n  return x;\n}\n{\n  let y: number;\n  y = 2;\n  console.log(y);\n}\nfor (let i: number = 0; i < 1; i++) {}\nlet [g]: number[] = [1];\nconsole.log(a, b, c, d, e, f(), g);\n";
    assert_eq!(found(source), []);
    let var = "'var' declarations are excluded from this language profile.";
    for source in [
        "var x: number;\nx = 1;\nconsole.log(x);\n",
        "namespace N {\n  export var y: number;\n}\nN.y = 1;\nconsole.log(N.y);\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message == var),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_declared_let_and_one_of_an_error_within_are_left() {
    // `declare` in a script is row `ambient-declarations`' (STC0032); a
    // type the pin reports an error within is the pin's error alone.
    let source = "declare let z: number;\nlet q: Nope;\nconsole.log(z, q);\n";
    let declared = found(source);
    assert!(
        declared
            .iter()
            .all(|(_, message, _)| message != INITIALIZER),
        "{declared:#?}"
    );
    assert!(
        declared.iter().any(|(at, _, _)| at == "Nope"),
        "{declared:#?}"
    );
    // A pattern of no initializer is the pin's TS1182 alone.
    for source in [
        "let { a }: { a: number };\nconsole.log(a);\n",
        "let [b]: number[];\nconsole.log(b);\n",
    ] {
        let seen = found(source);
        assert!(
            seen.iter().all(|(_, message, _)| message != INITIALIZER),
            "{seen:#?}"
        );
        assert!(
            seen.iter().any(|(_, message, _)| message
                == "A destructuring declaration must have an initializer."),
            "{seen:#?}"
        );
    }
}

#[test]
fn a_variables_definite_assignment_assertion_is_rejected_at_the_bang() {
    // At the top level (its error alone, not the initializer's too) and in
    // a function.
    let source = "let late!: number;\nfunction f(): number {\n  let x!: number;\n  x = 1;\n  return x;\n}\nlate = 2;\nconsole.log(late, f());\n";
    assert_eq!(found(source), [assertion(), assertion()]);
}

#[test]
fn a_definite_assignment_assertion_the_pin_rejects_is_left() {
    // With an initializer (TS1263) or of a `const` (TS1255), and of a field
    // that is static or has an initializer: the pin's error alone.
    let source = "let a!: number = 1;\nconst b!: number = 2;\nclass C {\n  static x!: number;\n  y!: number = 1;\n}\nconsole.log(a, b, new C());\n";
    assert_eq!(rules(source), [], "{:#?}", found(source));
    assert_eq!(found(source).len(), 4, "{:#?}", found(source));
}

/// The finding at the `!` of a field `x` of the written type `ty`, whose
/// repair declares `or_undefined`.
fn field(name: &str, ty: &str, or_undefined: &str) -> Found {
    (
        "!".to_string(),
        FIELD.to_string(),
        vec![format!(
            "remove the `!` and initialize the field, `{name}: {ty} = <value>;`, or assign it on every path through the constructor; a field that is first assigned later has a type that holds `undefined`, `{name}: {or_undefined};`"
        )],
    )
}

#[test]
fn a_fields_definite_assignment_assertion_is_rejected_at_the_bang() {
    for (class, expected) in [
        // One nothing assigns, one a method does and one the constructor does.
        (
            "class A {\n  x!: number;\n}\nconsole.log(new A().x);\n",
            field("x", "number", "number | undefined"),
        ),
        (
            "class A {\n  x!: string;\n  open(): void {\n    this.x = \"a\";\n  }\n}\nnew A().open();\n",
            field("x", "string", "string | undefined"),
        ),
        (
            "class A {\n  x!: number;\n  constructor() {\n    this.x = 1;\n  }\n}\nconsole.log(new A().x);\n",
            field("x", "number", "number | undefined"),
        ),
        // Private, readonly, of a string's name, of a compound type and of a
        // type parameter's.
        (
            "class A {\n  #x!: number;\n  read(): number {\n    this.#x = 1;\n    return this.#x;\n  }\n}\nconsole.log(new A().read());\n",
            field("#x", "number", "number | undefined"),
        ),
        (
            "class A {\n  readonly \"a b\"!: () => number;\n}\nconsole.log(new A());\n",
            field("\"a b\"", "() => number", "(() => number) | undefined"),
        ),
        (
            "class A<T> {\n  x!: T;\n}\nconsole.log(new A<number>());\n",
            field("x", "T", "T | undefined"),
        ),
    ] {
        assert_eq!(rules(class), [expected], "{class}");
    }
    // One whose type holds `undefined`: the `!` says nothing.
    let class = "class A {\n  x!: number | undefined;\n}\nconsole.log(new A().x);\n";
    let repair =
        "remove the `!`: the field's type holds the `undefined` it has before it is assigned";
    assert_eq!(
        rules(class),
        [("!".to_string(), FIELD.to_string(), vec![repair.to_string()])]
    );
}

#[test]
fn a_field_without_the_assertion_is_typescripts() {
    for class in [
        "class A {\n  x: number = 1;\n  y?: number;\n  z: number | undefined;\n  w: number;\n  constructor() {\n    this.w = 1;\n  }\n}\nconsole.log(new A());\n",
        "abstract class A {\n  abstract x: number;\n}\nclass B extends A {\n  x = 1;\n}\nconsole.log(new B());\n",
    ] {
        assert_eq!(found(class), [], "{class}");
    }
    // Without the `!`, the pin checks the constructor (TS2564).
    let unassigned = "class A {\n  x: number;\n}\nconsole.log(new A());\n";
    assert_eq!(rules(unassigned), [], "{unassigned}");
    assert_eq!(found(unassigned).len(), 1, "{unassigned}");
}

#[test]
fn a_union_with_void_outside_a_return_type_is_rejected_at_the_void() {
    // One program per position (O-07 as D-920 revised it): a variable's, a
    // parameter's (`this` too), a field's, a type argument, a type alias, a
    // tuple's and an array's element, an index signature, a constraint, a
    // default, through parentheses; within a return type, a member's, a
    // parameter's or a mapped type's member type is a field's or a
    // parameter's (D-876).
    for (source, count) in [
        ("let u: number | void = 1;\nconsole.log(u);\n", 1),
        ("let n: void | null = null;\nconsole.log(n);\n", 1),
        (
            "function f(x: string | void): number { return 0; }\nf(undefined);\n",
            1,
        ),
        ("interface I {\n  p: boolean | void;\n}\n", 1),
        ("class C {\n  p: void | null = null;\n}\nnew C();\n", 1),
        (
            "const m = new Map<string, void | null>();\nconsole.log(m);\n",
            1,
        ),
        ("type A = boolean | void;\n", 1),
        (
            "let t: [number, void | null] = [1, null];\nconsole.log(t);\n",
            1,
        ),
        ("let xs: (void | null)[] = [];\nconsole.log(xs);\n", 1),
        (
            "let o: { [k: string]: void | null } = {};\nconsole.log(o);\n",
            1,
        ),
        (
            "function h<T extends void | null>(x: T): T { return x; }\nh(null);\n",
            1,
        ),
        (
            "function d<T = void | null>(): number { return 0; }\nd();\n",
            1,
        ),
        ("let w: (void) | null = null;\nconsole.log(w);\n", 1),
        ("let p: ((void | null)) | number = 1;\nconsole.log(p);\n", 1),
        ("let two: void | number | void = 1;\nconsole.log(two);\n", 2),
        // A union of one member (a leading `|`) is its member: of a union
        // with `void` it is that union's, which reports its `void` once.
        ("let u: (| void) | null = null;\nconsole.log(u);\n", 1),
        ("let u: | (void | null);\nu = null;\nconsole.log(u);\n", 1),
        (
            "function q(): { a: void | null } { return { a: null }; }\nq();\n",
            1,
        ),
        (
            "function r(): (x: void | null) => number { return () => 0; }\nr();\n",
            1,
        ),
        (
            "function s(): { [K in \"a\"]: void | null } { return { a: null }; }\ns();\n",
            1,
        ),
    ] {
        assert_eq!(rules(source), vec![void(); count], "{source}");
    }
    // A `this` parameter's union, whose repair is the parameter's: a plain
    // call passes `void` as `this`, which `undefined` does not hold.
    for source in [
        "function g(this: void | { a: number }): number { return 0; }\ng();\n",
        "function g(this: (void | { a: number })): number { return 0; }\ng();\n",
        "function g(this: | (void | { a: number })): number { return 0; }\ng();\n",
    ] {
        assert_eq!(
            rules(source),
            [(
                "void".to_string(),
                VOID.to_string(),
                vec![VOID_THIS_REPAIR.to_string()]
            )],
            "{source}"
        );
    }
}

#[test]
fn a_union_with_void_through_an_alias_is_rejected_at_the_reference() {
    // An alias of `void`, a generic one at `void`, one of a union with
    // `void` (rejected at its own `void` too) and a qualified one.
    let source = "type V = void;\nlet a: V | null = null;\nconsole.log(a);\n";
    assert_eq!(rules(source), [void_alias("V")]);
    let source = "type Id<T> = T;\nlet b: Id<void> | null = null;\nconsole.log(b);\n";
    assert_eq!(rules(source), [void_alias("Id<void>")]);
    // An alias of the caller's whose own union holds `void` is the error
    // at that `void` alone (one root), a generic one too; one whose union
    // gets `void` from a type argument is the error at the reference.
    let source = "type W = void | null;\nlet c: W | number = 1;\nlet d: W | string = \"\";\nconsole.log(c, d);\n";
    assert_eq!(rules(source), [void()]);
    let source = "type G<T> = void | T;\nlet c: G<string> | number = 1;\nconsole.log(c);\n";
    assert_eq!(rules(source), [void()]);
    let source = "type Maybe<T> = T | string;\nlet m: Maybe<void> | number = 1;\nconsole.log(m);\n";
    assert_eq!(rules(source), [void_alias("Maybe<void>")]);
    // An alias decided once is decided alike at each later reference.
    let source = "type Maybe<T> = T | string;\ntype W = Maybe<void>;\nlet a: W | number = 1;\nlet b: W | null = null;\nconsole.log(a, b);\n";
    assert_eq!(rules(source), [void_alias("W"), void_alias("W")]);
    // An alias of a union of one member is one of its member: `void`.
    let source = "type W = | void;\nlet a: W | null = null;\nconsole.log(a);\n";
    assert_eq!(rules(source), [void_alias("W")]);
    // TypeScript names no alias on a union a one-member union holds, so
    // its reference is one of no alias, reported beside the declaration.
    let source = "type W = | (void | null);\nlet a: W | number = 1;\nconsole.log(a);\n";
    assert_eq!(rules(source), [void(), void_alias("W")]);
    // A circular alias: the pin's error types the reference, which is no
    // union with `void`; a recursive one is excused at each reference.
    let source = "type A = A | void;\nlet x: A | null = null;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void()]);
    let source = "type J = void | { next: J };\nlet j: J | null = null;\nlet k: J | number = 1;\nconsole.log(j, k);\n";
    assert_eq!(rules(source), [void()]);
    // A declaration's union written in parentheses is a written union.
    let source = "type W = (void | null);\nlet x: W | number = 1;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void()]);
    let source = "type W = ((void | null));\nlet x: W | number = 1;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void()]);
    // An alias whose declaration writes no union (an instance TypeScript
    // names by the alias) reports nothing there: the reference is the
    // error. One that writes a union of such an instance is the error at
    // that member alone.
    let source = "type Maybe<T> = T | string;\ntype W = Maybe<void>;\nconst g: () => void = () => 42;\nconst w: W = g();\nlet x: W | boolean = w;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void_alias("W")]);
    let source =
        "type G<T> = T | null;\ntype H = (G<void>);\nlet x: H | number = 1;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void_alias("H")]);
    let source = "type G<T> = T | null;\ntype K = G<void> | string;\nlet x: K | number = 1;\nconsole.log(x);\n";
    assert_eq!(rules(source), [void_alias("G<void>")]);
    // A member of no alias typed a union with `void`: the reference is an
    // error beside its declaration's (D-921: one root is an alias's).
    let source =
        "interface I {\n  v: void | null;\n}\nlet f: I[\"v\"] | number = 1;\nconsole.log(f);\n";
    assert_eq!(rules(source), [void(), void_alias("I[\"v\"]")]);
    // Other forms the checker types `void`: an indexed access, a `typeof`
    // query of a `void` value, a conditional type, an alias of an alias.
    let source = "interface I {\n  v: void;\n}\nlet f: I[\"v\"] | null = null;\nconsole.log(f);\n";
    assert_eq!(rules(source), [void_alias("I[\"v\"]")]);
    let source = "let a: void = undefined;\nlet t: (typeof a) | null = a;\nconsole.log(t);\n";
    assert_eq!(rules(source), [void_alias("typeof a")]);
    let source = "let k: (string extends string ? void : number) | null = null;\nconsole.log(k);\n";
    assert_eq!(
        rules(source),
        [void_alias("string extends string ? void : number")]
    );
    let source = "type V = void;\ntype VV = V;\nlet h: VV | null = null;\nconsole.log(h);\n";
    assert_eq!(rules(source), [void_alias("VV")]);
    let source =
        "namespace N {\n  export type V = void;\n}\nlet e: N.V | string = \"\";\nconsole.log(e);\n";
    assert_eq!(rules(source), [void_alias("N.V")]);
    // A conditional alias that comes to `void` is an alias of it.
    let source = "type R = ReturnType<() => void>;\nlet f: R | null = null;\nconsole.log(f);\n";
    assert_eq!(rules(source), [void_alias("R")]);
}

#[test]
fn a_written_void_that_is_no_unions_member_is_typescripts() {
    // Each position PRF-002 rejected (D-920): a variable's, a parameter's,
    // a field's (an interface's, a class's, a static one, an
    // accessor's), a type argument (`Box<void>`, `Promise<void>[]`, a
    // generic call's), a type alias of `void`, a tuple's and an array's
    // element, an index signature, a constraint, a default, a function
    // type's parameter, and within a return type a member's.
    for source in [
        "let v: void = undefined;\nconsole.log(v);\n",
        "function f(x: void): number { return 0; }\nconsole.log(f(undefined));\n",
        "interface I {\n  p: void;\n}\nconst i: I = { p: undefined };\nconsole.log(i.p);\n",
        "class C {\n  p: void = undefined;\n  static s: void = undefined;\n  set v(x: void) {}\n}\nconsole.log(new C().p, C.s);\n",
        "class Box<T> {\n  constructor(readonly value: T) {}\n}\nconst b: Box<void> = new Box<void>(undefined);\nconsole.log(b.value);\n",
        "const m = new Map<string, void>();\nm.set(\"a\", undefined);\nconsole.log(m.size);\n",
        "function id<T>(x: T): T { return x; }\nconsole.log(id<void>(undefined));\n",
        "type Nothing = void;\nconst n: Nothing = undefined;\nconsole.log(n);\n",
        "const t: [number, void] = [1, undefined];\nconsole.log(t[0]);\n",
        "const xs: void[] = [undefined];\nconsole.log(xs.length);\n",
        "const o: { [k: string]: void } = {};\nconsole.log(o);\n",
        "function h<T extends void>(x: T): T { return x; }\nconsole.log(h(undefined));\n",
        "function d<T = void>(): number { return 0; }\nconsole.log(d());\n",
        "const k: (value: void) => number = () => 1;\nconsole.log(k(undefined));\n",
        "function q(): { a: void } { return { a: undefined }; }\nconsole.log(q().a);\n",
        "type V = void;\nconst a: V = undefined;\nconsole.log(a);\n",
        // A union of one member (a leading `|`) is its member, `void`.
        "let e: | void = undefined;\nconsole.log(e);\n",
        "function f(x: | void): number { return 0; }\nconsole.log(f(undefined));\n",
        "type W = | (void);\nconst w: W = undefined;\nconsole.log(w);\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
    // `this: void` type checks; the parameter is O-60's error (row
    // `this-outside-class`), no error of the row's.
    let source = "function g(this: void): number { return 0; }\nconsole.log(g());\n";
    let seen = found(source);
    assert_eq!(seen.len(), 1, "{seen:#?}");
    assert_eq!(seen[0].0, "this: void");
    assert_eq!(seen[0].1, common::THIS_PARAMETER);
    // A union whose member holds a `void` but is none (a type argument, a
    // function type's return, an intersection's part) or is an alias of no
    // `void` (of a type, of a union without it).
    let source = "type N = number;\ntype U = number | string;\ntype I = void & { a: number };\nlet a: Array<void> | null = null;\nlet b: (() => void) | null = null;\nlet c: N | null = null;\nlet d: U | null = null;\nlet e: Promise<void> | null = null;\nlet i: I | null = null;\nconsole.log(a, b, c, d, e, i);\n";
    assert_eq!(rules(source), []);
}

#[test]
fn a_union_with_void_within_a_return_type_and_the_void_operator_are_accepted() {
    let source = "function f(): void {}\nconst a = (): void => {};\nconst b = function (): (void) {};\ntype F = () => void;\nlet cb: (x: number) => void = () => {};\ninterface I {\n  m(): void;\n  (x: number): void;\n}\nclass C {\n  m(): void {}\n}\nconst u = void 0;\nconsole.log(f(), a(), b(), cb(1), new C().m(), u);\n";
    assert_eq!(found(source), []);
    // Within a written return type (D-876): a union's member, through an
    // alias too, a type argument, an array's element, a conditional type's
    // branch, a function type's return within it.
    let source = "type V = void;\nfunction r(): void | number { return 1; }\nfunction v(): V | null { return null; }\nfunction s(): Array<void | null> { return []; }\nfunction k(): (() => void | null)[] { return []; }\nlet z: () => (void | null)[] = () => [];\nfunction c<T>(): T extends string ? void | null : (void) { throw new Error(\"c\"); }\nconsole.log(r(), v(), s(), k(), z(), c());\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_union_the_pin_reports_an_error_within_is_left() {
    // The pin's error alone (TS2304), at the name it cannot find.
    let source = "let x: void | Nope = undefined;\nconsole.log(x);\n";
    let seen = found(source);
    assert!(
        seen.iter().all(|(_, message, _)| message != VOID),
        "{seen:#?}"
    );
    assert!(seen.iter().any(|(at, _, _)| at == "Nope"), "{seen:#?}");
}

#[test]
fn the_rules_errors_are_errors_and_name_no_lowering_refusal() {
    // Each rule's finding is an error, and the program lowers beside it
    // with no refusal of the lowering's own.
    let source = "let n: number;\nlet late!: number;\nlet v: number | void = 1;\nfunction main(): number { n = 1; late = 2; return n + late; }\n";
    let diagnostics = diagnostics(source);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|d| d.severity == Severity::Error && !d.message.contains("cannot lower")),
        "{diagnostics:#?}"
    );
}

#[test]
fn many_module_level_lets_are_checked_in_linear_time() {
    let program = |n: usize| {
        let mut source = String::new();
        for i in 0..n {
            write!(source, "let a{i}: number;\nlet b{i}: number | void = 1;\n").unwrap();
        }
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        let found = diagnostics(&source);
        assert_eq!(found.len(), 2 * n);
        start.elapsed()
    };
    let small = time(2_500);
    let large = time(20_000);
    // 8x the program: a quadratic walk would take 64x, and at these sizes
    // its pairs (400 million) outweigh the linear work.
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn voids_deep_within_a_return_type_are_decided_in_linear_time() {
    // Many `void`s in one union, inside `depth` parentheses of a function
    // type's return: each node is decided once from its parent's, so the
    // depth adds its parentheses alone, not a climb per `void`.
    let program = |depth: usize| {
        let union = vec!["void"; 40_000].join(" | ");
        format!(
            "type T = () => {}{union}{};\n",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let time = |depth: usize| {
        let source = program(depth);
        let start = Instant::now();
        assert_eq!(rules(&source), []);
        start.elapsed()
    };
    let flat = time(0);
    let deep = time(1_500);
    // A climb per `void` would be 40,000 × 1,500 steps.
    assert!(
        deep < flat * 4 + Duration::from_millis(50),
        "{flat:?} -> {deep:?}"
    );
}

#[test]
fn many_alias_members_of_unions_are_checked_in_linear_time() {
    // Many unions of references to an alias of `void`, and one union of
    // many: each member's type is asked once.
    let program = |n: usize| {
        let mut source = String::from("type V = void;\n");
        for i in 0..n {
            writeln!(source, "let a{i}: V | null = null;").unwrap();
        }
        writeln!(
            source,
            "let all: {} | null = null;",
            vec!["V"; n].join(" | ")
        )
        .unwrap();
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        assert_eq!(rules(&source).len(), 2 * n);
        start.elapsed()
    };
    let small = time(2_500);
    let large = time(20_000);
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn many_references_to_an_alias_of_a_written_union_are_checked_in_linear_time() {
    // `n` references to an alias whose union is written `n` parentheses
    // deep, a smoke test: the cache reads the alias's declaration once,
    // but as the parser bounds the depth, a read per reference would be
    // linear too, and no ratio tells them apart.
    let program = |n: usize| {
        let mut source = format!("type P = {}void | null{};\n", "(".repeat(n), ")".repeat(n));
        for i in 0..n {
            writeln!(source, "let a{i}: P | number = 1;").unwrap();
        }
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        assert_eq!(rules(&source), [void()]);
        start.elapsed()
    };
    let small = time(150);
    let large = time(1_200);
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn nested_unions_with_void_are_decided_in_linear_time() {
    // A union nested `depth` deep in parenthesized unions, outside a return
    // type, a smoke test: each union reports its own `void` member alone,
    // and a member that is a union in parentheses is that union's. As the
    // parser bounds the depth, a descent per union would pass too.
    let program = |depth: usize| {
        format!(
            "let x: {}void | null{} = null;\nconsole.log(x);\n",
            "(".repeat(depth),
            ") | null".repeat(depth)
        )
    };
    let time = |depth: usize| {
        let source = program(depth);
        let start = Instant::now();
        assert_eq!(rules(&source), [void()]);
        start.elapsed()
    };
    let shallow = time(150);
    let deep = time(1_200);
    assert!(
        deep < shallow * 14 + Duration::from_millis(50),
        "{shallow:?} -> {deep:?}"
    );
}

#[test]
fn a_union_with_void_that_instantiation_makes_is_typescripts() {
    // `void` as a type argument of a generic alias of a union, or of a
    // generic function's parameter of one: the union is no union written
    // outside a return type, and `void` a type argument (D-920, D-921; row
    // `void-union-instantiation`, `Proposed`: TypeScript's until the operator
    // decides). A test for `undefined` leaves the `void` in it (row
    // `void-member-narrowing`): `v ?? "d"` is no `string`.
    let source = "type Maybe<T> = T | string;\nconst g: () => void = () => 42;\nconst v: Maybe<void> = g();\nconst s: unknown = v ?? \"d\";\nfunction pick<T>(x: T | string): string {\n  return typeof x === \"string\" ? x : \"other\";\n}\nconsole.log(s, pick<void>(g()));\n";
    assert_eq!(found(source), []);
    // A type parameter constrained to `void` is a member typed `T`, and
    // an indexed access of one a member typed `T["v"]`.
    let source =
        "function f<T extends void>(x: T | null): void {\n  console.log(x);\n}\nf(undefined);\n";
    assert_eq!(found(source), []);
    let source = "interface I {\n  v: void;\n}\nfunction f<T extends I, K extends \"v\">(x: T[\"v\"] | null, y: I[K] | null): void {\n  console.log(x, y);\n}\nf<I, \"v\">(undefined, undefined);\n";
    assert_eq!(found(source), []);
}

/// The rules' findings in the root module `lib` of the package `@acme/p`
/// of `modules`, against the runtime's declarations and `dependencies`.
fn package_rules(modules: &[(&str, &str)], dependencies: &[&PackageDeclaration]) -> Vec<Found> {
    let mut sources = Sources::new();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let files: Vec<FileId> = modules
        .iter()
        .map(|(path, text)| sources.add(*path, *text).unwrap())
        .collect();
    let package_modules: Vec<PackageModule<'_>> = paths
        .iter()
        .zip(&files)
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    let checked = FeaturedFrontEnd(Features::ALL).check_package(&PackageRequest {
        name: "@acme/p",
        root_module: &root,
        modules: &package_modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies,
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    });
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    };
    let text = modules[0].1;
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message == VOID)
        .map(|diagnostic| {
            assert_eq!(diagnostic.span.file, files[0], "{diagnostics:#?}");
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                text[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

#[test]
fn a_union_with_void_through_an_import_type_is_rejected_at_it() {
    // A package module's `import("./b").V` of an alias of `void`, and
    // `typeof import("./b").x` of a `void` value, are typed `void` (D-921);
    // one of `number` is none.
    let modules = [
        (
            "lib",
            "export type R = import(\"./b\").V | null;\nexport type S = import(\"./b\").N | null;\nexport type T = typeof import(\"./b\").x | null;\nexport const k: R = null;\nexport const m: S = null;\nexport const n: T = null;\n",
        ),
        (
            "b",
            "export type V = void;\nexport type N = number;\nexport const x: void = undefined;\n",
        ),
    ];
    assert_eq!(
        package_rules(&modules, &[]),
        [
            void_alias("import(\"./b\").V"),
            void_alias("typeof import(\"./b\").x")
        ]
    );
}

#[test]
fn a_dependencys_alias_of_a_union_with_void_is_rejected_at_the_reference() {
    // An alias no source of the caller's declares (a dependency's, `type W
    // = void | null`): its declaration is no error of this program, so the
    // reference is.
    let mut kit = PackageDeclaration::with_package("@acme/kit");
    kit.types.insert(
        "W".to_string(),
        TypeSymbol {
            name: "W".to_string(),
            mangled_name: mangle::package_symbol("@acme/kit", "W"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::union(vec![Type::Void, Type::Null]),
                doc: None,
            },
            type_only: false,
        },
    );
    let modules = [(
        "lib",
        "import type { W } from \"@acme/kit\";\nexport const k: W | number = 1;\n",
    )];
    assert_eq!(package_rules(&modules, &[&kit]), [void_alias("W")]);
}

#[test]
fn a_field_of_an_alias_that_grows_is_repaired_within_a_time_bound() {
    // Each alias names the one before it twice: the initial value the repair
    // writes is not asked of a type of object members alone, of the row's
    // field nor of TypeScript's TS2564.
    let mut aliases = String::from("type L0<T> = Readonly<T> & Partial<T>;\n");
    for i in 1..=20 {
        let of = i - 1;
        let _ = writeln!(
            aliases,
            "type L{i}<T> = Readonly<L{of}<T>> & Partial<L{of}<T>>;"
        );
    }
    for mark in ["!", ""] {
        let source = format!("{aliases}class C<T> {{ a{mark}: L20<T>; }}\nconsole.log(C);\n");
        let started = Instant::now();
        let found = found(&source);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        let errors = found
            .iter()
            .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "));
        assert_eq!(errors.count(), 1, "{found:#?}");
    }
}
