//! The class forms of the contract INT-070 lowers, after the re-pin to
//! `a9c910fb` that brings them (D-430, the operator's approval of CD-021 to
//! CD-023): `super.x` of a base's accessor (`SuperGet`, `SuperSet`; a
//! compound, an update, a logical write, a value used, a pattern's target,
//! a call of the getter's function), `super.toString()` through a base of
//! the global scope (`SuperMethodCall` of the prelude's class), a field over
//! a base's method or abstract accessor (`over_prototype`), a write of a
//! method's name or of a member every object has (the instance's own
//! property), and an abstract property (`abstract_property`) with an
//! accessor over it. The parity crate runs such trees through upstream's
//! back end (`submilli-tsc-contract-parity/tests/lowering/652_*` to
//! `659_*`); these tests hold the tree's form and the refusals.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::{Diagnostic, ExprId, FileId, MangledName, StmtId, Type, TypedAst, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    at_texts(source, &diagnostics)
}

fn at_texts(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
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

fn class<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t TypedClassDecl {
    typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) if class.name.name == name => Some(class),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no class {name}"))
}

fn main_of(name: &str) -> MangledName {
    mangle::package_symbol("main", name)
}

/// The owners and names of the tree's `SuperGet`s.
fn super_gets(typed_ast: &TypedAst) -> Vec<(MangledName, String)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::SuperGet { owner, name } => Some((owner.clone(), name.name.clone())),
            _ => None,
        })
        .collect()
}

/// The owners and names of the tree's `SuperSet`s.
fn super_sets(typed_ast: &TypedAst) -> Vec<(MangledName, String)> {
    stmts(typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::SuperSet { owner, name, .. } => Some((owner.clone(), name.name.clone())),
            _ => None,
        })
        .collect()
}

/// The `over_prototype` and `abstract_property` flags of the field `field`
/// of the class `name`.
fn field_flags(typed_ast: &TypedAst, name: &str, field: &str) -> (bool, bool) {
    let class = class(typed_ast, name);
    let field = class
        .fields
        .iter()
        .find(|candidate| candidate.name.name == field)
        .unwrap_or_else(|| panic!("no field {field} of {name}"));
    (field.over_prototype, field.abstract_property)
}

const ACCESSORS: &str = "class B {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\n";

#[test]
fn super_s_accessor_is_read_and_written_through_its_halves() {
    // A read, `=` (a statement and a value used), a compound, an update
    // (prefix and postfix), a logical write, a key of a literal, a read in
    // an arrow function: each a call of the base's getter or setter on the
    // instance, the base its owner.
    let source = format!(
        "{ACCESSORS}class D extends B {{\n  override get x(): number {{\n    return super.x * 10;\n  }}\n  override set x(n: number) {{\n    super.x = n + 1;\n  }}\n  f(): number {{\n    const a = (super.x = 2);\n    super.x += 3;\n    const p = super.x++;\n    const q = --super[\"x\"];\n    super.x ||= 4;\n    const r = (): number => super.x;\n    return a + p + q + r();\n  }}\n}}\nfunction main(): number {{\n  return new D().f();\n}}\n"
    );
    let typed_ast = lowered(&source);
    let owner = main_of("B");
    let gets = super_gets(&typed_ast);
    assert!(gets.len() >= 6, "{gets:?}");
    assert!(
        gets.iter()
            .all(|get| *get == (owner.clone(), "x".to_string())),
        "{gets:?}"
    );
    let sets = super_sets(&typed_ast);
    assert!(sets.len() >= 6, "{sets:?}");
    assert!(
        sets.iter()
            .all(|set| *set == (owner.clone(), "x".to_string())),
        "{sets:?}"
    );
    // No write of the subclass's own property of the name: its setter
    // would run (`this.x`).
    assert!(!stmts(&typed_ast).into_iter().any(|s| matches!(s,
        TypedStmtKind::AssignField { name, .. } if name.name == "x")));
    // The read is of the getter's type.
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::SuperGet { .. }) && e.ty == Type::Number)
    );
}

