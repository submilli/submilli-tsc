//! A script's classes, through the API (INT-024, D-414): a class of the
//! top level with no `extends` and no type parameters is a
//! `TypedClassDecl` and a class entry of the script's package, its `new` a
//! call of its constructor, its instance's members read as fields and its
//! methods called on it (`MethodCall` of the class), its statics globals
//! and functions of their own, initialized where the class is declared
//! (`class_declaration_points`), `this` its instance, and `instanceof` of a
//! class the `InstanceOf` of its type. What this part does not lower is
//! refused with its owner. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/567_*`
//! to `584_*`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::{check_script, placeholders, typecheck_to_typed_ast};
use submilli_front_end::typed_ast::{
    GlobalKind, TypedClassAccessor, TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind,
    TypedTypeDecl,
};
use submilli_front_end::{
    Diagnostic, ExprId, FileId, Member, StmtId, Type, TypedAst, Visibility, mangle,
};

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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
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

/// The class `name` the tree declares.
fn class<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t TypedClassDecl {
    typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) if class.name.name == name => Some(class),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no class {name}: {:#?}", typed_ast.types))
}

fn main_of(name: &str) -> submilli_front_end::MangledName {
    mangle::package_symbol("main", name)
}

/// The instance type of the class `name` of the script.
fn instance(name: &str) -> Type {
    Type::class_ref(
        submilli_front_end::Package("main".to_string()),
        name.to_string(),
        main_of(name),
        Vec::new(),
    )
}

const POINT: &str = "interface Named {\n  readonly label: string;\n}\nclass Point implements Named {\n  static count: number = 0;\n  static readonly origin: string = \"o\";\n  readonly label: string = \"p\";\n  private z: number = 3;\n  protected w?: number;\n  constructor(public x: number, private readonly y: number = 2) {\n    Point.count += 1;\n  }\n  get sum(): number {\n    return this.x + this.y + this.z;\n  }\n  set sum(v: number) {\n    this.x = v;\n  }\n  norm(k: number): number {\n    return this.sum * k;\n  }\n  private hidden(): number {\n    return this.z;\n  }\n  static make(): Point {\n    return new Point(1);\n  }\n}\nfunction main(): number {\n  const p = Point.make();\n  p.sum = 4;\n  const e: unknown = p;\n  return p.norm(2) + Point.count + (e instanceof Point ? 1 : 0);\n}\n";

#[test]
fn a_class_is_a_declaration_of_its_members_and_an_entry_of_the_script() {
    let typed_ast = lowered(POINT);
    let point = class(&typed_ast, "Point");
    assert_eq!(point.mangled_name, main_of("Point"));
    assert!(point.generics.names.is_empty() && point.extends.is_none());
    assert_eq!(point.implements, [main_of("Named")]);
    // The parameter properties first, each assigned from its parameter;
    // then the fields in the order of the source, an optional one defined
    // as `undefined` (JavaScript's field definition).
    let fields: Vec<(&str, bool, Visibility, bool, bool, bool)> = point
        .fields
        .iter()
        .map(|field| {
            (
                field.name.name.as_str(),
                field.auto_assigned,
                field.visibility,
                field.readonly,
                field.optional,
                field.initializer.is_some(),
            )
        })
        .collect();
    assert_eq!(
        fields,
        [
            ("x", true, Visibility::Public, false, false, false),
            ("y", true, Visibility::Private, true, false, false),
            ("label", false, Visibility::Public, true, false, true),
            ("z", false, Visibility::Private, false, false, true),
            ("w", false, Visibility::Protected, false, true, true),
        ]
    );
    // The constructor's parameters, a defaulted one optional, each
    // initialized in the body's prologue.
    let constructor = point.constructor.as_ref().unwrap();
    let params: Vec<(&str, bool)> = constructor
        .params
        .iter()
        .map(|param| (param.name.name.as_str(), param.optional))
        .collect();
    assert_eq!(params, [("x", false), ("y", true)]);
    assert_eq!(
        typed_ast.parameter_default_prologues.get(&constructor.body),
        Some(&2)
    );
    let methods: Vec<(&str, Visibility)> = point
        .methods
        .iter()
        .map(|method| (method.name.name.as_str(), method.visibility))
        .collect();
    assert_eq!(
        methods,
        [
            ("norm", Visibility::Public),
            ("hidden", Visibility::Private)
        ]
    );
    let accessors: Vec<(&str, bool)> = point
        .accessors
        .iter()
        .map(|accessor| {
            (
                accessor.name().name.as_str(),
                matches!(accessor, TypedClassAccessor::Getter { .. }),
            )
        })
        .collect();
    assert_eq!(accessors, [("sum", true), ("sum", false)]);
}

#[test]
fn a_classs_statics_are_globals_and_functions_where_it_is_declared() {
    let typed_ast = lowered(POINT);
    let point = class(&typed_ast, "Point");
    // The statics: a function of the tree, and a `const` global each,
    // rebindable where it is not `readonly`.
    assert_eq!(point.static_methods.get("make"), Some(&Visibility::Public));
    assert_eq!(
        point
            .static_fields
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["count", "origin"]
    );
    let make = typed_ast
        .functions
        .iter()
        .find(|function| function.mangled_name == mangle::static_member(&main_of("Point"), "make"))
        .unwrap();
    assert_eq!(make.name.name, "Point.make");
    assert_eq!(make.return_type, instance("Point"));
    let globals: Vec<(&str, GlobalKind)> = typed_ast
        .globals
        .iter()
        .map(|global| (global.name.name.as_str(), global.kind))
        .collect();
    assert_eq!(
        globals,
        [
            ("Point.count", GlobalKind::Const),
            ("Point.origin", GlobalKind::Const)
        ]
    );
    assert_eq!(
        typed_ast
            .rebindable_globals
            .get(&mangle::static_member(&main_of("Point"), "count"))
            .map(String::as_str),
        Some("Point.count")
    );
    assert!(
        !typed_ast
            .rebindable_globals
            .contains_key(&mangle::static_member(&main_of("Point"), "origin"))
    );
    // Declared before its static fields' initializers run.
    assert_eq!(
        typed_ast.class_declaration_points.get(&main_of("Point")),
        Some(&0)
    );
    assert_eq!(typed_ast.top_level_statements.len(), 2);
    // Its instance's fields in the class tables, an accessor's property
    // not among them (upstream's `record_runtime_class_fields`).
    let Some(Type::Object { fields, .. }) = typed_ast.runtime_class_fields.get(&instance("Point"))
    else {
        panic!("{:#?}", typed_ast.runtime_class_fields);
    };
    assert_eq!(
        fields.keys().map(String::as_str).collect::<Vec<_>>(),
        ["label", "w", "x", "y", "z"]
    );
}

#[test]
fn a_classs_uses_are_its_constructors_call_its_members_reads_and_calls_and_its_statics() {
    let typed_ast = lowered(POINT);
    let point = instance("Point");
    let constructor = mangle::extend(&main_of("Point"), "constructor");
    let kinds = exprs(&typed_ast);
    // `new Point(1)`.
    assert!(kinds.iter().any(|e| matches!(&e.kind,
        TypedExprKind::Call { mangled, args, .. } if *mangled == constructor && args.len() == 2)
        && e.ty == point));
    // `Point.make()`, the static's function.
    let make = mangle::static_member(&main_of("Point"), "make");
    assert!(
        kinds
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if *mangled == make))
    );
    // `p.norm(2)` and `this.hidden()`-like calls: on the instance, of the
    // class.
    assert!(kinds.iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { iface, member: Member::Named(name), .. }
            if *iface == main_of("Point") && name.name == "norm")));
    // `this.sum`, an accessor's property read by name; `this` the instance.
    assert!(kinds.iter().any(|e| matches!(&e.kind,
        TypedExprKind::FieldAccess { receiver, name }
            if name.name == "sum"
                && matches!(expr(&typed_ast, *receiver).kind, TypedExprKind::This)
                && expr(&typed_ast, *receiver).ty == point)));
    // `Point.count`, the static's global, read and written.
    let count = mangle::static_member(&main_of("Point"), "count");
    assert!(
        kinds.iter().any(
            |e| matches!(&e.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == count)
        )
    );
    let statements = stmts(&typed_ast);
    assert!(
        statements
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == count))
    );
    // `p.sum = 4`, through the setter, by name.
    assert!(
        statements
            .iter()
            .any(|s| matches!(s, TypedStmtKind::AssignField { name, .. } if name.name == "sum"))
    );
    // `e instanceof Point`.
    assert!(kinds.iter().any(|e| matches!(&e.kind,
        TypedExprKind::InstanceOf { class, .. } if *class == point)
        && e.ty == Type::Boolean));
}

