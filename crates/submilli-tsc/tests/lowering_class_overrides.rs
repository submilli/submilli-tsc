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
    TypedClassAccessor, TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::{Diagnostic, ExprId, FileId, MangledName, StmtId, Type, TypedAst, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The typed AST of `source`, whose diagnostics, each with the source
/// text it is at, are `expected`: a program with errors lowers (INT-026).
fn lowered_beside(source: &str, expected: &[(&str, &str)]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(at_texts(source, &diagnostics), texts(expected), "{source}");
    typed_ast
}

/// The product's checker diagnostics of `source` (`submilli` mode), each
/// as its code, the source text it is at and its row of
/// `docs/divergences.md` (PRF-020, D-933).
fn rows(source: &str) -> Vec<(String, String, Option<&'static str>)> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&submilli_front_end::PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&submilli_front_end::PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&submilli_front_end::PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .unwrap()
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.rule,
            )
        })
        .collect()
}

fn texts(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(at, message)| ((*at).to_string(), (*message).to_string()))
        .collect()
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
    // `C`'s `super.x` is `A`'s (`B` declares none); `D`'s is `C`'s. (`D`
    // declares a setter too: a getter alone over `C`'s pair is row
    // `readonly-member-view`'s error, O-22, PRF-020.)
    let source = "class A {\n  get x(): number {\n    return 1;\n  }\n  set x(v: number) {}\n}\nclass B extends A {\n  y = 0;\n}\nclass C extends B {\n  override get x(): number {\n    return super.x + 100;\n  }\n  override set x(v: number) {\n    super.x = v;\n  }\n}\nclass D extends C {\n  override get x(): number {\n    return super.x + 1000;\n  }\n  override set x(v: number) {}\n}\nfunction main(): number {\n  return new D().x;\n}\n";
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
            TypedExprKind::SuperMethodCall {
                owner, name, args, ..
            } => Some((owner.clone(), name.name.clone(), args.len(), e.ty.clone())),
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
    let typed_ast = lowered_writing_methods(
        source,
        &[
            "this.m",
            "super.m",
            "b.m",
            "b[\"m\"]",
            "b.m",
            "b.toString",
            "e.toString",
        ],
    );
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
    // own, and so is an accessor over it. (`G`'s `y` is optional, as
    // the abstract one: a required one relates invariantly to it, row
    // `writable-member-invariance`, O-21, PRF-020.)
    let source = "abstract class S {\n  abstract x: number;\n  abstract y?: number;\n  abstract readonly z: string;\n  read(): number {\n    return this.x + (this.y ?? 0);\n  }\n}\nclass C extends S {\n  x = 1;\n  y?: number;\n  readonly z: string = \"z\";\n}\nclass G extends S {\n  get x(): number {\n    return 7;\n  }\n  set x(v: number) {}\n  y?: number = 2;\n  constructor(public readonly z: string) {\n    super();\n  }\n}\nfunction main(): number {\n  return new C().read() + new G(\"g\").read();\n}\n";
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
/// at and the construct it names: a method every object has but
/// `toString` called through `super`, which no form of the contract calls
/// on the prototype (CD-021 (c), EXT-001), a key of no literal, a
/// bodyless optional method over a base's optional method (I-386,
/// EXT-001), an accessor of no getter read through `super` (CD-030).
const REFUSED: [(&str, &str, &str, &[&str]); 5] = [
    (
        // A compound write through `super` of a method reads it as a
        // value (D-433, EXT-001).
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass C extends A {\n  f(): number {\n    super.m ||= (): number => 4;\n    return this.m();\n  }\n}\nfunction main(): number { return 0; }",
        "super.m",
        "the member `super.m` of a base written through `super`",
        &["super.m"],
    ),
    (
        // `toString` through `super` in a static member is the base's
        // constructor's (CD-021 (c) is of an instance).
        "class E extends Error {\n  static s(): string {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toString",
        "the call of `super.toString`, a method no class of the chain declares",
        &[],
    ),
    (
        // A key of no literal in the source (its evaluation would be
        // dropped): I-388, EXT-001.
        "class B {\n  get x(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  q(): number {\n    const k = \"x\";\n    return super[k];\n  }\n}\nfunction main(): number { return 0; }",
        "super[k]",
        "the member `super[k]` of a base read through `super`",
        &[],
    ),
    (
        "class A {\n  m?(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  m?(): number;\n}\nfunction main(): number { return 0; }",
        "m?(): number;",
        "the bodyless optional method `m` of the class `B` over the method `m` of `A`",
        &[],
    ),
    (
        "class A {\n  n = 1;\n}\nclass B extends A {\n  f(): string {\n    return super.toJson();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toJson",
        "the call of `super.toJson`, a method no class of the chain declares",
        &[],
    ),
];