#[test]
fn super_s_accessor_is_a_pattern_s_and_a_loop_s_target() {
    let source = format!(
        "{ACCESSORS}class D extends B {{\n  f(): number {{\n    [super.x] = [5];\n    ({{ a: super.x }} = {{ a: 6 }});\n    for (super.x of [7, 8]) {{}}\n    return this.v;\n  }}\n}}\nfunction main(): number {{\n  return new D().f();\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(super_sets(&typed_ast).len(), 3);
}

#[test]
fn super_s_owner_is_the_nearest_class_whose_prototype_has_the_property() {
    // `C`'s `super.x` is `A`'s (`B` declares none); `D`'s is `C`'s.
    let source = "class A {\n  get x(): number {\n    return 1;\n  }\n  set x(v: number) {}\n}\nclass B extends A {\n  y = 0;\n}\nclass C extends B {\n  override get x(): number {\n    return super.x + 100;\n  }\n  override set x(v: number) {\n    super.x = v;\n  }\n}\nclass D extends C {\n  override get x(): number {\n    return super.x + 1000;\n  }\n}\nfunction main(): number {\n  return new D().x;\n}\n";
    let typed_ast = lowered(source);
    let gets = super_gets(&typed_ast);
    assert!(gets.contains(&(main_of("A"), "x".to_string())), "{gets:?}");
    assert!(gets.contains(&(main_of("C"), "x".to_string())), "{gets:?}");
    assert_eq!(super_sets(&typed_ast), [(main_of("A"), "x".to_string())]);
}

#[test]
fn a_getter_called_through_super_is_the_call_of_its_value() {
    let source = "class B {\n  get f(): (n: number) => number {\n    return (n) => n * 2;\n  }\n}\nclass D extends B {\n  g(): number {\n    return super.f(4);\n  }\n}\nfunction main(): number {\n  return new D().g();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast).into_iter().any(|e| matches!(e.kind,
        TypedExprKind::CallClosure { callee, .. }
            if matches!(typed_ast.try_expr(callee).unwrap().kind, TypedExprKind::SuperGet { .. })))
    );
}

#[test]
fn super_to_string_through_a_base_of_the_global_scope_is_its_prototype_s() {
    // The first class of the chain the script does not declare is the
    // owner: `Error` (through a class of the script too) or `TypeError`.
    let source = "class E1 extends Error {}\nclass E2 extends E1 {\n  override toString(): string {\n    return \"<\" + super.toString() + \">\";\n  }\n}\nclass T extends TypeError {\n  override toString(): string {\n    return super.toString();\n  }\n}\nfunction main(): string {\n  return String(new E2(\"x\")) + String(new T(\"y\"));\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(MangledName, String, usize, Type)> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::SuperMethodCall { owner, name, args } => {
                Some((owner.clone(), name.name.clone(), args.len(), e.ty.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            (
                mangle::prelude("Error"),
                "toString".to_string(),
                0,
                Type::String
            ),
            (
                mangle::prelude("TypeError"),
                "toString".to_string(),
                0,
                Type::String
            ),
        ]
    );
    // A chain of the script's classes alone: `Object.prototype`'s text,
    // as before (D-428).
    let typed_ast = lowered(
        "class A {}\nclass B extends A {\n  override toString(): string {\n    return \"B:\" + super.toString();\n  }\n}\nfunction main(): string {\n  return String(new B());\n}\n",
    );
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(&e.kind,
        TypedExprKind::String(text) if text == "[object Object]")));
    assert!(
        !exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::SuperMethodCall { .. }))
    );
}

#[test]
fn a_field_over_a_base_s_method_is_flagged() {
    // A field over a method, a parameter property over a method, a field over a field over a method (the
    // grandparent's method is on the prototype still), and a field over a
    // field, over nothing, or a bodyless optional method's (no prototype
    // member): flagged exactly where a class of the chain declares the
    // name as a method or an accessor.
    let source = "class B {\n  n = 0;\n  m(): number {\n    return 1;\n  }\n  call(): number {\n    return this.m() * 10;\n  }\n}\nclass D extends B {\n  m = (): number => 2;\n  n = 1;\n  o = 3;\n}\nclass E extends D {\n  m = (): number => 4;\n}\nclass P extends B {\n  constructor(public m: () => number) {\n    super();\n  }\n}\nfunction main(): number {\n  return new E().call() + new P(() => 6).call();\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(field_flags(&typed_ast, "D", "m"), (true, false));
    assert_eq!(field_flags(&typed_ast, "D", "n"), (false, false));
    assert_eq!(field_flags(&typed_ast, "D", "o"), (false, false));
    assert_eq!(field_flags(&typed_ast, "E", "m"), (true, false));
    assert_eq!(field_flags(&typed_ast, "P", "m"), (true, false));
    assert_eq!(field_flags(&typed_ast, "B", "n"), (false, false));
}