#[test]
fn the_members_of_an_instance_of_a_class_of_the_global_scope_are_read_by_name() {
    // `Error`'s fields, through a subclass of the global scope too
    // (`TypeError`'s `message` is `Error`'s), and `instanceof` of each.
    let typed_ast = lowered(
        "function f(e: unknown): string {\n  if (e instanceof TypeError) {\n    return e.message + e.name;\n  }\n  const plain = new Error(\"m\", { cause: 1 });\n  return String(plain.cause);\n}\nfunction main(): number {\n  return f(1).length;\n}\n",
    );
    let read: Vec<&str> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(read, ["message", "name", "cause"]);
    let error = mangle::prelude("TypeError");
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::InstanceOf { class: Type::ClassRef { mangled, .. }, .. } if *mangled == error)));
}

#[test]
fn a_static_field_is_written_as_its_global_and_a_this_type_is_the_class() {
    let typed_ast = lowered(
        "class C {\n  static n: number = 1;\n  static m: number = C.n + 1;\n  me(): this {\n    return this;\n  }\n}\nfunction main(): number {\n  C.n = 2;\n  C.n += 1;\n  C.n++;\n  ++C.n;\n  const c = new C().me().me();\n  return C.n + C.m + (c instanceof C ? 0 : 1);\n}\n",
    );
    let n = mangle::static_member(&main_of("C"), "n");
    let statements = stmts(&typed_ast);
    let writes = statements
        .iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == n))
        .count();
    // Its initializer, `=`, `+=` and `++C.n`.
    assert_eq!(writes, 4);
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::PostfixUnary { target: submilli_front_end::typed_ast::PostfixTarget::Global { mangled, .. }, .. }
            if *mangled == n)));
    let me = &class(&typed_ast, "C").methods[0];
    assert_eq!(me.return_type, instance("C"));
}

