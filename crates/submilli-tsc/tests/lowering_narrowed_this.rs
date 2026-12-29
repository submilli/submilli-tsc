//! A `this` narrowed to no subclass, of a generic subclass or through
//! commas, a `this` narrowed to an unrelated class, a rest of a pattern of
//! `this`, a call through `super` by a key that is no literal and a `new`
//! of `this` run on a generic subclass (INT-075, D-499), through the API:
//! the tree's form, the refusals with their owners, programs with errors
//! and the bounds. The parity crate runs such trees through upstream's back
//! end (`submilli-tsc-contract-parity/tests/lowering/740_*` to `744_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// Each diagnostic's text in `source`, its message and its first note.
fn located(source: &str) -> Vec<(String, String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let note = diagnostic
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default();
            (source[start..end].to_string(), diagnostic.message, note)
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

fn stmts(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The classes the tree's `instanceof` tests name, with their arguments.
fn tested(typed_ast: &TypedAst) -> Vec<(String, Vec<Type>)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstanceOf {
                class: Type::ClassRef { name, args, .. },
                ..
            } => Some((name.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// The classes the tree views a value as with no check, with their
/// arguments.
fn class_views(typed_ast: &TypedAst) -> Vec<(String, Vec<Type>)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::ClassRef { name, args, .. },
                check: None,
                ..
            } => Some((name.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// The names of the temporaries that hold a value at an object type of an
/// own property alone (`#own_<n>`), with the property's names.
fn own_views(typed_ast: &TypedAst) -> Vec<Vec<String>> {
    stmts(typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::Const {
                name,
                ty: Type::Object { fields, .. },
                ..
            } if name.name.starts_with("#own_") => Some(
                fields
                    .iter()
                    .map(|(name, field)| {
                        assert!(field.optional, "{name}");
                        name.clone()
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

const GENERIC_SUBCLASS: &str = "interface Greeter {\n  greet(): string;\n}\nclass C {\n  isGreeter(): this is Greeter {\n    return this instanceof D;\n  }\n  read(): unknown {\n    if (\"z\" in this) {\n      return this.z;\n    }\n    return 0;\n  }\n  call(): string {\n    if (this.isGreeter()) {\n      return this.greet();\n    }\n    return \"none\";\n  }\n}\nclass D<T> extends C {\n  z!: T;\n  greet(): string {\n    return \"d\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";

#[test]
fn a_generic_subclass_s_member_of_a_narrowed_this_is_read_at_unknown_arguments() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // `z: T` read as the access's `unknown`; a method of no type parameter
    // (I-374): each on the value viewed as `D<unknown>`, which `instanceof`
    // tests whatever its arguments are. (The guard's own `this instanceof
    // D` is the first test; the call's held callee, of the rest's own
    // property, tests too.)
    let typed_ast = lowered(GENERIC_SUBCLASS);
    let at_unknown = ("D".to_string(), vec![Type::Unknown]);
    assert_eq!(tested(&typed_ast), vec![at_unknown.clone(); 4]);
    assert_eq!(class_views(&typed_ast), vec![at_unknown; 2]);
}

#[test]
fn the_rest_of_a_narrowed_this_reads_its_own_property() {
    // An instance of `C` that no subclass declaring `z` is reads the own
    // property a write gave it, or `undefined` (JavaScript's `1` here),
    // by name on the value held at `{ z?: unknown }`. (Cast there: held
    // at it by an assignment, `C`, which declares no `z`, is row
    // `optional-member-width`'s error, O-33, PRF-020.)
    let typed_ast = lowered(
        "class C {\n  t(): unknown {\n    if (\"z\" in this) {\n      return this.z;\n    }\n    return \"none\";\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number {\n  const c = new C();\n  const o = c as { z?: number; t(): unknown };\n  o.z = 1;\n  return c.t() === 1 ? 0 : 1;\n}\n",
    );
    assert_eq!(own_views(&typed_ast), [["z"]]);
    let own_read = exprs(&typed_ast).into_iter().any(|e| match &e.kind {
        TypedExprKind::FieldAccess { receiver, name, .. } if name.name == "z" => matches!(
            &expr(&typed_ast, *receiver).kind,
            TypedExprKind::Sequence { .. }
        ),
        _ => false,
    });
    assert!(own_read);
    // By a literal key too.
    let typed_ast = lowered(
        "class C {\n  t(): unknown {\n    if (\"z\" in this) {\n      return this[\"z\"];\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(own_views(&typed_ast), [["z"]]);
}

#[test]
fn an_own_property_s_function_is_called_with_the_instance() {
    let _trusted = common::trusting_guards();
    // A guard's member called on an instance whose class does not declare
    // it: the function its own property holds, called with the instance as
    // `this` (JavaScript's `TypeError` where it holds none: the held
    // callee asserted present).
    let typed_ast = lowered(
        "interface Greeter {\n  greet(): string;\n}\nclass C {\n  isGreeter(): this is Greeter {\n    return \"greet\" in this;\n  }\n  t(): string {\n    if (this.isGreeter()) {\n      return this.greet();\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  greet(): string {\n    return \"d\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(own_views(&typed_ast), [["greet"]]);
    let called = exprs(&typed_ast).into_iter().any(|e| {
        matches!(
            &e.kind,
            TypedExprKind::CallClosure {
                receiver: Some(_),
                ..
            }
        )
    });
    assert!(called);
}

#[test]
fn a_narrowed_this_s_member_is_written_by_the_value_s_class() {
    let _trusted = common::trusting_guards();
    // `=`, by a literal key, an assignment pattern's target, as a value,
    // and a logical assignment under a
    // guard whose member may be `undefined` (I-377): each subclass's field
    // on its view, the rest's own property on the value held at an object
    // type of it alone. (A read of a guard's member that holds no
    // `undefined`: the next test.)
    let typed_ast = lowered(
        "interface Z {\n  z?: number;\n}\nclass C {\n  isZ(): this is Z {\n    return this instanceof D;\n  }\n  t(): number {\n    if (\"z\" in this) {\n      this.z = 1;\n      this[\"z\"] = 2;\n      [this.z] = [5];\n      const r = (this.z = 3);\n      return r;\n    }\n    if (this.isZ()) {\n      this.z ??= 5;\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  z = 4;\n}\nclass E extends C {\n  z: unknown = \"e\";\n}\nfunction main(): number {\n  return new D().t();\n}\n",
    );
    let writes: Vec<String> = stmts(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignField { receiver, name, .. } if name.name == "z" => {
                Some(match &expr(&typed_ast, *receiver).kind {
                    TypedExprKind::Cast {
                        target_ty: Type::ClassRef { name, .. },
                        ..
                    } => name.clone(),
                    TypedExprKind::Sequence { .. } => "own".to_string(),
                    other => format!("{other:?}"),
                })
            }
            _ => None,
        })
        .collect();
    // Four writes of `"z" in this` and the guard's, each by `D`, `E` and
    // the rest.
    assert_eq!(
        writes.iter().filter(|w| *w == "own").count(),
        5,
        "{writes:?}"
    );
    assert_eq!(writes.iter().filter(|w| *w == "D").count(), 5, "{writes:?}");
    assert_eq!(writes.iter().filter(|w| *w == "E").count(), 5, "{writes:?}");
}

#[test]
fn a_guards_member_of_no_undefined_is_the_own_property_asserted_present() {
    let _trusted = common::trusting_guards();
    // I-373: an assertion that proves what it says, and a guard of the
    // class's `this` whose own row's error the program has: the subclass's
    // field on its view, the rest's own property, asserted present.
    let source = |guard: &str, test: &str| {
        format!(
            "interface Tagged {{\n  tag: string;\n}}\nclass C {{\n  {guard}\n  t(): string {{\n    {test}\n  }}\n}}\nclass D extends C {{\n  tag = \"d\";\n}}\nfunction main(): string {{\n  return new D().t();\n}}\n"
        )
    };
    let asserted = source(
        "must(): asserts this is Tagged {\n    if (!(this instanceof D)) {\n      throw new Error(\"no\");\n    }\n  }",
        "this.must();\n    return this.tag;",
    );
    let (_, diagnostics) = common::typecheck_to_typed_ast(&asserted, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let guarded = source(
        "is(): this is Tagged {\n    return this instanceof D;\n  }",
        "return this.is() ? this.tag : \"none\";",
    );
    for source in [asserted, guarded] {
        let typed_ast = lowered(&source);
        let asserted: Vec<&TypedExpr> = exprs(&typed_ast)
            .into_iter()
            .filter(|e| match &e.kind {
                TypedExprKind::NonNullAssert { value } => matches!(
                    &expr(&typed_ast, *value).kind,
                    TypedExprKind::FieldAccess { name, .. } if name.name == "tag"
                ),
                _ => false,
            })
            .collect();
        assert_eq!(asserted.len(), 1, "{source}");
        assert_eq!(asserted[0].ty, Type::String);
        assert_eq!(own_views(&typed_ast), [["tag".to_string()]]);
    }
}

#[test]
fn a_write_of_a_value_a_subclass_does_not_hold_is_the_rows_error_alone() {
    let _fields = common::asserting_fields();
    // Row `narrowed-this-member-write`'s STC0081 (O-173, PRF-028), which
    // covers the lowering's refusal of the same write.
    for (source, at, class) in [
        // A string into `D`'s `number`.
        (
            "class C {\n  t(): void {\n    if (\"z\" in this) {\n      this.z = \"s\";\n    }\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number { return 0; }",
            "this.z",
            "D",
        ),
        // A value of no type parameter into a generic subclass's `z: T`.
        (
            "class C {\n  t(): void {\n    if (\"z\" in this) {\n      this.z = 3;\n    }\n  }\n}\nclass G<T> extends C {\n  z!: T;\n}\nfunction main(): number { return 0; }",
            "this.z",
            "G",
        ),
        // Through commas, as a value.
        (
            "let log = \"\";\nclass C {\n  t(): unknown {\n    if (\"z\" in this) {\n      return ((log += \"c\", this).z = \"s\");\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number { return 0; }",
            "(log += \"c\", this).z",
            "D",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].0, at, "{source}");
        assert!(
            found[0]
                .1
                .starts_with(&format!("'{at}' writes a value of the type '"))
                && found[0]
                    .1
                    .contains(&format!("that the class '{class}', which 'this' may be")),
            "{found:#?}"
        );
    }
}

#[test]
fn a_narrowed_this_through_commas_holds_the_left_operands_first() {
    let _trusted = common::trusting_guards();
    // `(log += "x", this).z` read, called and written (I-380): the held
    // receiver is the comma's value, its left operand evaluated first.
    let typed_ast = lowered(
        "let log = \"\";\ninterface Greeter {\n  greet(): string;\n}\nclass C {\n  isGreeter(): this is Greeter {\n    return this instanceof D;\n  }\n  t(): unknown {\n    if (\"z\" in this) {\n      (log += \"w\", this).z = 7;\n      return (log += \"x\", this).z;\n    }\n    if (this.isGreeter()) {\n      return (log += \"y\", (this)).greet();\n    }\n    return \"n\";\n  }\n}\nclass D extends C {\n  z = 4;\n  greet(): string {\n    return \"d\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let held_commas = stmts(&typed_ast)
        .into_iter()
        .filter(|s| match s {
            TypedStmtKind::Const { name, value, .. }
                if name.name.starts_with("#member_") || name.name.starts_with("#object_") =>
            {
                matches!(
                    &expr(&typed_ast, *value).kind,
                    TypedExprKind::Sequence { .. } | TypedExprKind::EffectThen { .. }
                )
            }
            _ => false,
        })
        .count();
    assert_eq!(held_commas, 3);
}

#[test]
fn a_this_narrowed_to_an_unrelated_class_is_that_class_s_instance() {
    // A branch no value reaches (I-378): its class's own member on the
    // instance, any other use on `this` narrowed to the other class's
    // instance, a class of the script's or of the global scope's, in a
    // pattern too.
    let typed_ast = lowered(
        "class Other {\n  k = 1;\n  m(): number {\n    return this.k;\n  }\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { k } = this;\n      return this.k + this.j + this.m() + k;\n    }\n    if (this instanceof Error) {\n      return this.message.length;\n    }\n    return 2;\n  }\n}\nfunction main(): number {\n  return new C().t();\n}\n",
    );
    let narrowed: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { cast_info, .. } => match &cast_info.to_ty {
                Type::ClassRef { name, .. } => Some(name.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(narrowed, ["Other", "Other", "Other", "Error"]);
}

#[test]
fn a_rest_of_a_pattern_of_this_is_the_class_instance_s_rest() {
    // `const { v, ...rest } = this` (I-372) and a value held at
    // `Omit<this, "v">`: the application at the class's instance, an
    // object type, whose members are read by name.
    for source in [
        "class P {\n  v = 1;\n  w = 2;\n  c(): number {\n    const { v, ...rest } = this;\n    return v + rest.w;\n  }\n}\nfunction main(): number {\n  return new P().c();\n}\n",
        "class P {\n  v = 1;\n  w = 2;\n  c(): number {\n    const o: Omit<this, \"v\"> = this;\n    return o.w;\n  }\n}\nfunction main(): number {\n  return new P().c();\n}\n",
    ] {
        let typed_ast = lowered(source);
        let read = exprs(&typed_ast).into_iter().any(|e| match &e.kind {
            TypedExprKind::FieldAccess { receiver, name, .. } if name.name == "w" => matches!(
                &expr(&typed_ast, *receiver).ty,
                Type::Alias { name, ty, .. } if name == "Omit" && matches!(**ty, Type::Object { .. })
            ),
            _ => false,
        });
        assert!(read, "{source}");
    }
}

#[test]
fn a_super_call_by_a_key_of_no_literal_evaluates_the_key_first() {
    // `super[key("m")]()` of an instance's method and of a static (I-403):
    // the key's `EffectThen` the call.
    let typed_ast = lowered(
        "let log = \"\";\nfunction key<T extends string>(k: T): T {\n  log += \"k\";\n  return k;\n}\nclass C {\n  m(): number {\n    return 1;\n  }\n  static s(): number {\n    return 2;\n  }\n}\nclass D extends C {\n  override m(): number {\n    return super[key(\"m\")]();\n  }\n  static t(): number {\n    return super[key(\"s\")]();\n  }\n}\nfunction main(): number {\n  return new D().m() + D.t();\n}\n",
    );
    let calls: Vec<&str> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::EffectThen { effect, result } => {
                assert!(matches!(
                    &expr(&typed_ast, *effect).kind,
                    TypedExprKind::GenericCall { mangled, .. } if mangled.as_str() == "main#key"
                ));
                Some(match &expr(&typed_ast, *result).kind {
                    TypedExprKind::SuperMethodCall { .. } => "super",
                    TypedExprKind::Call { .. } => "static",
                    _ => "other",
                })
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["super", "static"]);
    // A literal key's call has none.
    let typed_ast = lowered(
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nclass D extends C {\n  override m(): number {\n    return super[\"m\"]();\n  }\n}\nfunction main(): number {\n  return new D().m();\n}\n",
    );
    assert!(
        !exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::EffectThen { .. }))
    );
}

#[test]
fn new_this_of_a_generic_subclass_takes_its_base_s_type_arguments() {
    // `new this()` in `Box`'s static run on `G<U> extends Box<U>`, on
    // `H<A, B> extends Box<B>` and on `M<V> extends G<V>` (I-421): each
    // constructor's `GenericCall` at the arguments the base's decide
    // through `extends`, one named nowhere `unknown`.
    let typed_ast = lowered(
        "class Box<T> {\n  v: T | undefined;\n  static empty(): Box<number> {\n    return new this();\n  }\n  constructor(v?: T) {\n    this.v = v;\n  }\n}\nclass G<U> extends Box<U> {}\nclass H<A, B> extends Box<B> {\n  b: A[] = [];\n}\nclass M<V> extends G<V> {}\nfunction main(): number {\n  G.empty();\n  H.empty();\n  M.empty();\n  return 0;\n}\n",
    );
    let mut constructed: Vec<(String, Vec<Type>)> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::GenericCall {
                mangled, type_args, ..
            } if mangled.as_str().ends_with("#constructor") => {
                Some((mangled.as_str().to_string(), type_args.clone()))
            }
            _ => None,
        })
        .collect();
    constructed.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        constructed,
        [
            ("main#Box#constructor".to_string(), vec![Type::Number]),
            ("main#G#constructor".to_string(), vec![Type::Number]),
            (
                "main#H#constructor".to_string(),
                vec![Type::Unknown, Type::Number]
            ),
            ("main#M#constructor".to_string(), vec![Type::Number]),
        ]
    );
    // Of a rest parameter, the base's and the class's own, spread too
    // (review round 1: the declared slots at the decided arguments).
    lowered(
        "class Box<T> {\n  vs: T[];\n  constructor(...vs: T[]) {\n    this.vs = vs;\n  }\n  static of(a: number, b: number): Box<number> {\n    return new this(a, b);\n  }\n  static spread(xs: number[]): Box<number> {\n    return new this(...xs);\n  }\n}\nclass G<U> extends Box<U> {}\nclass H<U> extends Box<U> {\n  constructor(...us: U[]) {\n    super(...us);\n  }\n}\nfunction main(): number {\n  return G.of(1, 2).vs.length + H.spread([3]).vs.length;\n}\n",
    );
    // With arguments, of a constructor of fewer parameters too.
    lowered(
        "class Box<T> {\n  constructor(public v: T) {}\n  static of(x: number): Box<number> {\n    return new this(x);\n  }\n}\nclass G<U> extends Box<U> {\n  constructor(v: U) {\n    super(v);\n  }\n}\nclass K<W> extends Box<W> {\n  constructor() {\n    super(5 as unknown as W);\n  }\n}\nfunction main(): number {\n  return G.of(3).v + K.of(7).v;\n}\n",
    );
}

#[test]
fn new_this_of_a_generic_subclass_of_no_instance_of_the_new_s_type_is_rejected() {
    let _fields = common::asserting_fields();
    // No instance of the class is of the type TypeScript checks the `new`
    // at (row `static-this-construct`, O-160; review round 2): the rule's
    // error at the class's `extends` (INT-078), which covers the
    // lowering's refusal of the copy's `new`. A type parameter at two
    // positions of two types, a decided argument outside its parameter's
    // constraint (through a class between too), a base's argument its
    // `extends` writes otherwise.
    for (source, class, at) in [
        (
            "class Pair<A, B> {\n  static make(): Pair<number, string> {\n    return new this();\n  }\n}\nclass Twin<U> extends Pair<U, U> {}\nfunction main(): number {\n  Twin.make();\n  return 0;\n}\n",
            "Twin",
            "Pair<U, U>",
        ),
        (
            "class Box<T> {\n  v: T | undefined;\n  constructor(v?: T) {\n    this.v = v;\n  }\n  static five(): Box<number> {\n    return new this(5);\n  }\n}\nclass G<U extends string> extends Box<U> {}\nfunction main(): number {\n  G.five();\n  return 0;\n}\n",
            "G",
            "Box<U>",
        ),
        (
            "class Box<T> {\n  v: T | undefined;\n  constructor(v?: T) {\n    this.v = v;\n  }\n  static five(): Box<number> {\n    return new this(5);\n  }\n}\nclass G<U> extends Box<U> {}\nclass M<W extends { n: number }> extends G<W> {}\nfunction main(): number {\n  M.five();\n  return 0;\n}\n",
            "M",
            "G<W>",
        ),
        (
            "class Box<T> {\n  v!: T;\n  static empty(): Box<number> {\n    return new this();\n  }\n}\nclass S<U> extends Box<string> {\n  u?: U;\n}\nfunction main(): number {\n  S.empty();\n  return 0;\n}\n",
            "S",
            "Box<string>",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].0, at, "{found:#?}");
        assert!(
            found[0].1.starts_with("`new this(…)` in the static member")
                && found[0]
                    .1
                    .contains(&format!("and no instance of `{class}` is of the type")),
            "{found:#?}"
        );
    }
    // A type parameter its `extends` names nowhere takes its constraint,
    // the widest it may be (not its default).
    let typed_ast = lowered(
        "class Box<T> {\n  static fill(): Box<unknown> {\n    return new this();\n  }\n}\nclass G<U, V extends string = \"a\"> extends Box<U> {\n  vs: V[] = [];\n}\nfunction main(): number {\n  G.fill();\n  return 0;\n}\n",
    );
    let constructed = exprs(&typed_ast).into_iter().find_map(|e| match &e.kind {
        TypedExprKind::GenericCall {
            mangled, type_args, ..
        } if mangled.as_str() == "main#G#constructor" => Some(type_args.clone()),
        _ => None,
    });
    assert_eq!(constructed, Some(vec![Type::Unknown, Type::String]));
    // Its constraint at the arguments decided, where it names another type
    // parameter or is an object literal (the fix check of round 2; read-only,
    // as the default `{ n: 1 }` is held at it, row
    // `writable-member-invariance`, O-21, PRF-020).
    for source in [
        "class Box<T> {\n  constructor(public v?: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U, V extends U = U> extends Box<U> {\n  vs: V[] = [];\n}\nfunction main(): number {\n  return G.make().v ?? 0;\n}\n",
        "class Box<T> {\n  constructor(public v?: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U, V extends { readonly n: number } = { n: 1 }> extends Box<U> {\n  vs: V[] = [];\n}\nfunction main(): number {\n  return G.make().v ?? 0;\n}\n",
        // A constraint naming a parameter declared after it (the third fix
        // check).
        "class Box<T> {\n  constructor(public v?: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U, W extends V = never, V extends string = \"a\"> extends Box<U> {\n  ws: W[] = [];\n}\nfunction main(): number {\n  return G.make().v ?? 0;\n}\n",
        // Two named nowhere, one constrained by the other, in declaration
        // order (the second fix check).
        "class Box<T> {\n  constructor(public v?: T) {}\n  static make(): Box<number> {\n    return new this(1);\n  }\n}\nclass G<U, W extends string = \"a\", V extends W = W> extends Box<U> {\n  vs: V[] = [];\n}\nfunction main(): number {\n  return G.make().v ?? 0;\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_generic_subclass_s_member_is_viewed_at_the_class_s_type_parameters() {
    let _trusted = common::trusting_guards();
    // `D<V> extends C<V>` read in `C<T>`'s member as `D<T>` (review round
    // 2): `z?: V` is the guard's `z?: T`.
    let typed_ast = lowered(
        "class C<T> {\n  isZ(): this is { z?: T } {\n    return true;\n  }\n  run(v: T): string {\n    if (this.isZ()) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass D<V> extends C<V> {\n  z?: V;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(
        class_views(&typed_ast)
            .iter()
            .any(|(name, args)| name == "D"
                && matches!(args.as_slice(), [Type::TypeVar(t)] if t == "T")),
        "{:?}",
        class_views(&typed_ast)
    );
}

#[test]
fn the_narrowed_this_forms_of_review_round_one_lower() {
    let _trusted = common::trusting_guards();
    // Each lowers (review round 1): a read narrowed by a write, a test or
    // `typeof` after the guard (TypeScript's type before the walk holds
    // `undefined`); an own property's call where no subclass declares the
    // member; a write of the class's type parameter into a generic
    // subclass's member its `extends` maps to it; a numeric key; a write
    // through `!` and `satisfies`; a guard's method called by a literal key;
    // a generic subclass's member of a constrained type parameter.
    for source in [
        "class C {\n  isZ(): this is { z?: number } {\n    return true;\n  }\n  t(): string {\n    if (this.isZ()) {\n      this.z = 3;\n      return this.z.toFixed(1);\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  z?: number = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C {\n  isZ(): this is { z?: number } {\n    return true;\n  }\n  t(): string {\n    if (this.isZ() && this.z !== undefined) {\n      return this.z.toFixed(1);\n    }\n    if (\"z\" in this && typeof this.z === \"number\") {\n      return String(this.z + 1);\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  z?: number = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "interface G {\n  greet(): string;\n}\nclass C {\n  isG(): this is G {\n    return \"greet\" in this;\n  }\n  call(): string {\n    if (this.isG()) {\n      return this.greet() + this[\"greet\"]();\n    }\n    return \"no\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C<T> {\n  w(v: T): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass E<V> extends C<V> {\n  z: V;\n  constructor(v: V) {\n    super();\n    this.z = v;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C {\n  m(): unknown {\n    if (this.isZ()) {\n      this[0] = 1;\n      [this[0]] = [3];\n      return this[0];\n    }\n    return \"no\";\n  }\n  isZ(): this is { 0?: number } {\n    return true;\n  }\n}\nclass D extends C {\n  0?: number = 5;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C {\n  w(): unknown {\n    if (this.isZ()) {\n      this.z! = 1;\n      (this.z satisfies number | undefined) = 2;\n      return \"ok\";\n    }\n    return \"none\";\n  }\n  isZ(): this is { z?: number } {\n    return true;\n  }\n}\nclass D extends C {\n  z?: number;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C {\n  s(): string {\n    if (this.isZ()) {\n      return String(this.z);\n    }\n    return \"none\";\n  }\n  isZ(): this is { z?: number } {\n    return true;\n  }\n}\nclass E<T extends number> extends C {\n  z?: T;\n}\nfunction main(): number {\n  return 0;\n}\n",
    ] {
        lowered(source);
    }
    // The constrained generic subclass is viewed at its constraint.
    let typed_ast = lowered(
        "class C {\n  s(): string {\n    if (this.isZ()) {\n      return String(this.z);\n    }\n    return \"none\";\n  }\n  isZ(): this is { z?: number } {\n    return true;\n  }\n}\nclass E<T extends number> extends C {\n  z?: T;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        class_views(&typed_ast),
        [("E".to_string(), vec![Type::Number])]
    );
}

#[test]
fn the_constructs_lower_in_a_program_with_errors() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // The checker's error alone (INT-026): the lowering adds none.
    for construct in [
        GENERIC_SUBCLASS,
        "class C {\n  t(): void {\n    if (\"z\" in this) {\n      this.z = 1;\n    }\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class Other {\n  k = 1;\n}\nclass C {\n  t(): number {\n    if (this instanceof Other) {\n      return this.k;\n    }\n    return 2;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class P {\n  v = 1;\n  w = 2;\n  c(): number {\n    const { v, ...rest } = this;\n    return v + rest.w;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class Box<T> {\n  static empty(): Box<number> {\n    return new this();\n  }\n}\nclass G<U> extends Box<U> {}\nfunction main(): number {\n  G.empty();\n  return 0;\n}\n",
    ] {
        let source = format!("const bad: number = \"x\";\n{construct}");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
        assert_eq!(
            messages,
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
}

#[test]
fn narrowed_this_writes_over_many_subclasses_lower_in_bounded_time() {
    // 300 subclasses that each declare the member: a write's chain and a
    // read's of 301 groups, each proved by its own test.
    let count = 300;
    let mut source = String::from(
        "class C {\n  t(): unknown {\n    if (\"z\" in this) {\n      this.z = 1;\n      return this.z;\n    }\n    return 0;\n  }\n}\n",
    );
    for index in 0..count {
        writeln!(
            source,
            "class S{index} extends C {{\n  z: number = {index};\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Lowered, or a limit of the tree's height: never an internal failure.
    assert!(
        diagnostics
            .iter()
            .all(|d| !d.message.contains("internal") && d.message.contains("limit")),
        "{diagnostics:?}"
    );
}