#[test]
fn a_method_written_is_the_write_of_its_name() {
    // An instance's method written through the instance, a literal key,
    // `this`, `super` (the instance's own property, `[[Set]]` from the
    // base's prototype), as a value used; a member every object has, of a
    // class of the script and of an `Error`: each an `AssignField` of the
    // name.
    let source = "class B {\n  m(): number {\n    return 1;\n  }\n  swap(): void {\n    this.m = (): number => 3;\n  }\n}\nclass D extends B {\n  over(f: () => number): void {\n    super.m = f;\n  }\n}\nfunction main(): number {\n  const b = new B();\n  b.m = (): number => 2;\n  b[\"m\"] = (): number => 4;\n  const f = (b.m = (): number => 5);\n  b.toString = (): string => \"b\";\n  const e = new Error(\"m\");\n  e.toString = (): string => \"e\";\n  return f() + b.m();\n}\n";
    let typed_ast = lowered(source);
    let written: Vec<(String, bool)> = stmts(&typed_ast)
        .into_iter()
        .filter_map(|s| match s {
            TypedStmtKind::AssignField { receiver, name, .. } => Some((
                name.name.clone(),
                matches!(
                    typed_ast.try_expr(*receiver).unwrap().kind,
                    TypedExprKind::This
                ),
            )),
            _ => None,
        })
        .collect();
    let m_writes = written.iter().filter(|(name, _)| name == "m").count();
    assert_eq!(m_writes, 5, "{written:?}");
    // `this.m` and `super.m`: on the instance.
    assert_eq!(
        written
            .iter()
            .filter(|(name, this)| name == "m" && *this)
            .count(),
        2,
        "{written:?}"
    );
    assert_eq!(
        written
            .iter()
            .filter(|(name, _)| name == "toString")
            .count(),
        2,
        "{written:?}"
    );
}

#[test]
fn an_abstract_property_defines_no_storage() {
    // An abstract property (optional and `readonly` too) is a field of no
    // initializer, flagged; a subclass's field over it is the subclass's
    // own, and so is an accessor over it.
    let source = "abstract class S {\n  abstract x: number;\n  abstract y?: number;\n  abstract readonly z: string;\n  read(): number {\n    return this.x + (this.y ?? 0);\n  }\n}\nclass C extends S {\n  x = 1;\n  y?: number;\n  readonly z: string = \"z\";\n}\nclass G extends S {\n  get x(): number {\n    return 7;\n  }\n  set x(v: number) {}\n  y = 2;\n  constructor(public readonly z: string) {\n    super();\n  }\n}\nfunction main(): number {\n  return new C().read() + new G(\"g\").read();\n}\n";
    let typed_ast = lowered(source);
    for field in ["x", "y", "z"] {
        assert_eq!(
            field_flags(&typed_ast, "S", field),
            (false, true),
            "{field}"
        );
        let declared = class(&typed_ast, "S")
            .fields
            .iter()
            .find(|candidate| candidate.name.name == field)
            .unwrap();
        assert!(declared.initializer.is_none(), "{field}");
    }
    let y = class(&typed_ast, "S")
        .fields
        .iter()
        .find(|candidate| candidate.name.name == "y")
        .unwrap();
    assert!(y.optional);
    for field in ["x", "y", "z"] {
        assert_eq!(
            field_flags(&typed_ast, "C", field),
            (false, false),
            "{field}"
        );
    }
    // `C`'s optional field is defined, `undefined`.
    let c_y = class(&typed_ast, "C")
        .fields
        .iter()
        .find(|candidate| candidate.name.name == "y")
        .unwrap();
    assert!(c_y.initializer.is_some());
    assert_eq!(class(&typed_ast, "G").accessors.len(), 2);
}

#[test]
fn an_optional_field_implements_an_abstract_member() {
    // (`x?: number` is no bodyless optional method: it defines the
    // property, implementing the abstract one.)
    lowered(
        "abstract class S {\n  abstract x?: number;\n}\nclass V extends S {\n  x?: number;\n}\nfunction main(): number {\n  return new V().x ?? 1;\n}\n",
    );
}