/// What this part does not lower, each a program, the text its refusal is
/// at and the construct it names, by owner.
const REFUSED: [(&str, &str, &str); 65] = [
    // INT-066 (D-418, D-419, D-422, D-423).
    (
        "abstract class A {\n  abstract x: number;\n  y: number = 1;\n}\nclass B extends A {\n  x: number = 2;\n}\nfunction main(): number { return new B().x; }",
        "abstract x: number;",
        "the abstract property `x` of the class `A`",
    ),
    (
        "class A {\n  constructor(public v: number) {}\n}\nclass B extends A {\n  constructor() {\n    const r = super(1);\n  }\n}\nfunction main(): number { return new B().v; }",
        "super(1)",
        "the value of `super(…)`",
    ),
    (
        "class R extends RegExp {}\nfunction main(): number { return 0; }",
        "RegExp",
        "the base `RegExp` of the class `R`, which the global scope declares as no class",
    ),
    (
        "class A {\n  m(): string {\n    return \"a\";\n  }\n}\nclass B extends A {\n  m(): string {\n    const o = {\n      toString(): string {\n        return \"o\" + super.toString();\n      },\n    };\n    return o.toString();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toString",
        "`super` in an object literal's method",
    ),
    (
        "function main(): number {\n  const o = {\n    k(): number {\n      return super.toString().length;\n    },\n  };\n  return o.k();\n}",
        "super.toString",
        "`super` in an object literal's method",
    ),
    // INT-064: a generic base of the global scope.
    (
        "class M extends Map<string, number> {}\nfunction main(): number { return 0; }",
        "Map<string, number>",
        "the generic base `Map<string, number>` of the class `M`",
    ),
    (
        "class B {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\nclass D extends B {\n  get x(): number {\n    return 99;\n  }\n}\nfunction main(): number { return new D().x; }",
        "get x(): number {\n    return 99;\n  }",
        "the accessor `x` of the class `D` with no setter, over `B`'s, which has one",
    ),
    (
        "abstract class A {\n  abstract get size(): number;\n}\nclass C extends A {\n  size = 4;\n}\nfunction main(): number { return new C().size; }",
        "size = 4;",
        "the field `size` of the class `C` over the accessor `size` of `A`",
    ),
    (
        "class B {\n  get x(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  m(): number {\n    return super.x;\n  }\n}\nfunction main(): number { return new D().m(); }",
        "super.x",
        "the member `super.x` of a base read through `super`",
    ),
    (
        "class B {}\nclass D extends B {\n  toString(): string {\n    return \"d\" + super.toString();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toString",
        "the call of `super.toString`, a method no class of the chain declares",
    ),
    (
        "const o = {\n  toString(): string {\n    return \"o\" + super.toString();\n  },\n};\nfunction main(): string { return o.toString(); }",
        "super.toString",
        "`super` in an object literal's method",
    ),
    (
        "class B {\n  static s: number = 1;\n}\nclass D extends B {}\nfunction main(): number {\n  D.s = 2;\n  return B.s;\n}",
        "D.s",
        "the static field `B.s` written through the class `D`",
    ),
    (
        "class B {\n  m(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  m = (): number => 2;\n}\nfunction main(): number { return new D().m(); }",
        "m = (): number => 2;",
        "the field `m` of the class `D` over the method `m` of `B`",
    ),
    (
        // An accessor over an abstract property: the property is the
        // root (D-423), its class's redeclarations rooted at it.
        "abstract class A {\n  abstract size: number;\n}\nclass B extends A {\n  get size(): number {\n    return 3;\n  }\n  set size(v: number) {}\n}\nfunction main(): number { return new B().size; }",
        "abstract size: number;",
        "the abstract property `size` of the class `A`",
    ),
    (
        "class B {\n  v = 1;\n  get x(): number {\n    return this.v;\n  }\n  set x(n: number) {\n    this.v = n;\n  }\n}\nclass D extends B {\n  set x(n: number) {\n    this.v = n * 10;\n  }\n}\nfunction main(): number { return new D().v; }",
        "set x(n: number) {\n    this.v = n * 10;\n  }",
        "the accessor `x` of the class `D` with no getter, over `B`'s, which has one",
    ),
    (
        "class C {\n  static {\n    console.log(1);\n  }\n}\nfunction main(): number { return 0; }",
        "static {\n    console.log(1);\n  }",
        "a static block of the class `C`",
    ),
    (
        "class C {\n  [k: string]: number;\n}\nfunction main(): number { return 0; }",
        "[k: string]: number;",
        "an index signature of the class `C`",
    ),
    (
        "class C {\n  accessor x = 1;\n}\nfunction main(): number { return 0; }",
        "accessor x = 1;",
        "the auto-accessor `x` of the class `C`",
    ),
    (
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }",
        "m?(): number {\n    return 1;\n  }",
        "the optional method `m` of the class `C`",
    ),
    (
        "class C {\n  static get x(): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }",
        "static get x(): number {\n    return 1;\n  }",
        "the static accessor `x` of the class `C`",
    ),
    (
        "class C {\n  static n: number = 1;\n  static m(): number {\n    return this.n;\n  }\n}\nfunction main(): number { return 0; }",
        "this",
        "`this` in a static member of the class `C`",
    ),
    (
        "class C {\n  static m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const f = C.m;\n  return f();\n}",
        "C.m",
        "the static method `C.m` read as a value",
    ),
    (
        "class C {\n  n: number = 2;\n}\nfunction f(x: C & { extra?: number }): number {\n  return x.n;\n}\nfunction main(): number { return 0; }",
        "x.n",
        "the member `x.n` of an intersection with a class's instance",
    ),
    (
        "class C {\n  x: number = 1;\n  y: number = 2;\n}\nfunction f(c: C, k: \"x\" | \"y\"): number {\n  return c[k];\n}\nfunction main(): number { return 0; }",
        "c[k]",
        "the element `c[k]` of a class's instance",
    ),
    (
        "class C {\n  x: number = 1;\n  y: number = 2;\n}\nfunction f(c: C, k: keyof C): void {\n  c[k] = 3;\n}\nfunction main(): number { return 0; }",
        "c[k]",
        "the element `c[k]` of a class's instance",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  c.m = (): number => 2;\n  return c.m();\n}",
        "c.m",
        "the method `m` of the class `C` written",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  c[\"m\"] = (): number => 2;\n  return 0;\n}",
        "c[\"m\"]",
        "the method `m` of the class `C` written",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n  reset(): void {\n    this.m = (): number => 3;\n  }\n}\nfunction main(): number { return 0; }",
        "this.m",
        "the method `m` of the class `C` written",
    ),
    (
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  C.sm = (): number => 5;\n  return C.sm();\n}",
        "C.sm",
        "the static method `C.sm` written",
    ),
    (
        "class C {\n  [\"comp\"]: number = 3;\n}\nfunction main(): number { return 0; }",
        "[\"comp\"]",
        "the computed name `[\"comp\"]` of a member of the class `C`",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const k = \"m\";\n  return new C()[k]();\n}",
        "new C()[k]",
        "the method `m` of the class `C` called by a key that is no string literal",
    ),
    (
        "class C {\n  1(): number {\n    return 5;\n  }\n}\nfunction main(): number {\n  return (new C()[1])();\n}",
        "new C()[1]",
        "the method `1` of the class `C` called by a key that is no string literal",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  c.toString = (): string => \"x\";\n  return c.m();\n}",
        "c.toString",
        "the member `toString` that the class `C` does not declare, written",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  c[\"toString\"] = (): string => \"x\";\n  return c.m();\n}",
        "c[\"toString\"]",
        "the member `toString` that the class `C` does not declare, written",
    ),
    (
        "class D {\n  constructor() {\n    this.toString = (): string => \"d\";\n  }\n}\nfunction main(): number { return 0; }",
        "this.toString",
        "the member `toString` that the class `D` does not declare, written",
    ),
    (
        "class C {\n  static s?: number = 1;\n}\nfunction main(): number {\n  delete C.s;\n  return 0;\n}",
        "C.s",
        "the `delete` of the static field `C.s`",
    ),
    (
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  for (C.sm of [(): number => 2]) {}\n  return C.sm();\n}",
        "C.sm",
        "the static method `C.sm` written",
    ),
    (
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  ({ a: C.sm } = { a: (): number => 2 });\n  return C.sm();\n}",
        "C.sm",
        "the static method `C.sm` written",
    ),
    (
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  C.sm &&= (): number => 2;\n  return C.sm();\n}",
        "C.sm",
        "the static method `C.sm` written",
    ),
    (
        "class C {\n  x = 1;\n  m(): number {\n    if (this instanceof D) {\n      const t = this;\n      return t.y;\n    }\n    return 0;\n  }\n}\nclass D {\n  y = 2;\n}\nfunction main(): number { return new C().m(); }",
        "this",
        "`this` of the class `C` narrowed",
    ),
    (
        "class C {\n  static s: number = 1;\n}\nfunction main(): number {\n  const k = \"s\" as const;\n  return C[k];\n}",
        "C[k]",
        "the static field `C.s` by a key that is no literal",
    ),
    (
        "class C {\n  static s: number = 1;\n}\nfunction main(): number {\n  const k = \"s\" as const;\n  C[k] = 2;\n  return C.s;\n}",
        "C[k]",
        "the static field `C.s` by a key that is no literal",
    ),
    (
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const k = \"sm\" as const;\n  return C[k]();\n}",
        "C[k]",
        "the static method `C.sm` by a key that is no literal",
    ),
    (
        "class C {\n  static s: number = 1;\n  static t: number = 2;\n}\nfunction f(k: \"s\" | \"t\"): number {\n  return C[k];\n}\nfunction main(): number { return f(\"s\"); }",
        "C[k]",
        "the element `C[k]` of a class",
    ),
    (
        "class C {\n  x = 1;\n  constructor() {\n    console.log(new.target === C);\n  }\n}\nfunction main(): number { return new C().x; }",
        "new.target",
        "`new.target`",
    ),
    // PRF-008 (row `static-field-init`, O-08).
    (
        "class C {\n  static x: number | undefined;\n}\nfunction main(): number { return 0; }",
        "x",
        "the static field `x` of the class `C` of no initializer",
    ),
    // PRF-001 (row `decorators`).
    (
        "function dec(t: unknown, c: unknown): void {}\n@dec\nclass C {\n  x = 1;\n}\nfunction main(): number { return new C().x; }",
        "@dec",
        "a decorator",
    ),
    (
        "function dec(t: unknown, c: unknown): void {}\nclass C {\n  @dec\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number { return new C().m(); }",
        "@dec",
        "a decorator",
    ),
    (
        "function dec(t: unknown, c: unknown): void {}\nclass C {\n  constructor(@dec public x: number) {}\n}\nfunction main(): number { return new C(1).x; }",
        "@dec",
        "a decorator",
    ),
    // INT-064 (a generic base is a generic class, whose refusal is the
    // root of its subclass's).
    (
        "class B<T> {\n  t: T | null = null;\n}\nclass C extends B<number> {}\nfunction main(): number { return 0; }",
        "T",
        "the generic class `B`",
    ),
    (
        "class C<T> {}\nfunction main(): number { return 0; }",
        "T",
        "the generic class `C`",
    ),
    (
        "class C {\n  m<T>(t: T): T {\n    return t;\n  }\n}\nfunction main(): number { return 0; }",
        "T",
        "the generic method `m` of the class `C`",
    ),
    // INT-065.
    (
        "class C {\n  #x: number = 1;\n}\nfunction main(): number { return 0; }",
        "#x",
        "the private name `#x` of the class `C`",
    ),
    (
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B): number {\n  return u.m();\n}\nfunction main(): number { return 0; }",
        "u.m",
        "the member `u.m` of a value that may be an instance of one of several classes",
    ),
    (
        "class E {\n  kind: \"e\" = \"e\";\n}\nfunction f(r: E | { kind: \"ok\" }): string {\n  return r.kind;\n}\nfunction main(): number { return 0; }",
        "r.kind",
        "the member `r.kind` of a value that may be a class's instance or another value",
    ),
    (
        "class C {\n  x: number = 1;\n  constructor() {\n    return { x: 2 };\n  }\n}\nfunction main(): number { return new C().x; }",
        "return { x: 2 };",
        "a `return` of a value in the constructor of the class `C`",
    ),
    (
        "function g(): number { return 1; }\nfunction main(): number {\n  const u: unknown = 1;\n  return u instanceof g ? 1 : 0;\n}",
        "u instanceof g",
        "`instanceof` of the value `g` that is no class",
    ),
    // INT-054 (JavaScript's unbound method, CD-020).
    (
        "class B {\n  m(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  f(): () => number {\n    return super.m;\n  }\n}\nfunction main(): number { return 0; }",
        "super.m",
        "the method `super.m` read as a value",
    ),
    (
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const f = new C().m;\n  return 0;\n}",
        "new C().m",
        "the method `m` of the class `C` read as a value",
    ),
    // EXT-001 (rows `overloads`, `class-values`, `nested-classes`).
    (
        "abstract class A {\n  abstract m(x: number): number;\n  abstract m(x: string): number;\n}\nfunction main(): number { return 0; }",
        "abstract m(x: number): number;",
        "the overloads of `m` of the class `A`",
    ),
    (
        "class C {\n  m(x: number): number;\n  m(x: number): number {\n    return x;\n  }\n}\nfunction main(): number { return 0; }",
        "m(x: number): number;",
        "the overloads of `m` of the class `C`",
    ),
    (
        "class C {\n  constructor(x: number);\n  constructor(x: number) {}\n}\nfunction main(): number { return 0; }",
        "constructor(x: number);",
        "the overloads of the constructor of the class `C`",
    ),
    (
        "class C {}\nfunction main(): number {\n  const K = C;\n  return 0;\n}",
        "C",
        "the class `C` read as a value",
    ),
    (
        "function main(): number {\n  const K = class {};\n  return 0;\n}",
        "class {}",
        "a class expression",
    ),
    (
        "function main(): number {\n  class L {}\n  return 0;\n}",
        "class L {}",
        "the class `L` declared below the top level",
    ),
];

