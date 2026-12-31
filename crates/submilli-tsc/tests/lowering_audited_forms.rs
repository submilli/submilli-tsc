//! The forms the full lowering's audit left to INT-460, through the API: the
//! sides that the parity crate's scripts
//! (`submilli-tsc-contract-parity/tests/lowering/1458_*.ts` to `1476_*.ts`,
//! which hold what each form gives) do not tell: what stays refused beside a
//! form that lowers, and what two declarations of one name must not share.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);
const MAIN: &str = "function main(): number { return 0; }\n";

fn lowered(source: &str) -> TypedAst {
    let source = format!("{source}{MAIN}");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(&format!("{source}{MAIN}"), FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The classes the held receivers of the tree are viewed as, in its order.
fn class_views(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let id = ExprId(u32::try_from(index).unwrap());
            match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::Cast {
                    target_ty: Type::ClassRef { name, .. },
                    check: None,
                    ..
                } => Some(name.clone()),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn one_text_of_a_generic_form_is_each_functions_own_bound() {
    // `T & {}` of two functions, whose `T`s have bounds of their own (I-598):
    // the validator reads each held value's.
    let set =
        "function a<T extends Set<number>>(m: (T & {}) | Set<string>): number { return m.size; }\n";
    let own = "class C { n = 1; get size(): number { return this.n; } }\nfunction b<T extends C>(m: (T & {}) | Set<string>): number { return m.size; }\n";
    for source in [format!("{set}{own}"), format!("{own}{set}")] {
        let views = class_views(&lowered(&source));
        assert_eq!(
            views.iter().filter(|name| *name == "C").count(),
            1,
            "{source}{views:?}"
        );
    }
}

#[test]
fn a_read_only_view_of_an_instance_beside_another_shares_its_view() {
    // `instanceof` tells no `Box<number>` that is a `Readonly<…>` from the
    // `Box<string>` beside it: one view of both, and the object's own.
    let class = "class Box<V> { constructor(readonly v: V) {} }\nclass Other { v = true; }\ntype Q<T> = { readonly [K in keyof T]: T[K] };\ntype P<T> = { [K in keyof T]: string };\n";
    let arguments = |of: &str| {
        let typed_ast = lowered(&format!(
            "{class}function f(m: {of} | Box<string>): string {{ return `${{m.v}}`; }}\n"
        ));
        (0..typed_ast.exprs_len())
            .filter_map(|index| {
                let id = ExprId(u32::try_from(index).unwrap());
                match &typed_ast.try_expr(id).unwrap().kind {
                    TypedExprKind::Cast {
                        target_ty: Type::ClassRef { name, args, .. },
                        ..
                    } if name == "Box" => Some(args.clone()),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
    };
    let both = vec![vec![Type::Union(vec![Type::Number, Type::String])]];
    assert_eq!(arguments("Readonly<Box<number>>"), both);
    assert_eq!(arguments("Q<Box<number>>"), both);
    // Of another class, and of a mapped type of other values, the class's
    // instance alone is.
    let one = vec![vec![Type::String]];
    assert_eq!(arguments("Readonly<Other>"), one);
    assert_eq!(arguments("P<Box<number>>"), one);
}

#[test]
fn a_member_of_a_bound_of_a_generic_mapped_type_is_read() {
    // A bound that is a mapped type of the function's own key type.
    lowered(
        "const f = <K extends string, T extends { [P in K | \"cool\"]: string }>(t: T, k: K): string => t[k] + t.cool;\n",
    );
    lowered(
        "const f = <T extends { [P in K]: string } & { cool: string }, K extends keyof T>(t: T, k: K): string => { const s: string = t[k]; return s + t.cool; };\n",
    );
    // A name the bound has not is TypeScript's error alone.
    let found = messages(
        "const f = <K extends string, T extends { [P in K | \"cool\"]: string }>(t: T): string => t.warm;\n",
    );
    assert!(
        matches!(found.as_slice(), [only] if only.contains("'warm'")),
        "{found:?}"
    );
}

#[test]
fn a_parameter_void_at_the_instance_is_left_out_and_no_other() {
    let class = "class Box<T> { put(a: number, b: T): boolean { return b === undefined; } }\n";
    let typed_ast = lowered(&format!(
        "{class}const left: boolean = new Box<void>().put(2);\n"
    ));
    let passed = (0..typed_ast.exprs_len()).any(|index| {
        let id = ExprId(u32::try_from(index).unwrap());
        match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::GenericMethodCall { args, .. } => args.len() == 2,
            TypedExprKind::MethodCall { args, .. } => args.len() == 2,
            _ => false,
        }
    });
    assert!(passed, "the argument left out is passed `undefined`");
    assert_eq!(
        messages(&format!(
            "{class}const left: boolean = new Box<string>().put(2);\n"
        )),
        ["Expected 2 arguments, but got 1."]
    );
}

#[test]
fn a_rest_tuples_void_elements_are_left_out_from_its_end_alone() {
    let f = "function g(...args: [void, number?]): number { return args.length; }\nfunction h(...args: [void, number]): number { return args.length; }\n";
    lowered(&format!("{f}const n: number = g();\n"));
    // An element that is not `void` after one that is counts both.
    assert_eq!(
        messages(&format!("{f}const n: number = h();\n")),
        ["Expected 2 arguments, but got 0."]
    );
}

#[test]
fn a_regexps_last_index_is_an_accessor_through_super_alone() {
    // An instance's own `lastIndex` hides the accessor (I-629); below the
    // class that declares it, `super` finds it on the prototype.
    let read = "class S extends R { m(): number { return super.lastIndex; } }\n";
    lowered(&format!(
        "class R extends RegExp {{ get lastIndex(): number {{ return 4; }} set lastIndex(v: number) {{}} }}\n{read}"
    ));
    // One of no getter gives `undefined` there, which its type has not.
    let setter = "class R extends RegExp { set lastIndex(v: number) {} }\n";
    lowered(&format!(
        "{setter}class S extends R {{ m(): number {{ return this.lastIndex; }} }}\n"
    ));
    assert_eq!(
        messages(&format!("{setter}{read}")),
        [not_lowered(
            "the accessor `super.lastIndex` of no getter, read"
        )]
    );
}

#[test]
fn a_rest_void_at_the_calls_type_arguments_alone_is_not_left_out() {
    // `[value: T]` at `T = void`: the class's code reads `a[0]` of a rest of
    // one element, so an empty one is no value of it (D-1846, I-3328).
    let class = "class E<T> { emit(...a: [value: T]): number { return a.length; } }\n";
    assert_eq!(
        messages(&format!("{class}const n: number = new E<void>().emit();\n")),
        [not_lowered(
            "a call that leaves out an element of its rest parameter that is `void` only at the call's type arguments"
        )]
    );
    lowered(&format!(
        "{class}const n: number = new E<void>().emit(undefined);\n"
    ));
}

#[test]
fn a_patterns_length_of_an_access_of_strings_is_refused() {
    // I-3335: refused, where the base ended in an internal failure.
    let access = "interface I { a: string; b: string }\n";
    for read in [
        "function f<K extends keyof I>(m: I[K]): number { const { length } = m; return length; }\n",
        "function f<K extends keyof I>(m: I[K]): number { const { length = 4 } = m; return length; }\n",
        "function f<K extends keyof I>(m: I[K]): number { let n = 0; ({ length: n } = m); return n; }\n",
    ] {
        assert_eq!(
            messages(&format!("{access}{read}")),
            [not_lowered(
                "the read of `length` in a pattern, of a value of the type `I[K]`"
            )]
        );
    }
    // By a type parameter's key of numbers' names of classes' instances.
    let classes = "class C { 0 = \"c\"; 1 = \"d\"; }\nclass E { 0 = \"e\"; 1 = \"f\"; }\n";
    assert_eq!(
        messages(&format!(
            "{classes}function f<T extends C, K extends 0 | 1>(m: T | E, k: K): number {{ const {{ [k]: {{ length }} }} = m; return length; }}\n"
        )),
        [not_lowered(
            "the read of `length` in a pattern, of a value of the type `(T | E)[K]`"
        )]
    );
    // A type parameter of a string's bound, and the plain read, lower.
    lowered(
        "function f<T extends string>(m: T): number { const { length } = m; return length; }\n",
    );
    lowered(&format!(
        "{access}function f<K extends keyof I>(m: I[K]): number {{ return m.length; }}\n"
    ));
}

#[test]
fn a_write_through_a_read_only_view_beside_an_instance_is_the_rules_error_alone() {
    let found = messages(
        "class Box<V> { constructor(public v: V) {} }\nclass Oth { v = \"\"; }\ninterface IB<V> extends Box<V> { tag?: string }\nfunction f<T extends Box<string>>(m: Oth | Readonly<T> | IB<string>): void { m.v = \"s\"; }\n",
    );
    assert!(
        !found.is_empty() && found.iter().all(|message| message.contains("read-only")),
        "{found:?}"
    );
}

#[test]
fn the_forms_that_wait_for_the_operator_are_refused_and_name_their_row() {
    // D-1850: beside a generic spread, typed as the class's instance.
    let plain = "class Plain { v = 1; }\n";
    let source = format!(
        "{plain}function f<T extends {{ w: number }}>(o: T): unknown {{ return {{ ...o, ...new Plain() }}; }}\n{MAIN}"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let [only] = diagnostics.as_slice() else {
        panic!("{diagnostics:#?}");
    };
    assert_eq!(
        only.message,
        not_lowered("an object literal of type `T & Plain`")
    );
    assert!(
        only.notes
            .iter()
            .any(|(_, note)| note.contains("row `instance-beside-generic-spread`")),
        "{only:#?}"
    );
    // Beside no generic spread the copy is an object of its own type.
    lowered(&format!(
        "{plain}function f(o: {{ w: number }}): unknown {{ return {{ ...o, ...new Plain() }}; }}\n"
    ));
}

#[test]
fn a_member_of_any_beside_an_error_reports_nothing_more() {
    let found = messages("function f(x: any): unknown { return x.a.b; }\n");
    assert!(
        !found.is_empty()
            && found
                .iter()
                .all(|message| !message.contains("cannot lower")),
        "{found:?}"
    );
}

#[test]
fn an_interface_over_an_array_is_taken_apart_as_its_base() {
    lowered(
        "interface J extends Array<number> { k?: number }\nfunction f(x: J): string { let a = 0; [a = 5] = x; const [b = 6, ...r] = x; return `${a}${b}${r.length}`; }\n",
    );
    // By its own member it is no array's: read by the name.
    lowered(
        "interface J extends Array<number> { k?: number }\nfunction f(x: J): number { const { k = 3 } = x; return k; }\n",
    );
}

/// `line` of each number below `count`, its `#` the number.
fn many(count: usize, line: &str) -> String {
    (0..count)
        .map(|index| line.replace('#', &index.to_string()))
        .collect()
}

/// `line` of each number from 1 to `count`, its `#` the number and its `@` the
/// one before.
fn chain(count: usize, line: &str) -> String {
    (1..=count)
        .map(|index| {
            line.replace('#', &index.to_string())
                .replace('@', &(index - 1).to_string())
        })
        .collect()
}

#[test]
fn many_and_deep_forms_are_lowered_in_linear_time() {
    let sources = [
        // The uses of a class before it is defined: one walk of the file.
        format!(
            "function v(): number {{ return 1; }}\n{}v();\n{}",
            many(2_000, "function w#(): void { D#.x = v(); }\n"),
            many(2_000, "class D# { static x = 1; }\n"),
        ),
        // The brand tests of static members: a look at each member's nodes.
        many(
            400,
            "class B#<T> { #v = #; static p(o: object): number { return #v in o ? o.#v : 0; } }\n"
                .replace("#v", "\u{1}v")
                .as_str(),
        )
        .replace('\u{1}', "#"),
        // An alias of an alias of a tuple, and an interface of an interface
        // over an array, of a rest parameter.
        format!(
            "type V0<U extends unknown[]> = [string, ...U];\n{}function f<A extends unknown[]>(g: (...a: V300<A>) => number, ...a: A): number {{ return g(\"x\", ...a); }}\n",
            chain(300, "type V#<U extends unknown[]> = V@<U>;\n"),
        ),
        format!(
            "interface I0<T> extends Array<T> {{}}\n{}{}",
            chain(200, "interface I#<T> extends I@<T> {}\n"),
            many(
                20,
                "function f#(...x: I200<string>): number { return x.length; }\n"
            ),
        ),
        // Intersections that name themselves through a member.
        many(
            800,
            "class O# { v = 1; is(): this is O# & { v: number } { return true; } }\nfunction f#(o: O#): number { return o.is() ? o.v : 0; }\n",
        ),
        // Views over views of a class's instance beside another.
        format!(
            "function f<T extends Set<number>>(m: {}T{} | Set<string>): number {{ return m.size; }}\n",
            "Readonly<".repeat(80),
            ">".repeat(80)
        ),
        // Values of many type parameters told apart by their classes.
        format!(
            "function f<{}>(m: {} | string[]): unknown {{ return m[0]; }}\n",
            many(400, "T# extends Uint8Array, "),
            (0..400)
                .map(|index| format!("T{index}"))
                .collect::<Vec<_>>()
                .join(" | ")
        ),
        // The elements a call leaves out.
        format!(
            "function g(...a: [{}]): number {{ return a.length; }}\n{}",
            many(800, "void, "),
            many(200, "const z#: number = g();\n")
        ),
        // Names that a parameter's default lacks.
        format!(
            "function f({{ q: {{ {}length = 1 }} }} = {{ q: {{}} }}): number {{ return length; }}\n",
            many(300, "u# = #, ")
        ),
    ];
    for source in sources {
        let start = Instant::now();
        lowered(&source);
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(15),
            "{elapsed:?}: {}",
            source.chars().take(200).collect::<String>()
        );
    }
}

/// Asserts the messages of `source`.
#[track_caller]
fn reports(source: &str, expected: &[&str]) {
    let found = messages(source);
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_field_through_super_is_read_only_where_no_prototype_has_its_name() {
    // D-1933: the key read of an object that has none (`IndexAccess`), so row
    // `missing-value` decides its use.
    let base = "class A { d = 5; get g(): number { return 1; } m(): number { return 1; } }\n\
                class M extends A { override m = (): number => 2; toString = (): string => \"o\"; }\n";
    let read = |member: &str| {
        format!("{base}class B extends M {{ t(): unknown {{ return {member}; }} }}\n")
    };
    let typed_ast = lowered(&read("super[\"d\"]"));
    let reads = (0..typed_ast.exprs_len())
        .filter(|index| {
            let id = ExprId(u32::try_from(*index).unwrap());
            matches!(
                typed_ast.try_expr(id).unwrap().kind,
                TypedExprKind::IndexAccess { .. }
            )
        })
        .count();
    assert_eq!(reads, 1);
    // A prototype has the name behind the field: a method of the base's base,
    // `Object`'s, or a class's of the global scope.
    for member in ["super[\"m\"]", "super[\"toString\"]"] {
        reports(
            &read(member),
            &[&not_lowered(&format!(
                "the member `{member}` of a base read through `super`"
            ))],
        );
    }
    reports(
        "class B extends Error { t(): string { return super[\"message\"]; } }\n",
        &[&not_lowered(
            "the member `super[\"message\"]` of a base read through `super`",
        )],
    );
    lowered(&read("super[\"g\"]"));
    // A write through it that reads it first.
    for write in ["super[\"d\"] += 1", "super[\"d\"]++"] {
        reports(
            &format!("{base}class B extends A {{ t(): void {{ {write}; }} }}\n"),
            &[&not_lowered(
                "the member `super[\"d\"]` of a base written through `super`",
            )],
        );
    }
    // Beside an error of a member of what it reads, nothing more is reported.
    let found = messages(&read("super[\"d\"].missing"));
    assert!(
        matches!(found.as_slice(), [only] if only.contains("does not exist")),
        "{found:?}"
    );
    // By its name TypeScript rejects it (TS2855).
    let found = messages(&read("super.d"));
    assert!(
        matches!(found.as_slice(), [only] if only.contains("is not accessible in the child class via super")),
        "{found:?}"
    );
}

#[test]
fn a_field_read_through_super_is_stored_as_a_missing_read_is() {
    // Row `missing-read-storage`: decided before the classes are lowered.
    let source = |using: &str| {
        format!(
            "let held: number | undefined;\nclass A {{ d = 5; }}\nclass B extends A {{ t(): unknown {{ held = super[\"d\"]; return {using}; }} }}\n"
        )
    };
    lowered(&source("held ?? 1"));
    let found = messages(&source("held + 1"));
    assert!(
        matches!(found.as_slice(), [only] if only.contains("`held` may hold the missing value")),
        "{found:?}"
    );
}

#[test]
fn a_field_through_super_down_a_long_chain_is_found_in_linear_time() {
    // (A chain of classes has a cost of its own, which the same chain with no
    // `super` tells.)
    let time = |read: &str| {
        let mut source = "class C0 { d = 0; }\n".to_string();
        for index in 1..250 {
            let above = index - 1;
            writeln!(
                source,
                "class C{index} extends C{above} {{ override d = {index}; t{index}(): number {{ return {read} ?? 1; }} }}"
            )
            .unwrap();
        }
        let started = Instant::now();
        lowered(&source);
        started.elapsed()
    };
    time("super[\"d\"]");
    let (without, with) = (time("[this.d][0]"), time("super[\"d\"]"));
    assert!(
        with < without.saturating_mul(2) + Duration::from_millis(300),
        "{without:?} {with:?}"
    );
}

#[test]
fn an_optional_call_of_a_local_that_holds_a_missing_read_lowers() {
    // I-3566: the local is no element access.
    for holder in [
        "const f = r[\"f\"];",
        "let f = r[\"f\"];",
        "const f = xs[0];",
        "const [f] = xs;",
        "const f: (() => number) | undefined = xs[0];",
    ] {
        lowered(&format!(
            "function g(r: Record<string, () => number>, xs: (() => number)[]): number {{ {holder} return f?.() ?? 1; }}\n"
        ));
    }
}

#[test]
fn a_modifier_typescript_rejects_is_its_error_alone() {
    // D-1935: the lowering refuses the declaration for the modifier alone.
    for member in [
        "async constructor() {}",
        "static constructor() {}",
        "export foo(): void {}",
        "static const h = 1;",
        "in x: number = 1;",
        "async get x(): number { return 1; }",
        // A constructor has no name for TS1248 to be at.
        "const constructor() {}",
        "static const constructor() {}",
        "const private constructor() {}",
        // Of two rejected ones TypeScript reports the first.
        "async static constructor() {}",
    ] {
        let found = messages(&format!("class C {{ {member} }}\n"));
        assert!(
            matches!(found.as_slice(), [only] if !only.contains("cannot lower")),
            "{member}: {found:?}"
        );
    }
    let found = messages("class C extends { }\n");
    assert_eq!(found, ["'extends' list cannot be empty."]);
    // One it accepts and the lowering does not reach is refused as before.
    let found = messages("class C { async m(): Promise<void> {} }\n");
    assert!(
        found.contains(&not_lowered("a `MethodDeclaration`")),
        "{found:?}"
    );
    for statement in [
        "async export function f() {}",
        "async public const x = 1;",
        "async accessor function f() {}",
        "async declare const x = 1;",
    ] {
        let found = messages(&format!("{statement}\n"));
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|message| !message.contains("cannot lower")),
            "{statement}: {found:?}"
        );
    }
    // The gate's error of a script's `declare`, after `export` too.
    for statement in [
        "export declare class A { x: number; }",
        "export declare enum E { a }",
        "declare class A { x: number; }",
        "export declare const x: number;",
    ] {
        reports(
            &format!("{statement}\n"),
            &["`declare` is not allowed in a script"],
        );
    }
}

#[test]
fn a_utility_over_a_parameter_of_no_bound_is_read_at_unknown() {
    // I-2937, form 5 (D-1749): what each gives is parity `1481_*`.
    let foo = "interface Foo { foo: string; }\n";
    for generics in [
        "T",
        "T extends unknown",
        "U, T extends U",
        "U, K extends keyof U, T extends U[K]",
    ] {
        lowered(&format!(
            "{foo}function f<{generics}>(p: Readonly<T & Foo>): string {{ const {{ foo }} = p; return p.foo + foo; }}\n"
        ));
    }
    let chain = (1..60).fold("T0".to_string(), |mut written, index| {
        write!(written, ", T{index} extends T{}", index - 1).unwrap();
        written
    });
    lowered(&format!(
        "{foo}function f<{chain}>(p: Readonly<T59 & Foo>): string {{ return p.foo; }}\n"
    ));
    // A circular bound has none: TypeScript's error alone.
    reports(
        &format!(
            "{foo}function f<T extends T>(p: Readonly<T & Foo>): string {{ return p.foo; }}\n"
        ),
        &["Type parameter 'T' has a circular constraint."],
    );
    let found = messages(&format!(
        "{foo}function f<T>(p: Readonly<T & Foo>): string {{ return p.bar; }}\n"
    ));
    assert!(
        matches!(found.as_slice(), [only] if only.contains("does not exist")),
        "{found:?}"
    );
}