/// What the forms leave refused, each a program, the text its refusal is
/// at and the construct it names: a TypeScript error only a suppression
/// directive lets run (PRF-002), a rule's form (row `setter-only-read`,
/// O-120, PRF-008), a method every object has but `toString` called
/// through `super`, which no form of the contract calls on the prototype
/// (CD-021 (c), EXT-001), a bodyless optional method over a base's
/// optional method (I-386, EXT-001), an optional method a write may
/// replace called through `?.` or `!` (I-387, INT-075).
const REFUSED: [(&str, &str, &str); 28] = [
    (
        // A bodyless optional method over an abstract method (the pin's
        // TS2416, PRF-002): its own refusal, not the abstract member's.
        "abstract class A {\n  abstract m(): number;\n}\nclass B extends A {\n  // @ts-ignore\n  m?(): number;\n}\nfunction main(): number { return 0; }",
        "m?(): number;",
        "the bodyless optional method `m` of the class `B` over the method `m` of `A`",
    ),
    (
        // An abstract getter beside a static getter of its name: the
        // abstract one's `super.x` (TS2513, PRF-002), not the static's.
        "abstract class A {\n  abstract get x(): number;\n  static get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  get x(): number {\n    // @ts-ignore\n    return super.x;\n  }\n}\nfunction main(): number { return 0; }",
        "super.x",
        "the member `super.x` of a base read through `super`",
    ),
    (
        // A compound write through `super` of a method reads it as a
        // value (D-433, EXT-001).
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass C extends A {\n  f(): number {\n    super.m ||= (): number => 4;\n    return this.m();\n  }\n}\nfunction main(): number { return 0; }",
        "super.m",
        "the member `super.m` of a base written through `super`",
    ),
    (
        // A field over an abstract method or accessor: JavaScript defines
        // nothing for the abstract member, the contract's class a member
        // that throws (CD-030, `Proposed`, INT-071).
        "abstract class B {\n  abstract m?(): number;\n}\nclass C extends B {\n  m?: () => number = (): number => 2;\n}\nfunction main(): number { return 0; }",
        "m?: () => number = (): number => 2;",
        "the field `m` of the class `C` over the abstract method `m` of `B`",
    ),
    (
        "abstract class S {\n  abstract get v(): number;\n}\nclass C extends S {\n  v = 5;\n}\nfunction main(): number { return 0; }",
        "v = 5;",
        "the field `v` of the class `C` over the abstract accessor `v` of `S`",
    ),
    (
        "abstract class S {\n  abstract m(): number;\n}\nclass C extends S {\n  constructor(public m: () => number) {\n    super();\n  }\n}\nfunction main(): number { return 0; }",
        "public m: () => number",
        "the field `m` of the class `C` over the abstract method `m` of `S`",
    ),
    (
        // Through a union whose class's optional method a write replaces.
        "class A {\n  m?(): number {\n    return 1;\n  }\n  a = 0;\n}\nclass B {\n  m?(): number {\n    return 2;\n  }\n  b = 0;\n}\nfunction clear(a: A): void {\n  a.m = undefined;\n}\nfunction f(u: A | B): number {\n  return u.m?.() ?? 9;\n}\nfunction main(): number { return 0; }",
        "u.m",
        "the optional method `u.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        "class A {\n  m?(): number {\n    return 1;\n  }\n  a = 0;\n}\nclass B {\n  m?(): number {\n    return 2;\n  }\n  b = 0;\n}\nfunction clear(a: A): void {\n  a.m = undefined;\n}\nfunction f(u: A | B): number {\n  return u.m!();\n}\nfunction main(): number { return 0; }",
        "u.m",
        "the optional method `u.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        // A number-like key names a numeric name: a method of one.
        "class C {\n  0?(): number {\n    return 1;\n  }\n}\nfunction put(xs: number[], i: number): void {\n  xs[i] = 1;\n}\nfunction main(): number {\n  return new C()[0]?.() ?? 9;\n}",
        "new C()[0]",
        "the optional method `new C()[0]`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        // A subclass's field over the optional method: its own property,
        // which may be `undefined` (CD-022 (1)).
        "class B {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  override m?: () => number;\n}\nfunction main(): number {\n  const b: B = new D();\n  return b.m?.() ?? 9;\n}",
        "b.m",
        "the optional method `b.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        "class B {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  constructor(public override m: (() => number) | undefined) {\n    super();\n  }\n}\nfunction main(): number {\n  const b: B = new D(undefined);\n  return b.m?.() ?? 9;\n}",
        "b.m",
        "the optional method `b.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        // `toString` through `super` in a static member is the base's
        // constructor's (CD-021 (c) is of an instance).
        "class E extends Error {\n  static s(): string {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toString",
        "the call of `super.toString`, a method no class of the chain declares",
    ),
    (
        "class E extends Error {\n  s(): string {\n    // @ts-ignore\n    return super.toString(1);\n  }\n}\nfunction main(): number { return 0; }",
        "super.toString",
        "the call of `super.toString`, a method no class of the chain declares",
    ),
    (
        // A key of no literal in the source (its evaluation would be
        // dropped): I-388, EXT-001.
        "class B {\n  get x(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  q(): number {\n    const k = \"x\";\n    return super[k];\n  }\n}\nfunction main(): number { return 0; }",
        "super[k]",
        "the member `super[k]` of a base read through `super`",
    ),
    (
        "class B {\n  x = 1;\n}\nclass D extends B {\n  q(): number {\n    // @ts-ignore\n    return super.x;\n  }\n}\nfunction main(): number { return 0; }",
        "super.x",
        "the member `super.x` of a base read through `super`",
    ),
    (
        // A write by a key of no literals may name any property.
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction put(r: Record<string, number>, k: string): void {\n  r[k] = 1;\n}\nfunction main(): number {\n  return new C().m?.() ?? 9;\n}",
        "new C().m",
        "the optional method `new C().m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction clear(c: C): void {\n  c.m = undefined;\n}\nfunction main(): number {\n  const c = new C();\n  clear(c);\n  return c.m?.() ?? 9;\n}",
        "c.m",
        "the optional method `c.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  const i: { m?: () => number } = c;\n  i[\"m\"] = undefined;\n  return c.m!();\n}",
        "c.m",
        "the optional method `c.m`, which a write of the script may replace, called through `?.` or `!`",
    ),
    (
        "class A {\n  m?(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  m?(): number;\n}\nfunction main(): number { return 0; }",
        "m?(): number;",
        "the bodyless optional method `m` of the class `B` over the method `m` of `A`",
    ),
    (
        "class A {\n  set w(v: number) {}\n}\nclass B extends A {\n  f(): number {\n    return super.w;\n  }\n}\nfunction main(): number { return 0; }",
        "super.w",
        "the accessor `super.w` of no getter, read",
    ),
    (
        "class A {\n  get r(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  f(): void {\n    // @ts-ignore\n    super.r = 2;\n  }\n}\nfunction main(): number { return 0; }",
        "super.r",
        "the property `r` of the class `A` that only a getter declares, written",
    ),
    (
        "abstract class A {\n  abstract get y(): number;\n}\nclass B extends A {\n  get y(): number {\n    // @ts-ignore\n    return super.y;\n  }\n}\nfunction main(): number { return 0; }",
        "super.y",
        "the member `super.y` of a base read through `super`",
    ),
    (
        "class A {\n  n = 1;\n}\nclass B extends A {\n  f(): string {\n    return super.toJson();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toJson",
        "the call of `super.toJson`, a method no class of the chain declares",
    ),
    (
        "class A {\n  get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  x = 2;\n}\nfunction main(): number { return 0; }",
        "x = 2;",
        "the field `x` of the class `B` over the accessor `x` of `A`",
    ),
    (
        "class A {\n  x = 1;\n}\nclass B extends A {\n  // @ts-ignore\n  get x(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }",
        "get x(): number {\n    return 2;\n  }",
        "the accessor `x` of the class `B` over the field `x` of `A`",
    ),
    (
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  get m(): () => number {\n    return () => 2;\n  }\n}\nfunction main(): number { return 0; }",
        "get m(): () => number {\n    return () => 2;\n  }",
        "the accessor `m` of the class `B` over the method `m` of `A`",
    ),
    (
        "class A {\n  x: () => number = () => 1;\n}\nclass B extends A {\n  // @ts-ignore\n  x(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }",
        "x(): number {\n    return 2;\n  }",
        "the method `x` of the class `B` over the field `x` of `A`",
    ),
    (
        "class A {\n  get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  x(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }",
        "x(): number {\n    return 2;\n  }",
        "the method `x` of the class `B` over the accessor `x` of `A`",
    ),
];