#[test]
fn what_this_part_does_not_lower_is_refused_with_its_owner() {
    for (source, at, construct) in REFUSED {
        let found = located(source);
        assert_eq!(
            found,
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
}

#[test]
fn a_member_reached_only_under_a_suppression_directive_is_refused() {
    for (source, construct) in [
        // Two members of one name (TS2300, TS2393), a parameter property
        // beside a field of its name (TS2300): an entry holds one member
        // of a name.
        (
            "class C {\n  // @ts-ignore\n  x = 1;\n  // @ts-ignore\n  x = 2;\n}\nfunction main(): number { return new C().x; }",
            "the second declaration of `x` of the class `C`",
        ),
        (
            "class C {\n  // @ts-ignore\n  m(): number { return 1; }\n  // @ts-ignore\n  m(): number { return 2; }\n}\nfunction main(): number { return new C().m(); }",
            "the second declaration of `m` of the class `C`",
        ),
        (
            "class C {\n  // @ts-ignore\n  x = 1;\n  // @ts-ignore\n  constructor(public x: number) {}\n}\nfunction main(): number { return new C(1).x; }",
            "the second declaration of `x` of the class `C`",
        ),
        // A setter's optional parameter (TS1051) and an `async`
        // constructor (TS1089).
        (
            "class C {\n  // @ts-ignore\n  set s(v?: number) {}\n}\nfunction main(): number { return 0; }",
            "a `SetAccessor`",
        ),
        (
            "class C {\n  // @ts-ignore\n  async constructor() {}\n}\nfunction main(): number { return 0; }",
            "a `Constructor`",
        ),
        // A getter's parameter (TS1054), a setter of no parameter, of two
        // or of a rest one (TS1049, TS1053), two constructors' bodies
        // (TS2392), a static `prototype` (TS2699), a write of a getter's
        // property alone (TS2540).
        (
            "class C {\n  // @ts-ignore\n  get x(a: number) { return a; }\n}\nfunction main(): number { return 0; }",
            "a `GetAccessor`",
        ),
        (
            "class C {\n  // @ts-ignore\n  set s() {}\n}\nfunction main(): number { return 0; }",
            "a `SetAccessor`",
        ),
        (
            "class C {\n  // @ts-ignore\n  set s(a: number, b: number) {}\n}\nfunction main(): number { return 0; }",
            "a `SetAccessor`",
        ),
        (
            "class C {\n  // @ts-ignore\n  set s(...a: number[]) {}\n}\nfunction main(): number { return 0; }",
            "a `SetAccessor`",
        ),
        (
            "class C {\n  // @ts-ignore\n  constructor() {}\n  // @ts-ignore\n  constructor() {}\n}\nfunction main(): number { return 0; }",
            "the overloads of the constructor of the class `C`",
        ),
        (
            "class C {\n  // @ts-ignore\n  static prototype = 1;\n}\nfunction main(): number { return 0; }",
            "the static member `prototype` of the class `C`",
        ),
        // A field named `constructor` (TS18006), `instanceof` of a
        // primitive (TS2358).
        (
            "class C {\n  // @ts-ignore\n  \"constructor\" = 1;\n}\nfunction main(): number { return 0; }",
            "the field `constructor` of the class `C`",
        ),
        // A getter or a setter named `constructor` (TS1341).
        (
            "class C {\n  x = 1;\n  // @ts-ignore\n  get constructor(): number { return 1; }\n}\nfunction main(): number { return new C().x; }",
            "the accessor `constructor` of the class `C`",
        ),
        (
            "class C {\n  x = 1;\n  // @ts-ignore\n  set constructor(v: number) {}\n}\nfunction main(): number { return new C().x; }",
            "the accessor `constructor` of the class `C`",
        ),
        (
            "class C {\n  x = 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  return 1 instanceof C ? 1 : 0;\n}",
            "`instanceof` of a primitive value",
        ),
        (
            "class C {\n  get go(): number { return 1; }\n}\nfunction main(): number {\n  const c = new C();\n  // @ts-ignore\n  c.go = 2;\n  return c.go;\n}",
            "the property `go` of the class `C` that only a getter declares, written",
        ),
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, [not_lowered(construct)], "{source}");
    }
}

#[test]
fn an_abstract_member_no_class_implements_and_super_written_are_refused_under_a_directive() {
    for (source, construct) in [
        // An abstract member no class implements, reached (TS2511,
        // TS2515, TS1244), `super` written (a member, a pattern's and a
        // loop's target), `super(…)` in a parameter's default and a
        // cycle of bases (TS2506): INT-066, D-423.
        (
            "abstract class A {\n  x = 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  const a: A = new A();\n  return a.x;\n}",
            "the abstract class `A` constructed",
        ),
        (
            "abstract class A {\n  abstract m(): number;\n}\n// @ts-ignore\nclass C extends A {}\nfunction main(): number { return 0; }",
            "the class `C`, which implements no `m` of the abstract class `A`",
        ),
        (
            "abstract class A {\n  abstract get g(): number;\n  abstract m(): number;\n}\nabstract class M extends A {\n  m(): number {\n    return 1;\n  }\n}\n// @ts-ignore\nclass C extends M {}\nfunction main(): number { return 0; }",
            "the class `C`, which implements no `g` of the abstract class `A`",
        ),
        (
            "class C {\n  // @ts-ignore\n  abstract m(): number;\n}\nfunction main(): number { return 0; }",
            "the abstract member `m` of the class `C`, which is not abstract",
        ),
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  f(): number {\n    // @ts-ignore\n    super.x = 3;\n    return this.x;\n  }\n}\nfunction main(): number { return new B().f(); }",
            "the member `super.x` of a base written through `super`",
        ),
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  f(): number {\n    // @ts-ignore\n    [super.x] = [5];\n    return this.x;\n  }\n}\nfunction main(): number { return new B().f(); }",
            "the member `super.x` of a base written through `super`",
        ),
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  f(): void {\n    // @ts-ignore\n    for (super.x of [1]) {\n    }\n  }\n}\nfunction main(): number { return 0; }",
            "the member `super.x` of a base written through `super`",
        ),
        (
            "class A {\n  constructor(public v: number) {}\n}\nclass B extends A {\n  // @ts-ignore\n  constructor(y = super(3)) {\n    super(1);\n  }\n}\nfunction main(): number { return new B().v; }",
            "the value of `super(…)`",
        ),
        (
            "// @ts-ignore\nclass A extends B {\n  a = 1;\n}\n// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nfunction main(): number { return 0; }",
            "the class `A`, of a cycle of bases",
        ),
        (
            "// @ts-ignore\nclass A extends A {\n  a = 1;\n}\nfunction main(): number { return 0; }",
            "the class `A`, of a cycle of bases",
        ),
        (
            "// @ts-ignore\nclass K0 extends K1 {}\n// @ts-ignore\nclass K1 extends K2 {}\n// @ts-ignore\nclass K2 extends K0 {}\nclass L extends K1 {}\nfunction main(): number { return 0; }",
            "the class `K0`, of a cycle of bases",
        ),
        (
            "abstract class S {\n  // @ts-ignore\n  static abstract f(): number;\n}\nfunction main(): number { return 0; }",
            "the static abstract method `f` of the class `S`",
        ),
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, [not_lowered(construct)], "{source}");
    }
}

