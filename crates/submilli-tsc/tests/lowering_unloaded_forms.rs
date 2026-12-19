//! The internal failures and the trees the back end did not load that the
//! full lowering left (INT-077, D-552), through the API: an element of a
//! union of a class's instance and an array by an array index (I-467), a
//! built-in's member named by an element access in an optional chain
//! (I-470), a spread and a rest of a value of a generic mapped type
//! intersected with an object type (I-464), a class expression a type
//! meets before the walk reaches it (I-465), and a pattern of a `this`
//! narrowed to one class held at TypeScript's `this & Other` (I-476): the
//! tree's form, the refusals left and the bounds. The parity crate runs
//! such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/791_*` to `794_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedExpr, TypedExprKind, TypedObjectMember, TypedStmt, TypedStmtKind,
};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic's text in `source` and its message.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message)
        })
        .collect()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn stmts(typed_ast: &TypedAst) -> Vec<&TypedStmt> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The element reads of `typed_ast` at a constant index: the receiver's
/// type, the index and the read's type.
fn constant_index_reads(typed_ast: &TypedAst) -> Vec<(Type, f64, Type)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { receiver, index } => match expr(typed_ast, *index).kind {
                TypedExprKind::Number(at) => {
                    Some((expr(typed_ast, *receiver).ty.clone(), at, e.ty.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The names of the fields `typed_ast` reads by name, with the receiver's
/// type.
fn field_reads(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess {
                receiver,
                name: read,
                ..
            } if read.name == name => Some(expr(typed_ast, *receiver).ty.clone()),
            _ => None,
        })
        .collect()
}

const CLASS_A: &str = "class A {\n  0 = \"a0\";\n  x = 1;\n}\n";

#[test]
fn an_array_s_element_beside_a_class_s_field_is_read_by_index() {
    let array = Type::Array(Box::new(Type::Number));
    for (read, parameters) in [
        ("u[k]", "u: A | number[], k: 0"),
        ("u[0]", "u: A | number[]"),
        ("(u)[0]", "u: A | number[]"),
    ] {
        let source = format!(
            "{CLASS_A}function r({parameters}): string | number {{\n  return {read};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        // The array's group by index, the class's field by name.
        assert_eq!(
            constant_index_reads(&typed_ast),
            [(array.clone(), 0.0, Type::Number)],
            "{source}"
        );
        assert_eq!(field_reads(&typed_ast, "0").len(), 1, "{source}");
        assert!(
            matches!(field_reads(&typed_ast, "0").as_slice(), [Type::ClassRef { name, .. }] if name == "A"),
            "{source}"
        );
    }
    // In an optional chain, at TypeScript's type of the read, which holds
    // the chain's `undefined`: a missing element is `undefined`.
    let typed_ast = lowered(&format!(
        "{CLASS_A}function r(u: A | number[] | undefined): unknown {{\n  return u?.[0];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    assert_eq!(
        constant_index_reads(&typed_ast),
        [(array, 0.0, Type::union(vec![Type::Number, Type::Undefined]))]
    );
}

#[test]
fn objects_of_no_class_beside_an_array_read_the_index_by_name_on_the_union() {
    // The objects of a union are one group, which reads the name on the
    // union itself (whatever object the value is), as the base did: no
    // element read by index.
    let typed_ast = lowered(
        "type O = { 0: string; x: number };\nfunction r(u: O | number[], k: 0): string | number {\n  return u[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(constant_index_reads(&typed_ast).is_empty());
    assert!(matches!(
        field_reads(&typed_ast, "0").as_slice(),
        [Type::Union(_)]
    ));
    // An element of a union of a class's instance and tuples by a key of a
    // number: refused, as at the base. (Of a union of an index signature's
    // object and an array: the array told apart by `Array.isArray` since
    // INT-120, parity script 835.) (PRF-021, D-935: its key `k` is row
    // `generic-limits`' STC0077, the receiver a union with a tuple.)
    lowered(&format!(
        "{CLASS_A}function r(u: {{ [k: number]: string }} | number[], k: 0): unknown {{\n  return u[k];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    let source = format!(
        "{CLASS_A}function r(u: A | [number, number], k: 0): unknown {{\n  return u[k];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    assert_eq!(
        located(&source),
        [
            (
                "k".to_string(),
                "A value of type 'A | [number, number]', which may be a tuple, is indexed by a key that is no numeric literal; this language profile reads a tuple's element only by a numeric literal.".to_string()
            ),
            (
                "u[k]".to_string(),
                not_lowered("the element `u[k]` of a union of types")
            )
        ],
        "{source}"
    );
}

#[test]
fn an_array_s_element_beside_a_class_s_field_is_written_by_index() {
    // (PRF-021, D-935: each write through `u` is row
    // `union-member-write`'s STC0075.)
    let typed_ast = lowered_writing(
        "class N {\n  0 = 1;\n}\nfunction r(u: N | number[], k: 0): unknown {\n  u[k] = 7;\n  u[0] += 1;\n  return u[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["u[k]", "u[0]"],
    );
    let array = Type::Array(Box::new(Type::Number));
    let stores: Vec<(Type, f64, Type)> = stmts(&typed_ast)
        .into_iter()
        .filter_map(|s| match &s.kind {
            TypedStmtKind::AssignIndex {
                receiver,
                index,
                elem_ty,
                ..
            } => match expr(&typed_ast, *index).kind {
                TypedExprKind::Number(at) => {
                    Some((expr(&typed_ast, *receiver).ty.clone(), at, elem_ty.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    // The write and the compound assignment's store.
    assert_eq!(
        stores,
        [
            (array.clone(), 0.0, Type::Number),
            (array, 0.0, Type::Number)
        ]
    );
    // Of a type parameter's array (`A | T`, `T extends number[]`): viewed
    // through its bound, as the read views it.
    let typed_ast = lowered_writing(
        "class N {\n  0 = 1;\n}\nfunction r<T extends number[]>(u: N | T): unknown {\n  u[0] = 7;\n  u[0] += 1;\n  return u[0];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["u[0]", "u[0]"],
    );
    let generic_stores = stmts(&typed_ast)
        .into_iter()
        .filter(|s| match &s.kind {
            TypedStmtKind::AssignIndex { receiver, .. } => matches!(
                &expr(&typed_ast, *receiver).ty,
                Type::Refined { ty, .. } if **ty == Type::Array(Box::new(Type::Number))
            ),
            _ => false,
        })
        .count();
    assert_eq!(generic_stores, 2);
    let typed_ast = lowered_writing(
        "class N {\n  0 = 1;\n}\nfunction r(u: N | number[], k: 0): unknown {\n  u[k] = 7;\n  u[0] += 1;\n  return u[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["u[k]", "u[0]"],
    );
    let field_stores = stmts(&typed_ast)
        .into_iter()
        .filter(|s| matches!(&s.kind, TypedStmtKind::AssignField { name, .. } if name.name == "0"))
        .count();
    assert_eq!(field_stores, 2);
}

#[test]
fn a_member_by_an_element_access_in_a_chain_is_of_the_member_s_type() {
    for (receiver, access) in [
        ("t: number[] | undefined, k: \"length\"", "t?.[k]"),
        ("t: number[] | undefined", "t?.[\"length\"]"),
        ("t: string | undefined, k: \"length\"", "t?.[k]"),
        ("t: Map<string, number> | undefined, k: \"size\"", "t?.[k]"),
    ] {
        let source = format!(
            "function f({receiver}): number {{\n  return {access} ?? -1;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let reads: Vec<Type> = exprs(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::InterfacePropertyAccess { .. } => Some(e.ty.clone()),
                // A class's accessor (`Map#size`, a class since SUB-489,
                // INT-123).
                TypedExprKind::FieldAccess { name, .. } if name.name == "size" => {
                    Some(e.ty.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(reads, [Type::Number], "{source}");
    }
    // An element that may be missing keeps the chain's `undefined`: an
    // array's by a number, and a union's member some of whose values read
    // it through an index signature (TypeScript's `WritePartial`), by
    // either access (round 2).
    for (receiver, access) in [
        (
            "t: { x: number } | Record<string, number> | undefined",
            "t?.x",
        ),
        ("t: number[] | undefined, i: number", "t?.[i]"),
        (
            "t: { x: number } | Record<string, number> | undefined",
            "t?.[\"x\"]",
        ),
    ] {
        let source = format!(
            "function f({receiver}): number {{\n  return {access} ?? -1;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let read = exprs(&typed_ast)
            .into_iter()
            .find(|e| {
                matches!(
                    e.kind,
                    TypedExprKind::IndexAccess { .. } | TypedExprKind::FieldAccess { .. }
                )
            })
            .map(|e| e.ty.clone());
        assert_eq!(
            read,
            Some(Type::union(vec![Type::Number, Type::Undefined])),
            "{source}"
        );
    }
}

/// The casts of `typed_ast` whose value is an object literal: the
/// literal's members, its fields' count and the cast's type.
fn literal_views(typed_ast: &TypedAst) -> Vec<(Vec<TypedObjectMember>, usize, Type)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check: None,
            } => match &expr(typed_ast, *value).kind {
                TypedExprKind::ObjectLiteral { members, fields } => {
                    Some((members.clone(), fields.len(), target_ty.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_spread_of_a_generic_mapped_type_s_intersection_is_built_by_name() {
    // The intersection the tree types as its object part: the literal of
    // `{}` built by name, viewed as that object type.
    for (parameter, bound) in [
        ("Partial<T> & { t?: 1 }", "object"),
        ("Readonly<T> & { t: 1 }", "object"),
        ("Partial<T> & { extra: number }", "{ w: number }"),
    ] {
        let source = format!(
            "function f<T extends {bound}>(o: {parameter}): unknown {{\n  const r = {{ ...o }};\n  return r;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let views = literal_views(&typed_ast);
        assert!(
            matches!(views.as_slice(), [(members, 0, Type::Object { .. })]
                if matches!(members.as_slice(), [TypedObjectMember::Spread { .. }])),
            "{source}\n{views:#?}"
        );
    }
    // Beside a written property: the literal of computed keys, of the
    // object type itself, with no view (the base's form, INT-032).
    let typed_ast = lowered(
        "function f<T extends object>(o: Partial<T> & { t?: 1 }): unknown {\n  const r = { ...o, b: 2 };\n  return r;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(literal_views(&typed_ast).is_empty());
    // Of a type parameter whose bound is a class's instance, alone or in
    // an intersection: TypeScript types the copy with the class's
    // methods, which JavaScript's copy has not: refused as a spread of `T`
    // is (row `generic-instance-spread`, owner PRF-009).
    for (parameter, printed) in [
        ("Partial<T> & { t: 1 }", "Partial<T> & { t: 1; }"),
        ("Required<T>", "Required<T>"),
        (
            "Readonly<T> & { t?: 1 }",
            "Readonly<T> & { t?: 1 | undefined; }",
        ),
        // (Round 2: a class's instance beside the mapped type, and mapped
        // types over generic types whose bound holds one.)
        ("Partial<U> & K", "Partial<U> & K"),
        ("Required<V[\"a\"]>", "Required<V[\"a\"]>"),
        ("Partial<T & { x: 1 }>", "Partial<T & { x: 1; }>"),
        (
            "Partial<NonNullable<T>> & { t?: 1 }",
            "Partial<NonNullable<T>> & { t?: 1 | undefined; }",
        ),
    ] {
        let source = format!(
            "class K {{\n  k = 1;\n  m(): number {{\n    return 2;\n  }}\n}}\nfunction f<T extends K, U extends object, V extends {{ a: K }}>(o: {parameter}): unknown {{\n  const r = {{ ...o }};\n  return r;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(
            diagnostics[0].message,
            not_lowered(&format!("the spread of a value of type `{printed}`")),
            "{source}"
        );
        assert!(
            diagnostics[0].notes[0]
                .1
                .contains("generic-instance-spread")
        );
    }
    // An object rest of such a value: built by name, viewed as the rest's
    // type (`Omit`'s, as at the base).
    let typed_ast = lowered(
        "function f<T extends object>(o: Partial<T> & { t?: 1; b: number }): unknown {\n  const { b, ...r } = o;\n  return r;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let views = literal_views(&typed_ast);
    assert!(
        matches!(views.as_slice(), [(_, 0, Type::AliasRef { .. })]),
        "{views:#?}"
    );
}

#[test]
fn a_class_expression_a_type_meets_first_is_refused_at_its_place() {
    // A pattern's later default, whose initializer's type holds the
    // class's instance before the walk reaches the expression: in a
    // function, at the top level, in an object pattern, with a base.
    for (statement, class) in [
        ("const [a, t = new (class {})()] = [1];", "class {}"),
        (
            "const { a, t = new (class { z = 1; })() } = { a: 1 };",
            "class { z = 1; }",
        ),
        (
            "const [a, t = new (class extends B {})()] = [1];",
            "class extends B {}",
        ),
    ] {
        for inside in [true, false] {
            let source = if inside {
                format!(
                    "class B {{\n  b = 1;\n}}\nfunction main(): number {{\n  {statement}\n  return a;\n}}\n"
                )
            } else {
                format!(
                    "class B {{\n  b = 1;\n}}\n{statement}\nfunction main(): number {{\n  return a;\n}}\n"
                )
            };
            let found = located(&source);
            assert_eq!(
                found,
                [(class.to_string(), not_lowered("a class expression"))],
                "{source}"
            );
        }
    }
    // (INT-095's round 12) A class declared below the top level, in a
    // closure of such a default, whose instance the default's value holds:
    // refused at its place too, whether a member's name or body reads the
    // pattern's earlier name or not.
    for (statement, class) in [
        (
            "const [s, t = ((): object => {\n  class C {\n    m() {\n      return 1;\n    }\n  }\n  return new C();\n})()] = [\"m\"];",
            "class C {\n    m() {\n      return 1;\n    }\n  }",
        ),
        (
            "const [s, t = ((): object => {\n  class C {\n    m() {\n      return s;\n    }\n  }\n  return new C();\n})()] = [\"m\"];",
            "class C {\n    m() {\n      return s;\n    }\n  }",
        ),
    ] {
        let source = format!("{statement}\nfunction main(): number {{\n  return 0;\n}}\n");
        let found = located(&source);
        assert_eq!(
            found,
            [(
                class.to_string(),
                not_lowered("the class `C` declared below the top level")
            )],
            "{source}"
        );
    }
    // Beside another error, the search that error starts reports the class
    // at its place as the base does (this refusal stays the walk's end
    // case only of a script with no other error).
    let source = "function g(x: symbol): void {}\nconst [s, t = ((): object => {\n  class C {\n    m() {\n      return 1;\n    }\n  }\n  return new C();\n})()] = [\"m\"];\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [
            ("symbol".to_string(), not_lowered("the type `symbol`")),
            (
                "class C {\n    m() {\n      return 1;\n    }\n  }".to_string(),
                not_lowered("the class `C` declared below the top level")
            )
        ],
        "{source}"
    );
    // One inside a construct refused already (a `new` of it, a parameter's
    // pattern), or whose instance no construct is rooted at (a function
    // refused at its parameter whose body returns it), has that error
    // alone: no refusal of its own.
    for (source, text, construct) in [
        (
            // (`unknown?`: an empty class's instance is no `object` in
            // `submilli` mode, row `empty-object-type`, D-906.)
            "function f([a, t = new (class {})()]: [number, unknown?]): number {\n  return a;\n}\nfunction main(): number {\n  return f([1]);\n}\n",
            "new (class {})()",
            "a `new` of a value of type `typeof (Anonymous class)`",
        ),
        (
            "function f(x: symbol): unknown {\n  return class {};\n}\nfunction main(): number {\n  return 0;\n}\n",
            "symbol",
            "the type `symbol`",
        ),
    ] {
        assert_eq!(
            located(source),
            [(text.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
    // Of a function's result, the function read before the walk reaches
    // its body (the base's internal failure too).
    for source in [
        "function g() {\n  return new (class { z = 1; })();\n}\nfunction main(): number {\n  return g().z;\n}\n",
        "class K {\n  a = new (class { z = 1; })();\n  b(): number {\n    return this.a.z;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].1, not_lowered("a class expression"), "{source}");
    }
    // One the walk reaches is refused there, once, though a later type
    // meets it too. (A class of a member: the array's union would absorb
    // `1` into an empty class's instance, row `nominal-classes`' error.)
    let source = "function main(): number {\n  const x = [1, new (class { z = 1; })()];\n  const y = x;\n  return y.length;\n}\n";
    let found = located(source);
    assert_eq!(
        found,
        [(
            "class { z = 1; }".to_string(),
            not_lowered("a class expression")
        )],
        "{source}"
    );
}

#[test]
fn many_class_expressions_a_type_meets_first_are_refused_in_bounded_time() {
    let count = 2_000;
    let mut source = String::from("function main(): number {\n  return 0;\n}\n");
    for index in 0..count {
        write!(
            source,
            "function f{index}(): number {{\n  const [a, t = new (class {{}})()] = [{index}];\n  return a;\n}}\n"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    let found = located(&source);
    let elapsed = started.elapsed();
    let others: Vec<&(String, String)> = found
        .iter()
        .filter(|(text, message)| {
            text != "class {}" || *message != not_lowered("a class expression")
        })
        .collect();
    assert!(others.is_empty(), "{others:#?}");
    assert_eq!(found.len(), count);
    assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
}

/// A class `C` whose method's `this` is narrowed to `Other` (unrelated:
/// no value reaches the branch) by `guard`, with `body` in the branch.
fn narrowed(guard: &str, body: &str) -> String {
    format!(
        "class Other {{\n  a = 1;\n  t = 5;\n  self(): this | undefined {{\n    return this;\n  }}\n}}\nfunction isOther(x: unknown): x is Other {{\n  return x instanceof Other;\n}}\nfunction id<U>(u: U): U {{\n  return u;\n}}\nclass C {{\n  c = 3;\n  m(): unknown {{\n    if ({guard}) {{\n      {body}\n    }}\n    return 0;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    )
}

#[test]
fn a_pattern_of_a_held_this_narrowed_to_one_class_reads_its_members() {
    for guard in ["this instanceof Other", "isOther(this)"] {
        for body in [
            "const u = this;\n      const { t, a } = u;\n      return t + a;",
            "for (const { t } of [this]) {\n        return t;\n      }\n      return 1;",
            "[this].forEach(({ a }) => {});\n      return 1;",
            "const { t } = id(this);\n      return t;",
            "const u = this.self()!;\n      const { a } = u;\n      return a;",
            "const u = this;\n      const { t = 2, ...r } = u;\n      return t + r.c;",
            "const { a: b, ...s } = this;\n      return b + s.t;",
        ] {
            let source = narrowed(guard, body);
            let typed_ast = lowered(&source);
            // Each name is read by name off the value held at its type,
            // the class's instance refined by the part it is narrowed to,
            // or the part's instance.
            assert!(
                exprs(&typed_ast).iter().any(|e| matches!(
                    &e.kind,
                    TypedExprKind::FieldAccess { name, .. } if name.name == "t" || name.name == "a"
                )),
                "{source}"
            );
        }
    }
    // A rest of `this` whose class has a method typed by its `this`: the
    // rest's type is generic (its `this`), which the tree writes as an
    // object type: built by name, viewed as that type.
    let typed_ast = lowered(&narrowed(
        "this instanceof Other",
        "const { a: b, ...s } = this;\n      return b + s.t;",
    ));
    let views = literal_views(&typed_ast);
    assert!(
        matches!(views.as_slice(), [(_, 0, Type::Object { .. })]),
        "{views:#?}"
    );
}

#[test]
fn a_member_of_a_held_this_beside_another_part_reads_through_its_part() {
    // Beside an `in` guard's part, the value's members are read through
    // the part of TypeScript's `this & Other & Record<"z", unknown>` that
    // declares each, which the tree's intersection holds (refused with
    // owner INT-097 at the base; I-476), held or an array's element (a
    // `for…of` head), of a class of a method typed by its `this` or not.
    for body in [
        "const u = this;\n      const { t } = u;\n      return t;",
        "for (const { t } of [this]) {\n        return t;\n      }\n      return 1;",
        "const u = this;\n      const { z } = u;\n      return z;",
        "const { t } = this;\n      return t;",
        "const u = this;\n      return u.t;",
    ] {
        let source = narrowed("this instanceof Other && \"z\" in this", body);
        lowered(&source);
        lowered(&source.replace("  self(): this | undefined {\n    return this;\n  }\n", ""));
    }
}