#[test]
fn what_the_forms_leave_is_refused_with_its_owner() {
    for (source, at, construct) in REFUSED {
        assert_eq!(
            located(source),
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
}

#[test]
fn the_forms_lower_in_a_program_with_errors() {
    // The checker's diagnostic alone (INT-026): each form lowers beside
    // it.
    let source = format!(
        "{ACCESSORS}class D extends B {{\n  override get x(): number {{\n    return super.x;\n  }}\n  override set x(n: number) {{\n    super.x = n;\n  }}\n  m = (): number => 2;\n}}\nclass M {{\n  m(): number {{\n    return 1;\n  }}\n}}\nabstract class S {{\n  abstract a: number;\n}}\nclass T extends S {{\n  a = 1;\n}}\nfunction main(): number {{\n  const s: string = 1;\n  const k = new M();\n  k.m = (): number => 3;\n  return new D().x + new T().a;\n}}\n"
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'string'."]
    );
    assert!(!super_gets(&typed_ast).is_empty());
    assert!(!super_sets(&typed_ast).is_empty());
    assert_eq!(field_flags(&typed_ast, "S", "a"), (false, true));
}

#[test]
fn a_long_chain_of_overrides_lowers_in_bounded_time() {
    // A chain of 300 classes, each overriding the accessor through
    // `super` and declaring a field over the root's method: every field's
    // flag walks the chain above it.
    let count = 300;
    let mut source = String::from(
        "class K0 {\n  v = 0;\n  m(): number {\n    return 0;\n  }\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\n",
    );
    for index in 1..count {
        let previous = index - 1;
        writeln!(
            source,
            "class K{index} extends K{previous} {{\n  f{index} = (): number => {index};\n  override get x(): number {{\n    return super.x + 1;\n  }}\n  override set x(n: number) {{\n    super.x = n;\n  }}\n}}"
        )
        .unwrap();
    }
    let last = count - 1;
    write!(
        source,
        "class Over extends K{last} {{\n  m = (): number => 1;\n}}\nfunction main(): number {{\n  return new Over().x;\n}}\n"
    )
    .unwrap();
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(field_flags(&typed_ast, "Over", "m"), (true, false));
}

#[test]
fn an_optional_method_no_write_may_replace_is_called_as_the_prototype_s() {
    // (The prototype has it, so `?.` and `!` find it: the plain call, as
    // before INT-070; a write of another name replaces nothing.)
    // (Nor a number-like key, which names numeric names alone, I-387.)
    let typed_ast = lowered(
        "class C {\n  m?(): number {\n    return 1;\n  }\n  n = 0;\n}\nfunction main(): number {\n  const c = new C();\n  c.n = 2;\n  const xs: number[] = [0];\n  for (let i = 0; i < xs.length; i++) {\n    xs[i] = i;\n  }\n  return (c.m?.() ?? 9) + c.m!();\n}\n",
    );
    let calls = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::MethodCall { .. }))
        .count();
    assert_eq!(calls, 2);
    // Nor a static field of the name, a constructor's plain parameter of
    // it, or a field of it of a class that extends none (no prototype's
    // method under it).
    for others in [
        "class D extends C {\n  static m = 5;\n}",
        "class D extends C {\n  constructor(m: number) {\n    super();\n  }\n}",
        "class D {\n  m = 5;\n}",
    ] {
        let source = format!(
            "class C {{\n  m?(): number {{\n    return 1;\n  }}\n}}\n{others}\nfunction main(): number {{\n  return new C().m?.() ?? 9;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast)
                .into_iter()
                .any(|e| matches!(e.kind, TypedExprKind::MethodCall { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_member_of_every_object_written_through_super_is_the_instance_s_own() {
    // `super.toString = f`: `[[Set]]` from the base's prototype finds
    // `Object.prototype`'s data property and writes the instance's own
    // (CD-022 (2)), through a chain of the script and through `Error`.
    for base in ["class A {\n  n = 1;\n}", "class A extends Error {}"] {
        let source = format!(
            "{base}\nclass C extends A {{\n  f(): string {{\n    super.toString = (): string => \"s\";\n    return String(this);\n  }}\n}}\nfunction main(): string {{\n  return new C().f();\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            stmts(&typed_ast).into_iter().any(|s| matches!(s,
                TypedStmtKind::AssignField { receiver, name, .. }
                    if name.name == "toString"
                        && matches!(typed_ast.try_expr(*receiver).unwrap().kind, TypedExprKind::This))),
            "{source}"
        );
    }
}

#[test]
fn a_static_method_beside_an_instance_member_of_its_name_is_no_overload() {
    // (The base refused both as "the overloads of `m`".)
    lowered(
        "class A {\n  static m(): number {\n    return 1;\n  }\n  m?(): number;\n}\nabstract class B {\n  abstract m(): number;\n  static m(): number {\n    return 2;\n  }\n}\nclass D extends B {\n  m(): number {\n    return 3;\n  }\n}\nfunction main(): number {\n  return A.m() + B.m() + new D().m();\n}\n",
    );
}