#[test]
fn a_class_refused_is_the_root_of_its_uses_and_of_the_types_it_declares() {
    // Its `new`, its members, its type and `instanceof` of it add no error.
    let source = "class C<T> {\n  m(): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n}\nfunction f(c: C<number>): number {\n  const u: unknown = c;\n  return c.m() + (u instanceof C ? 1 : 0);\n}\nfunction main(): number {\n  return f(new C<number>());\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = at_texts(source, &diagnostics);
    assert_eq!(
        found,
        [("T".to_string(), not_lowered("the generic class `C`"))]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn a_return_in_a_closure_of_a_constructor_is_the_closures() {
    // The walk: an arrow's, a function expression's and an object
    // literal method's `return` in a constructor lower.
    let source = "class C {\n  x: number = 1;\n  constructor() {\n    const f = (): number => {\n      return 2;\n    };\n    const g = function (): number {\n      return 3;\n    };\n    const o = { m(): number { return 4; } };\n    this.x = f() + g() + o.m();\n  }\n}\nfunction main(): number {\n  return new C().x;\n}\n";
    lowered(source);
    // The search under an error (INT-026): the same closures, beside the
    // checker's error, give no error of the lowering's.
    for closure in [
        "() => {\n      return 1;\n    }",
        "function () {\n      return 1;\n    }",
        "(() => ({ m(): number { return 1; } }))()",
    ] {
        let source = format!(
            "class C {{\n  x: number = 1;\n  constructor() {{\n    const id = (a: number): number => a;\n    this.x = id(1, {closure});\n  }}\n}}\nfunction main(): number {{\n  return new C().x;\n}}\n"
        );
        let found: Vec<String> = located(&source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, ["Expected 1 arguments, but got 2."], "{source}");
    }
}

#[test]
fn a_member_in_a_program_with_errors_gives_the_checkers_diagnostics_alone() {
    // A receiver the lowering replaces with a placeholder (a call of
    // the wrong arity), read, written and updated; a getter with a
    // parameter; a member of a global class's instance (INT-026).
    for (source, expected) in [
        (
            "function main(): number {\n  return new Error(1, 2, 3).message.length;\n}",
            vec!["Expected 0-2 arguments, but got 3."],
        ),
        (
            "class C {\n  x: number = 1;\n  get g(): number { return 2; }\n}\nfunction mk(a: number): C { return new C(); }\nfunction main(): number {\n  const n = new C(1).x + new C(1).g + new C(1)[\"x\"];\n  mk().x += 5;\n  mk().x++;\n  return n + mk()!.x;\n}",
            vec![
                "Expected 0 arguments, but got 1.",
                "Expected 0 arguments, but got 1.",
                "Expected 0 arguments, but got 1.",
                "Expected 1 arguments, but got 0.",
                "Expected 1 arguments, but got 0.",
                "Expected 1 arguments, but got 0.",
            ],
        ),
        (
            "class C {\n  x: number = 1;\n}\nfunction mk(a: number): C { return new C(); }\nclass D {\n  y = mk().x;\n}\nfunction main(): number { return new D().y; }",
            vec!["Expected 1 arguments, but got 0."],
        ),
        (
            "class C {\n  get x(a: number) { return a; }\n}\nfunction main(): number { return new C().x; }",
            vec!["A 'get' accessor cannot have parameters."],
        ),
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, expected, "{source}");
    }
}

#[test]
fn an_async_or_generator_method_is_refused_for_its_syntax() {
    // (The runtime's declarations have no `Promise` or
    // `IterableIterator`: the checker's error is beside the refusal.)
    for source in [
        "class C {\n  *g() {\n    yield 1;\n  }\n}\nfunction main(): number { return 0; }",
        "class C {\n  async m(): Promise<number> {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }",
    ] {
        let found = located(source);
        assert_eq!(
            found.last().map(|(_, message)| message.as_str()),
            Some(not_lowered("a `MethodDeclaration`").as_str()),
            "{source}"
        );
    }
}

#[test]
fn a_documentation_comment_of_a_member_is_refused() {
    let source =
        "class C {\n  /** The x. */\n  x = 1;\n}\nfunction main(): number { return new C().x; }";
    assert_eq!(
        located(source),
        [("x = 1;".to_string(), not_lowered("a documentation comment"))]
    );
}

#[test]
fn a_base_classs_member_read_through_a_refused_subclass_is_rooted_at_its_refusal() {
    // `E` and `B` are refused (a private name, INT-065): the members
    // their bases declare, read through their instances, add no error.
    for (source, at) in [
        (
            "class E extends Error {\n  #p = 1;\n}\nfunction main(): number {\n  return new E(\"m\").message.length;\n}",
            "#p",
        ),
        (
            "class E extends Error {\n  #p = 1;\n}\nfunction main(): number {\n  try {\n    throw new E(\"m\");\n  } catch (e) {\n    if (e instanceof E) {\n      return e.message.length;\n    }\n  }\n  return 0;\n}",
            "#p",
        ),
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  #p = 1;\n}\nfunction main(): number {\n  return new B().x;\n}",
            "#p",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}");
    }
}

#[test]
fn a_class_that_implements_a_refused_interface_is_refused_with_no_error_of_its_own() {
    // `I` names `B` (refused, generic), and `A` implements `I`.
    let source = "interface I {\n  x: number;\n  b?: B<number>;\n}\nclass B<T> {\n  i: I | null = null;\n}\nclass A implements I {\n  x = 1;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [("T".to_string(), not_lowered("the generic class `B`"))]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn the_types_of_a_class_refused_through_its_component_are_refused_with_it() {
    // `A` is refused with `B`, which it names, after its build: the alias
    // its method declares is no type of the tree.
    let source = "class A {\n  b: B<number> | null = null;\n  m(): number {\n    type N = { q: number };\n    const n: N = { q: 1 };\n    return n.q;\n  }\n}\nclass B<T> {\n  a: A | null = null;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [("T".to_string(), not_lowered("the generic class `B`"))]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn the_types_of_a_chain_of_classes_refused_through_their_bodies_are_refused() {
    // `X` is refused (generic); `A`'s method returns `J1`, a type of
    // `X`'s body, so `A` is refused, then `B` by `A`'s `K1`, then `C` by
    // `B`'s `L1`: no type of their bodies stays in the tree.
    let source = "class X<T> {\n  m() { interface J1 { a: number } const j: J1 = { a: 1 }; return j; }\n}\nclass A {\n  k() { return new X<number>().m(); }\n  n() { interface K1 { a: number } const q: K1 = { a: 1 }; return q; }\n}\nclass B {\n  k() { return new A().n(); }\n  p() { interface L1 { c: number } const l: L1 = { c: 1 }; return l; }\n}\nclass C {\n  k() { return new B().p(); }\n  r() { interface M1 { c: C | null } const l: M1 = { c: null }; return l.c === null ? 1 : 0; }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [("T".to_string(), not_lowered("the generic class `X`"))]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn a_chain_of_many_classes_refused_through_their_bodies_is_refused_in_linear_time() {
    // Each class returns a type of the previous one's body: one pass of
    // the work list refuses them all, at a cost linear in the classes.
    let count = 2_000;
    let mut source = String::from(
        "class X0<T> {\n  n() { interface K0 { a: number } const q: K0 = { a: 1 }; return q; }\n}\n",
    );
    for index in 1..count {
        let previous = index - 1;
        let base = if previous == 0 {
            "X0<number>".to_string()
        } else {
            format!("X{previous}")
        };
        writeln!(
            source,
            "class X{index} {{\n  k() {{ return new {base}().n(); }}\n  n() {{ interface K{index} {{ a: number }} const q: K{index} = {{ a: 1 }}; return q; }}\n}}"
        )
        .unwrap();
    }
    source.push_str("function main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let elapsed = started.elapsed();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(typed_ast.types.is_empty());
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn the_uses_of_a_class_refused_through_its_component_are_rooted_at_its_refusal() {
    // `A` is built, then refused with `B`, which it names: each use of
    // its members, read, called or written (a static too, which is no
    // global of the tree), is refused with no error of its own.
    let header = "class A {\n  b: B<number> | null = null;\n  n: number = 1;\n  static s: number = 1;\n  m(): number { return 2; }\n}\nclass B<T> {\n  a: A | null = null;\n}\n";
    let uses = [
        "A.s = 2;\n  return 1;",
        "A.s++;\n  return 1;",
        "A.s += 1;\n  return 1;",
        "[A.s] = [3];\n  return 1;",
        "for (A.s of [1, 2]) {}\n  return 1;",
        "({ q: A.s } = { q: 4 });\n  return 1;",
        "return A.s;",
        "const a = new A();\n  return a.n + a.m();",
        "const a = new A();\n  a.n = 3;\n  return a.n;",
    ];
    for body in uses {
        let source = format!("{header}function main(): number {{\n  {body}\n}}\n");
        assert_eq!(
            located(&source),
            [("T".to_string(), not_lowered("the generic class `B`"))],
            "{source}"
        );
    }
}

#[test]
fn a_class_lowers_in_a_program_with_errors() {
    // The checker's errors alone: a statement of a method an error covers
    // is a placeholder, and the class stays in the tree (INT-026).
    let source = "class C {\n  x: number = 1;\n  m(): number {\n    const s: string = this.x;\n    return this.x;\n  }\n}\nfunction main(): number {\n  return new C().m();\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'string'."]
    );
    let typed_ast = checked.typed_ast;
    assert_eq!(class(&typed_ast, "C").methods.len(), 1);
    assert_eq!(placeholders(&typed_ast).len(), 1);
}