/// The message of the warning at a `// @ts-ignore` (row
/// `suppression-directives`, O-10, PRF-002).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

const STATIC_ABSTRACT: &str = "'static' modifier cannot be used with 'abstract' modifier.";

/// What a TypeScript error under a suppression directive leaves, each a
/// program and its diagnostics with the text each is at. The directive
/// hides nothing (row `suppression-directives`, O-10, PRF-002): the pin's
/// error is reported, the directive gets its warning, and the error covers
/// the lowering's refusal of the form it is at (INT-026); a refusal of
/// another form, at which no error is, stays.
const PINS_ERRORS: [(&str, &[(&str, &str)]); 20] = [
    (
        // An abstract getter beside a concrete setter: the pin's TS2676 at
        // each half, and TS2513 at the read through `super`, whose placeholder
        // stands where the accessor of no getter was refused.
        "abstract class A {\n  // @ts-ignore\n  abstract get x(): number;\n  // @ts-ignore\n  set x(n: number) {}\n}\nclass B extends A {\n  get x(): number {\n    // @ts-ignore\n    return super.x;\n  }\n  set x(n: number) {}\n}\nfunction main(): number { return 0; }",
        &[
            ("x", "Accessors must both be abstract or non-abstract."),
            ("x", "Accessors must both be abstract or non-abstract."),
            (
                "x",
                "Abstract method 'x' in class 'A' cannot be accessed via super expression.",
            ),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A bodyless optional method over an abstract method: the pin's
        // TS2416 covers its refusal.
        "abstract class A {\n  abstract m(): number;\n}\nclass B extends A {\n  // @ts-ignore\n  m?(): number;\n}\nfunction main(): number { return 0; }",
        &[
            (
                "m",
                "Property 'm' in type 'B' is not assignable to the same property in base type 'A'.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // An abstract getter beside a static getter of its name: the
        // abstract one's `super.x` (TS2513), not the static's.
        "abstract class A {\n  abstract get x(): number;\n  static get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  get x(): number {\n    // @ts-ignore\n    return super.x;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "Abstract method 'x' in class 'A' cannot be accessed via super expression.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // An abstract method called through `super`: the pin's TS2513 (the
        // contract's abstract member has no body a `super` call runs, CD-030).
        "abstract class B {\n  abstract m(): number;\n}\nclass C extends B {\n  m(): number {\n    // @ts-ignore\n    return super.m();\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "m",
                "Abstract method 'm' in class 'B' cannot be accessed via super expression.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A private abstract member, which no subclass implements: the pin's
        // TS1243 (CD-030).
        "abstract class B {\n  // @ts-ignore\n  private abstract m(): number;\n}\nfunction main(): number { return 0; }",
        &[
            (
                "abstract",
                "'private' modifier cannot be used with 'abstract' modifier.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "abstract class B {\n  // @ts-ignore\n  private abstract get x(): number;\n}\nfunction main(): number { return 0; }",
        &[
            (
                "abstract",
                "'private' modifier cannot be used with 'abstract' modifier.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class E extends Error {\n  s(): string {\n    // @ts-ignore\n    return super.toString(1);\n  }\n}\nfunction main(): number { return 0; }",
        &[
            ("1", "Expected 0 arguments, but got 1."),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class B {\n  x = 1;\n}\nclass D extends B {\n  q(): number {\n    // @ts-ignore\n    return super.x;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "Class field 'x' defined by the parent class is not accessible in the child class via super.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class A {\n  get r(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  f(): void {\n    // @ts-ignore\n    super.r = 2;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "r",
                "Cannot assign to 'r' because it is a read-only property.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "abstract class A {\n  abstract get y(): number;\n}\nclass B extends A {\n  get y(): number {\n    // @ts-ignore\n    return super.y;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "y",
                "Abstract method 'y' in class 'A' cannot be accessed via super expression.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class A {\n  get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  x = 2;\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "'x' is defined as an accessor in class 'A', but is overridden here in 'B' as an instance property.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // (An accessor pair: a getter alone over the writable field is row
        // `readonly-member-view`'s error too, O-22, PRF-020.)
        "class A {\n  x = 1;\n}\nclass B extends A {\n  // @ts-ignore\n  get x(): number {\n    return 2;\n  }\n  set x(v: number) {}\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "'x' is defined as a property in class 'A', but is overridden here in 'B' as an accessor.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  get m(): () => number {\n    return () => 2;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "m",
                "Class 'A' defines instance member function 'm', but extended class 'B' defines it as instance member accessor.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class A {\n  x: () => number = () => 1;\n}\nclass B extends A {\n  // @ts-ignore\n  x(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "Class 'A' defines instance member property 'x', but extended class 'B' defines it as instance member function.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        "class A {\n  get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  x(): number {\n    return 2;\n  }\n}\nfunction main(): number { return 0; }",
        &[
            (
                "x",
                "Property 'x' in type 'B' is not assignable to the same property in base type 'A'.",
            ),
            (
                "x",
                "Class 'A' defines instance member accessor 'x', but extended class 'B' defines it as instance member function.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A field over an accessor one half of which is concrete: the pin's
        // TS2676 at each half of `A` (the pin reports no TS2610 over an
        // accessor whose first half is abstract). The field of `B` is over an
        // abstract accessor once they are fixed, which lowers (I-760).
        "abstract class A {\n  // @ts-ignore\n  abstract get x(): number;\n  // @ts-ignore\n  set x(n: number) {}\n}\nclass B extends A {\n  // @ts-ignore\n  x = 2;\n}\nfunction main(): number { return 0; }",
        &[
            ("x", "Accessors must both be abstract or non-abstract."),
            ("x", "Accessors must both be abstract or non-abstract."),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A field over an abstract accessor of a body: the pin's TS1318 at
        // the accessor, whose fix the field lowers over (I-760).
        "abstract class A {\n  // @ts-ignore\n  abstract get x(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  x = 2;\n}\nfunction main(): number { return 0; }",
        &[
            ("x", "An abstract accessor cannot have an implementation."),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A static abstract accessor, which JavaScript's class does not
        // define: the pin's TS1243 covers its refusal.
        "abstract class A {\n  // @ts-ignore\n  static abstract get x(): number;\n}\nfunction main(): number { return 0; }",
        &[
            (
                "abstract",
                "'static' modifier cannot be used with 'abstract' modifier.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A static abstract pair of which one half has no body: the pin's
        // TS1243 at each half (the half of a body alone,
        // `a_static_abstract_accessor_of_a_body_is_the_class_s_static_accessor`).
        "abstract class A {\n  // @ts-ignore\n  static abstract get x(): number;\n  // @ts-ignore\n  static abstract set x(n: number) {}\n}\nfunction main(): number { return 0; }",
        &[
            (
                "abstract",
                "'static' modifier cannot be used with 'abstract' modifier.",
            ),
            (
                "abstract",
                "'static' modifier cannot be used with 'abstract' modifier.",
            ),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    ),
    (
        // A class that implements no member for an abstract one of a body:
        // the pin's TS1245 and TS2515 cover the class's refusal.
        "abstract class A {\n  // @ts-ignore\n  abstract m(): number {\n    return 1;\n  }\n}\n// @ts-ignore\nclass B extends A {}\nfunction main(): number { return 0; }",
        &[
            (
                "m",
                "Method 'm' cannot have an implementation because it is marked abstract.",
            ),
            (
                "B",
                "Non-abstract class 'B' does not implement inherited abstract member m from class 'A'.",
            ),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    ),
];

#[test]
fn a_field_over_an_abstract_member_is_the_instance_s_own_property() {
    // CD-030 (SUB-2507): the base's abstract method or accessor is
    // flagged `abstract_member` and defines nothing; a field, a field of
    // a function, a parameter property or an optional field over it is
    // the instance's own property, flagged `over_prototype` as one over a
    // concrete method is. A method or an accessor that implements it is no
    // field.
    let source = "abstract class S {\n  abstract m(): number;\n  abstract get v(): number;\n  abstract set v(n: number);\n  abstract get r(): number;\n  call(): number {\n    return this.m() + this.v + this.r;\n  }\n}\nclass F extends S {\n  m = (): number => 2;\n  v = 5;\n  r = 1;\n}\nclass P extends S {\n  v = 0;\n  constructor(public m: () => number, readonly r: number) {\n    super();\n  }\n}\nclass M extends S {\n  w = 1;\n  m(): number {\n    return 3;\n  }\n  get v(): number {\n    return this.w;\n  }\n  set v(n: number) {\n    this.w = n;\n  }\n  get r(): number {\n    return 4;\n  }\n}\nfunction main(): number {\n  return new F().call() + new P(() => 6, 2).call() + new M().call();\n}\n";
    let typed_ast = lowered(source);
    let s = class(&typed_ast, "S");
    assert!(s.fields.is_empty(), "{:#?}", s.fields);
    assert_eq!(
        s.methods
            .iter()
            .map(|method| (method.name.name.as_str(), method.abstract_member))
            .collect::<Vec<_>>(),
        [("m", true), ("call", false)]
    );
    assert_eq!(s.accessors.len(), 3);
    assert!(s.accessors.iter().all(TypedClassAccessor::abstract_member));
    for (name, field) in [
        ("F", "m"),
        ("F", "v"),
        ("F", "r"),
        ("P", "m"),
        ("P", "v"),
        ("P", "r"),
    ] {
        assert_eq!(
            field_flags(&typed_ast, name, field),
            (true, false),
            "{name}.{field}"
        );
    }
    let m = class(&typed_ast, "M");
    assert_eq!(field_flags(&typed_ast, "M", "w"), (false, false));
    assert_eq!(m.fields.len(), 1, "{:#?}", m.fields);
    assert!(m.methods.iter().all(|method| !method.abstract_member));
    assert!(
        m.accessors
            .iter()
            .all(|accessor| !accessor.abstract_member())
    );
}

#[test]
fn an_abstract_optional_method_is_a_bodyless_optional_method() {
    // `abstract m?(): T` declares a property that may be absent and
    // defines nothing, as `m?(): T` does: the field of a method's
    // signature, no abstract method (the contract's `abstract_member` is
    // a method's or an accessor's). A field over it is over no prototype
    // member.
    let source = "abstract class B {\n  abstract m?(): number;\n  run(): number {\n    return this.m?.() ?? 9;\n  }\n}\nclass C extends B {\n  m?: () => number = (): number => 2;\n}\nfunction main(): number {\n  return new C().run();\n}\n";
    let typed_ast = lowered(source);
    let b = class(&typed_ast, "B");
    assert_eq!(
        b.methods
            .iter()
            .map(|method| (method.name.name.as_str(), method.abstract_member))
            .collect::<Vec<_>>(),
        [("run", false)]
    );
    let m = b
        .fields
        .iter()
        .find(|field| field.name.name == "m")
        .unwrap();
    assert!(m.method_signature && m.optional && !m.abstract_property);
    assert_eq!(field_flags(&typed_ast, "C", "m"), (false, false));
}

#[test]
fn an_abstract_optional_method_is_implemented_or_left_absent() {
    // A method that implements `abstract m?()` is a method over no
    // prototype member; a class that leaves it out (the pin's TS2515,
    // which the tree lowers beside) has no member of the name, as
    // JavaScript's; `abstract m?()` over a base's `m?()` the same.
    let source = "abstract class A {\n  abstract m?(): number;\n  call(): number {\n    return this.m ? this.m() : -1;\n  }\n}\nclass B extends A {\n  m(): number {\n    return 4;\n  }\n}\n// @ts-ignore\nclass C extends A {}\nabstract class P {\n  m?(): number;\n}\nabstract class Q extends P {\n  abstract m?(): number;\n}\nclass R extends Q {\n  m(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  return new B().call() * 100 + new C().call() * 10 + (new R().m?.() ?? 0);\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[
            (
                "C",
                "Non-abstract class 'C' does not implement inherited abstract member m from class 'A'.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    );
    let methods = |name: &str| -> Vec<(String, bool)> {
        class(&typed_ast, name)
            .methods
            .iter()
            .map(|method| (method.name.name.clone(), method.abstract_member))
            .collect()
    };
    assert_eq!(methods("A"), [("call".to_string(), false)]);
    assert_eq!(methods("B"), [("m".to_string(), false)]);
    assert!(methods("C").is_empty() && class(&typed_ast, "C").fields.is_empty());
    assert!(methods("Q").is_empty());
    assert_eq!(methods("R"), [("m".to_string(), false)]);
}

#[test]
fn an_accessor_of_no_body_that_is_not_abstract_keeps_the_body_that_throws() {
    // `get x(): number;` with no `abstract` (the pin's TS1005, which the tree lowers
    // beside) is a member the prototype has: its body
    // throws, as before CD-030, where an abstract half's is the empty
    // block the contract ignores.
    let source = "class C {\n  // @ts-ignore\n  get x(): number;\n}\nabstract class D {\n  abstract get x(): number;\n}\nfunction main(): number {\n  try {\n    return new C().x;\n  } catch (e) {\n    return e instanceof TypeError ? 3 : 4;\n  }\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[(";", "'{' expected."), ("// @ts-ignore", IGNORED)],
    );
    let body_of = |name: &str| -> (bool, Vec<bool>) {
        let [accessor] = class(&typed_ast, name).accessors.as_slice() else {
            panic!("one accessor of `{name}`");
        };
        let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(accessor.body()).unwrap().kind
        else {
            panic!("a block");
        };
        (
            accessor.abstract_member(),
            statements
                .iter()
                .map(|id| {
                    matches!(
                        typed_ast.try_stmt(*id).unwrap().kind,
                        TypedStmtKind::Throw { .. }
                    )
                })
                .collect(),
        )
    };
    assert_eq!(body_of("C"), (false, vec![true]));
    assert_eq!(body_of("D"), (true, Vec::new()));
}

#[test]
fn a_static_accessor_of_no_body_keeps_the_body_that_throws() {
    // `static get x(): number;` (the pin's TS1005, which the tree lowers
    // beside): its half is a function of the tree, whose body throws
    // (an empty block would end a getter with no value of its type).
    let source = "class C {\n  // @ts-ignore\n  static get x(): number;\n}\nfunction main(): number {\n  try {\n    return C.x;\n  } catch (e) {\n    return e instanceof TypeError ? 3 : 4;\n  }\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[(";", "'{' expected."), ("// @ts-ignore", IGNORED)],
    );
    let [half] = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name != "main")
        .collect::<Vec<_>>()[..]
    else {
        panic!("one static half: {:#?}", typed_ast.functions);
    };
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(half.body).unwrap().kind else {
        panic!("a block");
    };
    let [thrown] = statements.as_slice() else {
        panic!("one statement: {statements:?}");
    };
    assert!(matches!(
        typed_ast.try_stmt(*thrown).unwrap().kind,
        TypedStmtKind::Throw { .. }
    ));
}

#[test]
fn a_static_abstract_accessor_of_a_body_is_the_class_s_static_accessor() {
    // `static abstract get x(): T { … }` (the pin's TS1243 and TS1318,
    // which the tree lowers beside): JavaScript's class defines the
    // accessor, so its halves are functions of the tree with their
    // bodies, read and written through the class and a subclass (D-733
    // (8), after round 2; one of no body is the pin's error alone,
    // `PINS_ERRORS`).
    let source = "abstract class A {\n  static v: number = 1;\n  // @ts-ignore\n  static abstract get x(): number {\n    return A.v + 1;\n  }\n  // @ts-ignore\n  static abstract set x(n: number) {\n    A.v = n;\n  }\n}\nclass B extends A {}\nfunction main(): number {\n  B.x = 5;\n  return A.x * 10 + B.x;\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[
            ("abstract", STATIC_ABSTRACT),
            ("abstract", STATIC_ABSTRACT),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    );
    let halves: Vec<_> = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name != "main")
        .collect();
    assert_eq!(halves.len(), 2, "{:#?}", typed_ast.functions);
    for half in halves {
        let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(half.body).unwrap().kind else {
            panic!("a block");
        };
        let [statement] = statements.as_slice() else {
            panic!("one statement: {statements:?}");
        };
        // The half's own statement, not the body that throws.
        assert!(!matches!(
            typed_ast.try_stmt(*statement).unwrap().kind,
            TypedStmtKind::Throw { .. }
        ));
    }
}

#[test]
fn an_abstract_member_of_a_body_is_a_member_the_prototype_has() {
    // `abstract m(): T { … }` and `abstract get x(): T { … }` (the pin's
    // TS1245 and TS1318, which the tree lowers beside): JavaScript's
    // class has the member, so it is not flagged, its body is lowered, a
    // field over it is over the prototype's member, and `super` reaches
    // it.
    let source = "abstract class A {\n  v: number;\n  constructor() {\n    this.v = this.m();\n  }\n  // @ts-ignore\n  abstract m(): number {\n    return 1;\n  }\n  // @ts-ignore\n  abstract get x(): number {\n    return 4;\n  }\n}\nclass B extends A {\n  m = (): number => 2;\n  get x(): number {\n    // @ts-ignore\n    return super.x + 1;\n  }\n}\nfunction main(): number {\n  const b = new B();\n  return b.v * 10 + b.x;\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[
            (
                "m",
                "Method 'm' cannot have an implementation because it is marked abstract.",
            ),
            ("x", "An abstract accessor cannot have an implementation."),
            (
                "x",
                "Abstract method 'x' in class 'A' cannot be accessed via super expression.",
            ),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    );
    let a = class(&typed_ast, "A");
    let [m] = a.methods.as_slice() else {
        panic!("one method: {:#?}", a.methods);
    };
    assert!(!m.abstract_member);
    let block_len = |id| -> usize {
        let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(id).unwrap().kind else {
            panic!("a block");
        };
        statements.len()
    };
    assert_eq!(block_len(m.body), 1);
    let [x] = a.accessors.as_slice() else {
        panic!("one accessor: {:#?}", a.accessors);
    };
    assert!(!x.abstract_member());
    assert_eq!(block_len(x.body()), 1);
    assert_eq!(field_flags(&typed_ast, "B", "m"), (true, false));
    assert_eq!(super_gets(&typed_ast), [(main_of("A"), "x".to_string())]);
}

#[test]
fn a_concrete_half_beside_an_abstract_one_is_the_accessor_s_through_super() {
    // An abstract setter beside a concrete getter (the pin's TS2676,
    // which the tree lowers beside): `super.x` reads the getter, the
    // half the prototype has (the read of an abstract getter beside a
    // concrete setter is the pin's error alone, `PINS_ERRORS`).
    let source = "abstract class A {\n  // @ts-ignore\n  get x(): number {\n    return 5;\n  }\n  // @ts-ignore\n  abstract set x(n: number);\n}\nclass B extends A {\n  get x(): number {\n    return super.x + 1;\n  }\n  set x(n: number) {}\n}\nfunction main(): number {\n  return new B().x;\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[
            ("x", "Accessors must both be abstract or non-abstract."),
            ("x", "Accessors must both be abstract or non-abstract."),
            ("// @ts-ignore", IGNORED),
            ("// @ts-ignore", IGNORED),
        ],
    );
    assert_eq!(super_gets(&typed_ast), [(main_of("A"), "x".to_string())]);
}

#[test]
fn a_private_abstract_property_declares_nothing() {
    // `private abstract x: T` (the pin's TS1243, which the tree lowers
    // beside): an abstract property declares no storage and no
    // prototype member, private or not (a private abstract method or
    // accessor is the pin's error alone, `PINS_ERRORS`).
    let source = "abstract class A {\n  // @ts-ignore\n  private abstract x: number;\n  static one(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  return A.one();\n}\n";
    let typed_ast = lowered_beside(
        source,
        &[
            (
                "abstract",
                "'private' modifier cannot be used with 'abstract' modifier.",
            ),
            ("// @ts-ignore", IGNORED),
        ],
    );
    let a = class(&typed_ast, "A");
    let x = a
        .fields
        .iter()
        .find(|field| field.name.name == "x")
        .unwrap();
    assert!(x.abstract_property);
}

#[test]
fn an_abstract_member_declared_again_over_a_base_s_is_flagged_and_implemented_below() {
    // An abstract accessor or method over a base's concrete one (which
    // TypeScript accepts): flagged, so the base's stays the prototype's
    // until a subclass implements it; a field that does is over the
    // prototype's member, and a getter alone that does has the setter
    // that throws, as one over a base's pair has. (`B`'s abstract getter
    // alone over `A`'s pair is row `readonly-member-view`'s error, O-22,
    // PRF-020, D-933: the tree is the one of a program with errors,
    // INT-026.)
    let source = "class A {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n  m(): string {\n    return \"A\";\n  }\n}\nabstract class B extends A {\n  abstract get x(): number;\n  abstract m(): string;\n}\nclass C extends B {\n  get x(): number {\n    return 7;\n  }\n  m(): string {\n    return \"C\";\n  }\n}\nclass D extends B {\n  x: number = 3;\n  m = (): string => \"D\";\n}\nfunction main(): number {\n  return new C().x + new D().x;\n}\n";
    assert_eq!(
        rows(source),
        [(
            "TS2415".to_string(),
            "B".to_string(),
            Some("readonly-member-view")
        )]
    );
    let typed_ast = lowered_beside(
        source,
        &[("B", "Class 'B' incorrectly extends base class 'A'.")],
    );
    let b = class(&typed_ast, "B");
    assert!(b.methods.iter().all(|method| method.abstract_member));
    assert_eq!(field_flags(&typed_ast, "D", "x"), (true, false));
    assert_eq!(field_flags(&typed_ast, "D", "m"), (true, false));
    let halves = |name: &str| -> Vec<(bool, bool)> {
        class(&typed_ast, name)
            .accessors
            .iter()
            .map(|accessor| {
                (
                    matches!(accessor, TypedClassAccessor::Getter { .. }),
                    accessor.abstract_member(),
                )
            })
            .collect()
    };
    // (`B`'s abstract getter alone: no setter that throws is written for
    // a member that defines nothing.)
    assert_eq!(halves("B"), [(true, true)]);
    assert_eq!(halves("C"), [(true, false), (false, false)]);
}

#[test]
fn what_the_forms_leave_is_refused_with_its_owner() {
    for (source, at, construct, writes) in REFUSED {
        // (A method's write is row `method-slot-write`'s error too, O-192,
        // PRF-024.)
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let diagnostics = common::without_method_writes(source, diagnostics, writes);
        assert_eq!(
            at_texts(source, &diagnostics),
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
}

#[test]
fn an_error_under_a_suppression_directive_is_the_pins_error_and_the_directive_s_warning() {
    for (source, expected) in PINS_ERRORS {
        assert_eq!(located(source), texts(expected), "{source}");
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
    // (`k.m`'s write is row `method-slot-write`'s error, O-192, PRF-024.)
    let diagnostics = common::without_method_writes(&source, diagnostics, &["k.m"]);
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
fn an_optional_method_is_read_as_its_property_whatever_the_script_writes() {
    // Through `?.` or `!`, the property's value, which a write of the
    // script or of the library (`Object.assign`, I-347) may have replaced
    // (`own_calls`, I-387, INT-084): no walk of the script's writes decides
    // it, so a write of another name, a number-like key, a static field of
    // the name, a constructor's plain parameter or a field of a class that
    // extends none change nothing.
    let typed_ast = lowered(
        "class C {\n  m?(): number {\n    return 1;\n  }\n  n = 0;\n}\nfunction main(): number {\n  const c = new C();\n  c.n = 2;\n  const xs: number[] = [0];\n  for (let i = 0; i < xs.length; i++) {\n    xs[i] = i;\n  }\n  return (c.m?.() ?? 9) + c.m!();\n}\n",
    );
    let calls = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::MethodCall { .. }))
        .count();
    let reads = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "m"))
        .count();
    assert_eq!((calls, reads), (0, 2));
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
            exprs(&typed_ast).into_iter().any(
                |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "m")
            ),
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
        let typed_ast = lowered_writing_methods(&source, &["super.toString"]);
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

/// A member of another kind over a private one, or a private one over it, is
/// the pin's error at the class (TS2415) and no refusal beside it: the fix
/// leaves no member of one name. A public one keeps the pin's error of the
/// kinds alone (INT-461).
#[test]
fn a_member_over_a_private_one_has_the_pins_error_alone() {
    for (base, own, message) in [
        (
            "private pv: string = \"p\";",
            "get pv(): string { return \"c\"; }",
            "Class 'B' incorrectly extends base class 'A'.",
        ),
        (
            "constructor(private pv: string) {}",
            "get pv(): string { return \"c\"; }",
            "Class 'B' incorrectly extends base class 'A'.",
        ),
        (
            "pv: string = \"p\";",
            "private get pv(): string { return \"c\"; }",
            "Class 'B' incorrectly extends base class 'A'.",
        ),
        (
            "readonly pv: string = \"p\";",
            "get pv(): string { return \"c\"; }",
            "'pv' is defined as a property in class 'A', but is overridden here in 'B' as an accessor.",
        ),
    ] {
        let source = format!(
            "class A {{ {base} }}\nclass B extends A {{ {own} }}\nfunction main(): number {{ return 0; }}"
        );
        let found: Vec<String> = common::typecheck_checked(&source, FILE)
            .unwrap()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();
        assert_eq!(found, [message], "{source}");
    }
}