#[test]
fn the_tables_are_the_same_in_any_order_of_classes_and_functions() {
    // The runtime tests and the class tables are built from the set of the
    // script's types: the order of its classes and functions decides none
    // (each class's static initializers name no later class).
    let parts = [
        "class A {\n  b: B | null = null;\n  n: number = 1;\n}\n",
        "class B {\n  a: A[] = [];\n  get count(): number {\n    return this.a.length;\n  }\n}\n",
        "function f(a: A): number {\n  return a.b === null ? a.n : a.b.count;\n}\n",
        "function g(u: unknown): number {\n  return u instanceof B ? u.a.length : 0;\n}\n",
        "function main(): number {\n  return f(new A()) + g(new B());\n}\n",
    ];
    let mut orders = vec![parts.to_vec()];
    let mut reversed = parts.to_vec();
    reversed.reverse();
    orders.push(reversed);
    orders.push(vec![parts[1], parts[3], parts[0], parts[4], parts[2]]);
    let tables: Vec<String> = orders
        .iter()
        .map(|order| {
            let typed_ast = lowered(&order.concat());
            format!(
                "{:?}\n{:?}\n{:?}\n{:?}",
                typed_ast.runtime_type_tests,
                typed_ast.runtime_class_fields,
                typed_ast.runtime_class_contexts,
                typed_ast.runtime_field_guards
            )
        })
        .collect();
    assert!(
        tables.iter().all(|table| *table == tables[0]),
        "{tables:#?}"
    );
}

#[test]
fn many_classes_and_members_lower_in_linear_time() {
    // Many classes, each with many members, each read and called: each
    // member is looked up once per use, by its declaration.
    let mut source = String::new();
    for class in 0..200 {
        let _ = writeln!(source, "class C{class} {{");
        for member in 0..20 {
            let _ = write!(
                source,
                "  f{member}: number = {member};\n  m{member}(): number {{\n    return this.f{member};\n  }}\n"
            );
        }
        source.push_str("}\n");
    }
    source.push_str("function main(): number {\n  let n = 0;\n");
    for class in 0..200 {
        let _ = write!(
            source,
            "  const c{class} = new C{class}();\n  n += c{class}.m3() + c{class}.f7;\n"
        );
    }
    source.push_str("  return n;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert_eq!(typed_ast.types.len(), 200);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn types_in_a_refused_class_are_refused_in_linear_time() {
    // A refused class whose method declares types in deeply nested blocks:
    // each type is placed by its range once, whatever its depth.
    let depth = 400;
    let mut body = String::new();
    for level in 0..depth {
        let _ = write!(body, "{{ type T{level} = number; ");
    }
    for _ in 0..depth {
        body.push('}');
    }
    let source = format!(
        "class C<U> {{\n  m(): void {{ {body} }}\n}}\nfunction main(): number {{ return 0; }}\n"
    );
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(typed_ast.types.is_empty());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_this_of_a_member_is_the_instance_and_one_elsewhere_is_refused() {
    // An arrow function in a method reads the method's `this`; a function
    // expression's own `this` is O-60's refusal.
    let typed_ast = lowered(
        "class C {\n  n: number = 1;\n  f(): () => number {\n    return () => this.n;\n  }\n}\nfunction main(): number {\n  return new C().f()();\n}\n",
    );
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::This) && e.ty == instance("C"))
    );
    let found = located(
        "class C {\n  n: number = 1;\n  f(): () => number {\n    return function (this: C): number { return this.n; };\n  }\n}\nfunction main(): number { return 0; }\n",
    );
    assert_eq!(
        found.first().map(|(_, message)| message.as_str()),
        Some(not_lowered("a `this` parameter").as_str()),
        "{found:#?}"
    );
}

/// The fewest terms of `1 + 1 + …` in the place `place` (its `EXPR`) of a
/// program at which the lowering reports the tree's height limit; each
/// count below it lowers.
fn height_threshold(place: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_010..1_030 {
        let expression = vec!["1"; count].join(" + ");
        let source = format!(
            "{}\nfunction main(): number {{ return 0; }}\n",
            place.replace("EXPR", &expression)
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        if messages.iter().any(|message| message.contains(height)) {
            first.get_or_insert(count);
        } else {
            assert!(messages.is_empty(), "{count}: {messages:?}");
            assert!(first.is_none(), "{count} lowers after {first:?} did not");
        }
    }
    first.expect("a count that meets the limit")
}

#[test]
fn each_class_position_counts_to_the_trees_height_as_a_functions_does() {
    // A field's and a static's initializer as a global's; a method's and an
    // accessor's body as a function's; the constructor's as a function's
    // write of a field.
    let global = height_threshold("const v: number = EXPR;");
    assert_eq!(
        height_threshold("class C {\n  v: number = EXPR;\n}"),
        global
    );
    assert_eq!(
        height_threshold("class C {\n  static v: number = EXPR;\n}"),
        global
    );
    let function = height_threshold("function f(): number {\n  return EXPR;\n}");
    assert_eq!(
        height_threshold("class C {\n  m(): number {\n    return EXPR;\n  }\n}"),
        function
    );
    assert_eq!(
        height_threshold("class C {\n  get g(): number {\n    return EXPR;\n  }\n}"),
        function
    );
    assert_eq!(
        height_threshold("class C {\n  static m(): number {\n    return EXPR;\n  }\n}"),
        function
    );
    let write = height_threshold("function f(o: { v: number }): void {\n  o.v = EXPR;\n}");
    assert_eq!(
        height_threshold("class C {\n  v: number;\n  constructor() {\n    this.v = EXPR;\n  }\n}"),
        write
    );
}

#[test]
fn a_declare_member_is_the_gates_error_alone() {
    let found =
        located("class C {\n  declare x: number;\n}\nfunction main(): number { return 0; }\n");
    assert_eq!(
        found,
        [(
            "declare".to_string(),
            "`declare` is not allowed in a script".to_string()
        )]
    );
}

#[test]
fn a_member_by_a_literal_key_is_read_written_and_called_as_by_its_name() {
    let typed_ast = lowered(
        "class E {\n  x: number = 1;\n  get g(): number {\n    return this.x;\n  }\n  m(): number {\n    return this[\"x\"];\n  }\n  static s: number = 4;\n}\nfunction main(): number {\n  const e = new E();\n  e[\"x\"] = 5;\n  const k = \"g\";\n  return e[\"x\"] + e[k] + e[\"m\"]() + E[\"s\"];\n}\n",
    );
    let kinds = exprs(&typed_ast);
    let fields: Vec<&str> = kinds
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fields.iter().filter(|name| **name == "x").count(),
        3,
        "{fields:?}"
    );
    assert!(fields.contains(&"g"));
    assert!(kinds.iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { member: Member::Named(name), .. } if name.name == "m")));
    let s = mangle::static_member(&main_of("E"), "s");
    assert!(
        kinds
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == s))
    );
}

#[test]
fn a_parameter_property_is_read_and_written_by_its_parameters_name() {
    // The body's and a later default's references are the parameter's
    // (the checker's constructor local), not the property's.
    let typed_ast = lowered(
        "class W {\n  sum: number;\n  constructor(public a: number, public b: number = a * 2) {\n    a = a + 1;\n    this.sum = a + b;\n  }\n}\nfunction main(): number {\n  return new W(3).sum;\n}\n",
    );
    let reads = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "a"))
        .count();
    assert!(reads >= 3, "{reads}");
}

#[test]
fn one_class_of_many_members_lowers_in_linear_time() {
    // Each member's name is looked up once among those before it.
    let mut source = String::from("class C {\n");
    for member in 0..20_000 {
        let _ = writeln!(source, "  f{member}: number = {member};");
    }
    source.push_str("}\nfunction main(): number {\n  return new C().f7;\n}\n");
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_class_that_names_a_refused_class_is_refused_with_no_error_of_its_own() {
    // `A` names `B` (refused, generic) and `B` names `A`: one component,
    // built in the order of the source, `A` before `B`'s refusal.
    let source = "class A {\n  b: B<number> | null = null;\n  n: number = 1;\n}\nclass B<T> {\n  a: A | null = null;\n  v: T | null = null;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = at_texts(source, &diagnostics);
    assert_eq!(
        found,
        [("T".to_string(), not_lowered("the generic class `B`"))]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

// ----------------------------------------------------------------------
// Inheritance (INT-063, D-419)
// ----------------------------------------------------------------------

#[test]
fn a_subclass_names_its_base_calls_super_and_inherits_its_constructor() {
    let source = "class B {\n  x: number;\n  constructor(x: number = 1, public s?: string) {\n    this.x = x;\n  }\n  m(k: number): number {\n    return this.x + k;\n  }\n}\nclass D extends B {\n  y = 2;\n  constructor(n: number) {\n    super(n);\n  }\n  m(k: number): number {\n    return super.m(k) * this.y;\n  }\n}\nclass E extends B {}\nclass F extends E {}\nfunction main(): number {\n  return new D(1).m(2) + new E().x + new F(3, \"s\").x;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(class(&typed_ast, "D").parent(), Some(&main_of("B")));
    assert!(class(&typed_ast, "D").inherited_ctor_params.is_empty());
    // `E` takes `B`'s parameters, and `F` takes them from `E`: an
    // omittable one holds `undefined` too, as an own parameter does.
    for name in ["E", "F"] {
        let inherited = &class(&typed_ast, name).inherited_ctor_params;
        let names: Vec<&str> = inherited
            .iter()
            .map(|param| param.name.name.as_str())
            .collect();
        assert_eq!(names, ["x", "s"], "{name}");
        assert!(inherited.iter().all(|param| param.optional));
        assert_eq!(
            inherited[0].ty,
            Type::Union(vec![Type::Number, Type::Undefined])
        );
        assert!(class(&typed_ast, name).constructor.is_none());
    }
    // `super(n)` and `super.m(k)`, of `B`.
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::SuperCtorCall { parent, args } if *parent == main_of("B") && args.len() == 2)
        && e.ty == Type::Void));
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::SuperMethodCall { owner, name, args } if *owner == main_of("B")
            && name.name == "m" && args.len() == 1)));
}

#[test]
fn a_static_through_a_subclass_is_the_bases_read_at_the_subclass() {
    let source = "class B {\n  static n: number = 1;\n  static make(): number {\n    return 2;\n  }\n}\nclass D extends B {}\nclass E extends D {}\nfunction main(): number {\n  return D.n + E.make() + B.n + (E.n);\n}\n";
    let typed_ast = lowered(source);
    let n = submilli_front_end::mangle::static_member(&main_of("B"), "n");
    let make = submilli_front_end::mangle::static_member(&main_of("B"), "make");
    let mut found: Vec<(String, String)> = typed_ast
        .inherited_static_receivers
        .iter()
        .map(|(id, subclass)| {
            let read = match &expr(&typed_ast, *id).kind {
                TypedExprKind::GlobalRef { mangled, .. } | TypedExprKind::Call { mangled, .. } => {
                    mangled.to_string()
                }
                other => panic!("{other:?}"),
            };
            (read, subclass.to_string())
        })
        .collect();
    found.sort();
    let mut expected = vec![
        (n.to_string(), main_of("D").to_string()),
        (make.to_string(), main_of("E").to_string()),
        (n.to_string(), main_of("E").to_string()),
    ];
    expected.sort();
    // `B.n`, read through `B` itself, is no entry.
    assert_eq!(found, expected);
}

#[test]
fn a_static_of_a_global_class_through_a_subclass_of_the_script_is_read_up_the_global_chain() {
    // `isError` is `Error`'s: through a subclass of `Error`, of
    // `TypeError` (which extends `Error`), and of a subclass of that.
    for (source, subclass) in [
        (
            "class E extends Error {}\nfunction main(): number {\n  return E.isError(new E(\"x\")) ? 1 : 0;\n}\n",
            "E",
        ),
        (
            "class F extends TypeError {}\nfunction main(): number {\n  return F.isError(1) ? 1 : 0;\n}\n",
            "F",
        ),
        (
            "class F extends TypeError {}\nclass G extends F {}\nfunction main(): number {\n  return G.isError(1) ? 1 : 0;\n}\n",
            "G",
        ),
    ] {
        let typed_ast = lowered(source);
        let subclasses: Vec<String> = typed_ast
            .inherited_static_receivers
            .values()
            .map(ToString::to_string)
            .collect();
        assert_eq!(subclasses, [main_of(subclass).to_string()], "{source}");
    }
    // A class of the global scope that extends another, read with no
    // class of the script: the class read as a value (row
    // `class-values`), as before inheritance.
    for (source, class) in [
        (
            "function main(): number {\n  return RangeError.isError(1) ? 1 : 0;\n}\n",
            "RangeError",
        ),
        (
            "function main(): number {\n  return TypeError.isError(new Error(\"x\")) ? 1 : 0;\n}\n",
            "TypeError",
        ),
    ] {
        assert_eq!(
            located(source),
            [(
                class.to_string(),
                not_lowered(&format!("the class `{class}` read as a value"))
            )],
            "{source}"
        );
    }
}

#[test]
fn a_base_that_names_no_class_is_refused() {
    // A call (row `class-values`, EXT-001); its result's type, the
    // class read as a value, is refused on its own too.
    let source = "class B {}\nfunction f(): typeof B {\n  return B;\n}\nclass C extends f() {}\nfunction main(): number { return 0; }";
    let found = located(source);
    assert!(
        found.contains(&(
            "f()".to_string(),
            not_lowered("the base `f()` of the class `C`, which names no class")
        )),
        "{found:#?}"
    );
}

#[test]
fn a_base_in_parentheses_super_methods_through_wrappers_and_a_discarded_super_lower() {
    // `extends (B)`; `(super.m)()` and `super.m!()`, which keep the
    // call's `this`; `super(…)` as a comma's left operand, and as the
    // right one of a comma that is discarded in turn.
    let source = "class B {\n  b = 1;\n  m(): number {\n    return 1;\n  }\n}\nclass D extends (B) {\n  constructor() {\n    super(), console.log(\"after\");\n  }\n  m(): number {\n    return (super.m)() + super.m!() + 10;\n  }\n}\nclass E extends B {\n  constructor() {\n    console.log(\"before\"), (console.log(\"mid\"), super());\n  }\n}\nfunction main(): number {\n  return new D().m() + new D().b + new E().b;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(class(&typed_ast, "D").parent(), Some(&main_of("B")));
    let super_methods = typed_ast
        .expr_ids()
        .unwrap()
        .filter(|id| {
            matches!(
                expr(&typed_ast, *id).kind,
                TypedExprKind::SuperMethodCall { .. }
            )
        })
        .count();
    assert_eq!(super_methods, 2);
}

#[test]
fn a_tuple_spread_into_super_calls_reads_its_elements() {
    let source = "class A {\n  s: number;\n  constructor(a: number, b: number) {\n    this.s = a + b;\n  }\n  m(a: number, b: number): number {\n    return a + b;\n  }\n}\nclass B extends A {\n  constructor(args: [number, number]) {\n    super(...args);\n  }\n  m(a: number, b: number): number {\n    const t: [number, number] = [a, b];\n    return super.m(...t) * 10;\n  }\n}\nfunction main(): number {\n  return new B([2, 3]).s + new B([1, 1]).m(1, 2);\n}\n";
    let typed_ast = lowered(source);
    let calls = typed_ast
        .expr_ids()
        .unwrap()
        .filter(|id| {
            matches!(
                expr(&typed_ast, *id).kind,
                TypedExprKind::SuperCtorCall { .. } | TypedExprKind::SuperMethodCall { .. }
            )
        })
        .count();
    assert_eq!(calls, 2);
}

#[test]
fn an_abstract_method_and_accessor_throw_and_no_field_is_written_for_them() {
    let source = "abstract class A {\n  abstract get n(): number;\n  abstract m(): number;\n  twice(): number {\n    return this.m() * 2 + this.n;\n  }\n}\nclass B extends A {\n  get n(): number {\n    return 1;\n  }\n  m(): number {\n    return this.n;\n  }\n}\nfunction main(): number {\n  return new B().twice();\n}\n";
    let typed_ast = lowered(source);
    let a = class(&typed_ast, "A");
    assert!(a.fields.is_empty(), "{:#?}", a.fields);
    let m = a
        .methods
        .iter()
        .find(|method| method.name.name == "m")
        .unwrap();
    let throws = |body| {
        let TypedStmtKind::Block(body) = &typed_ast.try_stmt(body).unwrap().kind else {
            panic!("a block");
        };
        matches!(
            typed_ast.try_stmt(body[0]).unwrap().kind,
            TypedStmtKind::Throw { .. }
        )
    };
    assert!(throws(m.body));
    let getter = a
        .accessors
        .iter()
        .find_map(|accessor| match accessor {
            TypedClassAccessor::Getter { name, body, .. } if name.name == "n" => Some(*body),
            _ => None,
        })
        .unwrap();
    assert!(throws(getter));
}

#[test]
fn a_member_a_directive_hides_the_pins_error_at_lowers_as_javascript_runs_it() {
    // An `override` of no base's member (TS4112, TS4113) and a base
    // declared after its class (TS2449, row
    // `class-base-before-declaration`), each under a suppression
    // directive.
    for source in [
        "class C {\n  // @ts-ignore\n  override m(): number {\n    return 1;\n  }\n}\nfunction main(): number { return new C().m(); }",
        "class C {\n  // @ts-ignore\n  constructor(override x: number) {}\n}\nfunction main(): number { return 0; }",
        "// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nclass A {\n  a = 1;\n}\nfunction main(): number { return new B().a; }",
        // One that names its subclass back (one component of the build).
        "// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nclass A {\n  a = 1;\n  make(): B {\n    return new B();\n  }\n}\nfunction main(): number { return new A().make().b; }",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    }
}

#[test]
fn an_interface_whose_base_is_a_class_holds_the_classs_members_and_names_no_base() {
    let source = "class P {\n  x = 1;\n  len(): number {\n    return this.x;\n  }\n}\ninterface Q extends P {\n  z: number;\n}\ninterface S extends Error {\n  code: number;\n}\nfunction f(q: Q, s: S): number {\n  return q.x + q.z + q.len() + s.code + s.message.length;\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    for (name, members) in [
        ("Q", vec!["x", "z"]),
        ("S", vec!["cause", "code", "message", "name"]),
    ] {
        let declaration = typed_ast
            .types
            .iter()
            .find_map(|declaration| match declaration {
                submilli_front_end::typed_ast::TypedTypeDecl::Interface(interface)
                    if interface.name.name == name =>
                {
                    Some(interface)
                }
                _ => None,
            })
            .unwrap();
        assert!(declaration.extends.is_empty(), "{name}");
        let mut names: Vec<&str> = declaration
            .property_names
            .iter()
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        assert_eq!(names, members, "{name}");
    }
}

#[test]
fn a_super_or_a_base_the_checker_rejects_is_its_error_alone() {
    // `super` outside a derived class (TS2335, TS2660; I-321), a base
    // declared after its class (TS2449), a derived constructor with no
    // `super(…)` (TS2377), `this` before it (TS17009).
    for source in [
        "class C {\n  x = 1;\n  m(): number {\n    return super.x;\n  }\n}\nfunction f(): number {\n  return super.x;\n}\nfunction main(): number { return 0; }",
        "class C extends B {}\nclass B {\n  x = 1;\n}\nfunction main(): number { return 0; }",
        "class B {}\nclass D extends B {\n  constructor() {\n    const y = 1;\n  }\n}\nfunction main(): number { return 0; }",
        "class B {\n  x = 1;\n}\nclass D extends B {\n  y: number;\n  constructor() {\n    this.y = 2;\n    super();\n  }\n}\nfunction main(): number { return new D().y; }",
        // A cycle of bases (TS2506), and `instanceof` of a name no
        // declaration has (TS2304).
        "class D extends B {\n  y = 2;\n}\nclass B extends D {}\nfunction main(): number { return new D().y; }",
        "class C {\n  x = 1;\n}\nfunction main(): number {\n  const c = new C();\n  return c instanceof Nope ? 1 : 0;\n}",
        // A class that extends itself (TS2506); an abstract class
        // constructed (TS2511), a class that leaves an abstract member
        // unimplemented (TS2515) and an abstract member of a class that
        // is not abstract (TS1244), each refused under a directive.
        "class A extends A {\n  a: number = 1;\n}\nfunction main(): number { return 0; }",
        "abstract class A {\n  x = 1;\n}\nfunction main(): number {\n  const a = new A();\n  return a.x;\n}",
        "abstract class A {\n  abstract m(): number;\n}\nclass C extends A {}\nfunction main(): number { return 0; }",
        "class C {\n  abstract m(): number;\n}\nfunction main(): number { return 0; }",
        // A base declared after its class that names the class back
        // (TS2449), and a cycle of five (TS2506 at each).
        "class B extends A {\n  n: number = 2;\n}\nclass A {\n  b: B | undefined = undefined;\n  x: number = 1;\n}\nfunction main(): number { return 4; }",
        "class K0 extends K1 {}\nclass K1 extends K2 {}\nclass K2 extends K3 {}\nclass K3 extends K4 {}\nclass K4 extends K0 {}\nfunction main(): number { return 1; }",
    ] {
        let found = located(source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_static_through_a_refused_subclass_is_rooted_at_its_refusal() {
    let source = "class B {\n  static s: number = 1;\n  static m(): number {\n    return 2;\n  }\n  x = 3;\n}\nclass D extends B {\n  #p = 1;\n}\nfunction main(): number {\n  return D.s + D.m() + new D().x;\n}";
    assert_eq!(
        located(source),
        [(
            "#p".to_string(),
            not_lowered("the private name `#p` of the class `D`")
        )]
    );
}

#[test]
fn a_long_chain_of_classes_and_its_members_read_at_its_end_lower_in_bounded_time() {
    // Each walk up a chain (a member's owner, a static through a
    // subclass, a member redeclared of another kind, the class tables)
    // is as long as the chain; the pin's checker resolves each class's
    // inherited members too, which bounds the whole compile's cost.
    let count = 300;
    let mut source = String::from(
        "class C0 {\n  f0: number = 0;\n  m0(): number { return this.f0; }\n  static s0: number = 0;\n}\n",
    );
    for index in 1..count {
        let previous = index - 1;
        writeln!(
            source,
            "class C{index} extends C{previous} {{\n  f{index}: number = {index};\n  m{index}(): number {{ return this.f0 + super.m0(); }}\n}}"
        )
        .unwrap();
    }
    let last = count - 1;
    writeln!(
        source,
        "function main(): number {{\n  const c = new C{last}();\n  let acc = 0;"
    )
    .unwrap();
    for _ in 0..count {
        writeln!(source, "  acc += c.f0 + c.m0() + C{last}.s0;").unwrap();
    }
    source.push_str("  return acc;\n}\n");
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let elapsed = started.elapsed();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(typed_ast.inherited_static_receivers.len(), count);
    // Measured at 0.5 s in release (the checker's part the most of it);
    // a lowering of quadratic work over the chain's 300 classes and
    // their members exceeds the bound.
    assert!(elapsed.as_millis() < 5_000, "{elapsed:?}");
}
