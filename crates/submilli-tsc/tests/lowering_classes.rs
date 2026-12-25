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

/// The warning at a `// @ts-ignore`, which hides no error (row
/// `suppression-directives`, O-10, PRF-002).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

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
        TypedExprKind::FieldAccess { receiver, name, .. }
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
const REFUSED: [(&str, &str, &str); 19] = [
    // The operator's decisions (D-430): a base the prelude declares as an
    // interface (CD-025) and a class's index signature (CD-024), rejected
    // for now, EXT-001's. The soundness rows' forms are their rules'
    // errors (`class_rules`). (An abstract property, CD-023, an own
    // property over the prototype's member, CD-022, and `super`'s
    // accessor, CD-021, lower since INT-070: `lowering_class_overrides.rs`.)
    (
        "class R extends Uint8Array {}\nfunction main(): number { return 0; }",
        "Uint8Array",
        "the base `Uint8Array` of the class `R`, which the global scope declares as no class",
    ),
    // (The length form through `super(n)`, I-572.)
    (
        "class A extends Array<number> {\n  constructor(n: number) {\n    super(n);\n  }\n}\nfunction main(): number { return new A(3).length; }",
        "Array<number>",
        "the base `Array<number>` of the class `A`, which the global scope declares as no class",
    ),
    (
        "class C {\n  [k: string]: number;\n}\nfunction main(): number { return 0; }",
        "[k: string]: number;",
        "an index signature of the class `C`",
    ),
    (
        "class C {\n  static accessor s: number;\n}\nfunction main(): number { return 0; }",
        "s",
        "the static auto-accessor `s` of the class `C` of no initializer",
    ),
    (
        "class C {\n  static s?: number = 1;\n}\nfunction main(): number {\n  delete C.s;\n  return 0;\n}",
        "C.s",
        "the `delete` of the static field `C.s`",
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
    // (A decorator is the syntax gate's, row `decorators`: below.)
    // EXT-001: a private name beside a member of its string (CD-028's
    // contract, D-744; private names lower since INT-130), a
    // constructor's `return` of a value (CD-029) and `instanceof` of a
    // function (CD-027 (b)), rejected for now (moved by INT-078). (A
    // member of a union of classes' instances, or of one beside other
    // values, lowers since INT-065: `lowering_class_dispatch.rs`.)
    (
        "class C {\n  #x: number = 1;\n  \"#x\": number = 2;\n}\nfunction main(): number { return 0; }",
        "\"#x\": number = 2;",
        "the private name `#x` beside a member named by its text, of the class `C`",
    ),
    (
        // (Of a value of the class's own type: an object literal is not a
        // `C` in `submilli` mode, row `nominal-classes`, O-30.)
        "class C {\n  x: number = 1;\n  constructor(o?: C) {\n    if (o !== undefined) {\n      return o;\n    }\n  }\n}\nfunction main(): number { return new C().x; }",
        "return o;",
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
    // I-712 (DIA-001): a name holding a lone surrogate reads as its escape.
    (
        "class C {\n  \"\\ud800\"(): number;\n  \"\\ud800\"(x?: number): number {\n    return 1;\n  }\n}\nfunction main(): number { return 0; }",
        "\"\\ud800\"(): number;",
        "the overloads of `\\uD800` of the class `C`",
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

/// The note of a class's method read as a value (D-433).
const UNBOUND_METHOD: &str = "JavaScript reads a method off its object unbound: a call of it runs the method on the receiver the call gives (with none, `this` is `undefined`), which the runtime's typed AST has no form for yet (as the operator's decision on CD-020, owner EXT-001); call the method where it is read, or pass an arrow function that calls it on its object (`(x) => c.m(x)`)";

const INSTANCEOF_VALUE: &str = "Submilli does not take `instanceof` of a value that is no class, such as a function or a constructor held in a variable (the operator's decision on CD-027 (b), owner EXT-001): test the class by its name (`x instanceof C`), or tell the values apart by a field of their own";

#[test]
fn the_rejected_contract_rows_refusals_name_the_operator_s_repair() {
    // CD-024 and CD-025, rejected for now (D-430): owner EXT-001.
    for (source, note) in [
        (
            "class C {\n  [k: string]: number;\n}\nfunction main(): number { return 0; }",
            "Submilli does not take a class's index signature (the operator's decision on CD-024, owner EXT-001): hold the entries in a field, `entries = new Map<string, number>()`, read and written with `get` and `set`",
        ),
        (
            "class R extends Uint8Array {}\nfunction main(): number { return 0; }",
            "Submilli does not take a class that extends a built-in the global scope declares as no class (the operator's decision on CD-025, owner EXT-001): hold a `Uint8Array` in a field and forward the methods the class needs to it",
        ),
        // A class's method read as a value, JavaScript's unbound method (as
        // CD-020 (a), rejected for now: D-433, owner EXT-001).
        (
            "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const f = new C().m;\n  return 0;\n}",
            UNBOUND_METHOD,
        ),
        (
            "class B {\n  m(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  f(): () => number {\n    return super.m;\n  }\n}\nfunction main(): number { return 0; }",
            UNBOUND_METHOD,
        ),
        // CD-029 and CD-027 (b), rejected for now (D-450): owner EXT-001,
        // moved by INT-078.
        (
            "class C {\n  x: number = 1;\n  constructor(o?: C) {\n    if (o !== undefined) {\n      return o;\n    }\n  }\n}\nfunction main(): number { return new C().x; }",
            "Submilli does not take a constructor's `return` of a value, which JavaScript's `new` gives in the place of the instance (the operator's decision on CD-029, owner EXT-001): return nothing from the constructor, and give the value from a static factory method (`static create(): C { … }`)",
        ),
        (
            "function g(): number { return 1; }\nfunction main(): number {\n  const u: unknown = 1;\n  return u instanceof g ? 1 : 0;\n}",
            INSTANCEOF_VALUE,
        ),
        (
            "function f(x: unknown): boolean {\n  const U = Uint8Array;\n  return x instanceof U;\n}\nfunction main(): number { return 0; }",
            INSTANCEOF_VALUE,
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let notes: Vec<&str> = diagnostics
            .iter()
            .flat_map(|diagnostic| diagnostic.notes.iter().map(|(_, note)| note.as_str()))
            .collect();
        assert_eq!(notes, [note], "{source}");
    }
    // A class the global scope names, whose objects the runtime makes, is
    // tested by the class since INT-071 (`lowering_host_classes.rs`): no
    // refusal, no note.
    let (_, diagnostics) = typecheck_to_typed_ast(
        "function f(x: unknown): boolean {\n  return x instanceof Map;\n}\nfunction main(): number { return 0; }",
        FILE,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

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
    // A decorator is the syntax gate's one error (row `decorators`,
    // PRF-001): the lowering's refusal of it is dropped (D-859).
    for source in [
        "function dec(t: unknown, c: unknown): void {}\n@dec\nclass C {\n  x = 1;\n}\nfunction main(): number { return new C().x; }",
        "function dec(t: unknown, c: unknown): void {}\nclass C {\n  @dec\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number { return new C().m(); }",
        "function dec(t: unknown, c: unknown): void {}\nclass C {\n  constructor(@dec public x: number) {}\n}\nfunction main(): number { return new C(1).x; }",
    ] {
        assert_eq!(
            located(source),
            [(
                "@dec".to_string(),
                "Decorators are excluded from this language profile.".to_string()
            )],
            "{source}"
        );
    }
}

#[test]
fn a_member_reached_only_under_a_suppression_directive_is_the_pins_error() {
    // Two members of one name (TS2300, TS2393), a parameter property beside
    // a field of its name (TS2300), a setter's optional parameter (TS1051),
    // a getter's parameter (TS1054), a setter of no parameter, of two or of
    // a rest one (TS1049, TS1053), a static `prototype` (TS2699), a field
    // named `constructor` (TS18006), an accessor named `constructor`
    // (TS1341), `instanceof` of a primitive (TS2358) and a write of a
    // getter's property alone (TS2540), each under a suppression directive,
    // which hides nothing (row `suppression-directives`, O-10): the pin's
    // errors and the directive's warning, which cover the lowering's
    // refusals of the forms. (An `async` constructor and two constructors'
    // bodies, refused for their syntax alone, are
    // `syntax_refused_members_under_a_directive_are_reported_beside_the_pins_error`.)
    for (source, expected) in [
        (
            "class C {\n  // @ts-ignore\n  x = 1;\n  // @ts-ignore\n  x = 2;\n}\nfunction main(): number { return new C().x; }",
            vec![
                "Duplicate identifier 'x'.",
                "Duplicate identifier 'x'.",
                IGNORED,
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  m(): number { return 1; }\n  // @ts-ignore\n  m(): number { return 2; }\n}\nfunction main(): number { return new C().m(); }",
            vec![
                "Duplicate function implementation.",
                "Duplicate function implementation.",
                IGNORED,
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  x = 1;\n  // @ts-ignore\n  constructor(public x: number) {}\n}\nfunction main(): number { return new C(1).x; }",
            vec![
                "Duplicate identifier 'x'.",
                "Duplicate identifier 'x'.",
                IGNORED,
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  set s(v?: number) {}\n}\nfunction main(): number { return 0; }",
            vec![
                "A 'set' accessor cannot have an optional parameter.",
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  get x(a: number) { return a; }\n}\nfunction main(): number { return 0; }",
            vec!["A 'get' accessor cannot have parameters.", IGNORED],
        ),
        (
            "class C {\n  // @ts-ignore\n  set s() {}\n}\nfunction main(): number { return 0; }",
            vec![
                "A 'set' accessor must have exactly one parameter.",
                "Property 's' implicitly has type 'any', because its set accessor lacks a parameter type annotation.",
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  set s(a: number, b: number) {}\n}\nfunction main(): number { return 0; }",
            vec!["A 'set' accessor must have exactly one parameter.", IGNORED],
        ),
        (
            "class C {\n  // @ts-ignore\n  set s(...a: number[]) {}\n}\nfunction main(): number { return 0; }",
            vec!["A 'set' accessor cannot have rest parameter.", IGNORED],
        ),
        (
            "class C {\n  // @ts-ignore\n  static prototype = 1;\n}\nfunction main(): number { return 0; }",
            vec![
                // (The pin relates the initializer to the property's type,
                // the class's instance type: a `number` is no `C` in
                // `submilli` mode, row `nominal-classes`, O-30.)
                "Type 'number' is not assignable to type 'C'.",
                "Static property 'prototype' conflicts with built-in property 'Function.prototype' of constructor function 'C'.",
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  \"constructor\" = 1;\n}\nfunction main(): number { return 0; }",
            vec!["Classes may not have a field named 'constructor'.", IGNORED],
        ),
        (
            "class C {\n  x = 1;\n  // @ts-ignore\n  get constructor(): number { return 1; }\n}\nfunction main(): number { return new C().x; }",
            vec!["Class constructor may not be an accessor.", IGNORED],
        ),
        (
            "class C {\n  x = 1;\n  // @ts-ignore\n  set constructor(v: number) {}\n}\nfunction main(): number { return new C().x; }",
            vec!["Class constructor may not be an accessor.", IGNORED],
        ),
        (
            "class C {\n  x = 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  return 1 instanceof C ? 1 : 0;\n}",
            vec![
                "The left-hand side of an 'instanceof' expression must be of type 'any', an object type or a type parameter.",
                IGNORED,
            ],
        ),
        (
            "class C {\n  get go(): number { return 1; }\n}\nfunction main(): number {\n  const c = new C();\n  // @ts-ignore\n  c.go = 2;\n  return c.go;\n}",
            vec![
                "Cannot assign to 'go' because it is a read-only property.",
                IGNORED,
            ],
        ),
    ] {
        let found: Vec<String> = located(source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        let expected: Vec<String> = expected.iter().map(ToString::to_string).collect();
        assert_eq!(found, expected, "{source}");
    }
}

#[test]
fn syntax_refused_members_under_a_directive_are_reported_beside_the_pins_error() {
    // An `async` constructor (TS1089) and two constructors' bodies (TS2392)
    // under a suppression directive, which hides nothing: the pin's errors,
    // the directive's warnings, and the lowering's refusals of the forms,
    // which are refused for their syntax alone and so reported beside the
    // errors (`covering`).
    for (source, expected) in [
        (
            "class C {\n  // @ts-ignore\n  async constructor() {}\n}\nfunction main(): number { return 0; }",
            vec![
                "'async' modifier cannot appear on a constructor declaration.".to_string(),
                IGNORED.to_string(),
                not_lowered("a `Constructor`"),
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  constructor() {}\n  // @ts-ignore\n  constructor() {}\n}\nfunction main(): number { return 0; }",
            vec![
                "Multiple constructor implementations are not allowed.".to_string(),
                "Multiple constructor implementations are not allowed.".to_string(),
                IGNORED.to_string(),
                IGNORED.to_string(),
                not_lowered("the overloads of the constructor of the class `C`"),
            ],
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
fn an_abstract_member_no_class_implements_and_super_read_are_the_pins_errors_under_a_directive() {
    // An abstract member no class implements, reached (TS2511, TS2515,
    // TS1244), a compound write through `super` of a field (TS2855),
    // `super(…)` in a parameter's default (TS2336), a cycle of bases
    // (TS2506) and a static abstract method (TS1243), each under a
    // suppression directive, which hides nothing (row
    // `suppression-directives`, O-10, D-427): the pin's errors and the
    // directive's warning, which cover the lowering's refusals of the
    // forms (the rule of row `super-call-value` takes only where the pin
    // accepts the call).
    for (source, expected) in [
        (
            "abstract class A {\n  x = 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  const a: A = new A();\n  return a.x;\n}",
            vec!["Cannot create an instance of an abstract class.", IGNORED],
        ),
        (
            "abstract class A {\n  abstract m(): number;\n}\n// @ts-ignore\nclass C extends A {}\nfunction main(): number { return 0; }",
            vec![
                "Non-abstract class 'C' does not implement inherited abstract member m from class 'A'.",
                IGNORED,
            ],
        ),
        (
            "abstract class A {\n  abstract get g(): number;\n  abstract m(): number;\n}\nabstract class M extends A {\n  m(): number {\n    return 1;\n  }\n}\n// @ts-ignore\nclass C extends M {}\nfunction main(): number { return 0; }",
            vec![
                "Non-abstract class 'C' does not implement inherited abstract member g from class 'M'.",
                IGNORED,
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  abstract m(): number;\n}\nfunction main(): number { return 0; }",
            vec![
                "Abstract methods can only appear within an abstract class.",
                IGNORED,
            ],
        ),
        // A field written through `super` is the instance's (INT-066,
        // `lowering_class_members`); one a compound write reads too, read
        // through `super`.
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  f(): number {\n    // @ts-ignore\n    super.x += 3;\n    return this.x;\n  }\n}\nfunction main(): number { return new B().f(); }",
            vec![
                "Class field 'x' defined by the parent class is not accessible in the child class via super.",
                IGNORED,
            ],
        ),
        (
            "class A {\n  constructor(public v: number) {}\n}\nclass B extends A {\n  // @ts-ignore\n  constructor(y = super(3)) {\n    super(1);\n  }\n}\nfunction main(): number { return new B().v; }",
            vec![
                "'super' cannot be referenced in constructor arguments.",
                IGNORED,
            ],
        ),
        (
            "// @ts-ignore\nclass A extends B {\n  a = 1;\n}\n// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nfunction main(): number { return 0; }",
            vec![
                "'A' is referenced directly or indirectly in its own base expression.",
                "Class 'B' used before its declaration.",
                "'B' is referenced directly or indirectly in its own base expression.",
                IGNORED,
                IGNORED,
            ],
        ),
        (
            "// @ts-ignore\nclass A extends A {\n  a = 1;\n}\nfunction main(): number { return 0; }",
            vec![
                "'A' is referenced directly or indirectly in its own base expression.",
                IGNORED,
            ],
        ),
        (
            "// @ts-ignore\nclass K0 extends K1 {}\n// @ts-ignore\nclass K1 extends K2 {}\n// @ts-ignore\nclass K2 extends K0 {}\nclass L extends K1 {}\nfunction main(): number { return 0; }",
            vec![
                "'K0' is referenced directly or indirectly in its own base expression.",
                "Class 'K1' used before its declaration.",
                "'K1' is referenced directly or indirectly in its own base expression.",
                "Class 'K2' used before its declaration.",
                "'K2' is referenced directly or indirectly in its own base expression.",
                IGNORED,
                IGNORED,
                IGNORED,
            ],
        ),
        (
            "abstract class S {\n  // @ts-ignore\n  static abstract f(): number;\n}\nfunction main(): number { return 0; }",
            vec![
                "'static' modifier cannot be used with 'abstract' modifier.",
                IGNORED,
            ],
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
fn a_class_refused_is_the_root_of_its_uses_and_of_the_types_it_declares() {
    // Its `new`, its members, its type and `instanceof` of it add no error.
    let source = "class C<T> {\n  [k: string]: unknown;\n  m(): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n}\nfunction f(c: C<number>): number {\n  const u: unknown = c;\n  return c.m() + (u instanceof C ? 1 : 0);\n}\nfunction main(): number {\n  return f(new C<number>());\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = at_texts(source, &diagnostics);
    assert_eq!(
        found,
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `C`")
        )]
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
fn a_documentation_comment_of_a_member_lowers() {
    // Its `doc` (INT-118, `lowering_docs`).
    let source =
        "class C {\n  /** The x. */\n  x = 1;\n}\nfunction main(): number { return new C().x; }";
    assert!(located(source).is_empty());
}

#[test]
fn a_base_classs_member_read_through_a_refused_subclass_is_rooted_at_its_refusal() {
    // `E` and `B` are refused (an index signature, CD-024): the members
    // their bases declare, read through their instances, add no error.
    for (source, at) in [
        (
            "class E extends Error {\n  [k: string]: unknown;\n}\nfunction main(): number {\n  return new E(\"m\").message.length;\n}",
            "[k: string]: unknown;",
        ),
        (
            "class E extends Error {\n  [k: string]: unknown;\n}\nfunction main(): number {\n  try {\n    throw new E(\"m\");\n  } catch (e) {\n    if (e instanceof E) {\n      return e.message.length;\n    }\n  }\n  return 0;\n}",
            "[k: string]: unknown;",
        ),
        (
            "class A {\n  x = 1;\n}\nclass B extends A {\n  [k: string]: unknown;\n}\nfunction main(): number {\n  return new B().x;\n}",
            "[k: string]: unknown;",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}");
    }
}

#[test]
fn a_class_that_implements_a_refused_interface_is_refused_with_no_error_of_its_own() {
    // `I` names `B` (refused, generic), and `A` implements `I`. (In a
    // method's parameter: `A` declares no optional member `I` declares, row
    // `optional-member-width`, O-33, PRF-020.)
    let source = "interface I {\n  x: number;\n  f(b: B<number>): void;\n}\nclass B<T> {\n  [k: string]: unknown;\n  i: I | null = null;\n}\nclass A implements I {\n  x = 1;\n  f(): void {}\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `B`")
        )]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn the_types_of_a_class_refused_through_its_component_are_refused_with_it() {
    // `A` is refused with `B`, which it names, after its build: the alias
    // its method declares is no type of the tree.
    let source = "class A {\n  b: B<number> | null = null;\n  m(): number {\n    type N = { q: number };\n    const n: N = { q: 1 };\n    return n.q;\n  }\n}\nclass B<T> {\n  [k: string]: unknown;\n  a: A | null = null;\n}\nfunction main(): number {\n  return 1;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `B`")
        )]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn the_types_of_a_chain_of_classes_refused_through_their_bodies_are_refused() {
    // `X` is refused (generic); `A`'s method returns `J1`, a type of
    // `X`'s body, so `A` is refused, then `B` by `A`'s `K1`, then `C` by
    // `B`'s `L1`: no type of their bodies stays in the tree.
    let source = "class X<T> {\n  [k: string]: unknown;\n  m() { interface J1 { a: number } const j: J1 = { a: 1 }; return j; }\n}\nclass A {\n  k() { return new X<number>().m(); }\n  n() { interface K1 { a: number } const q: K1 = { a: 1 }; return q; }\n}\nclass B {\n  k() { return new A().n(); }\n  p() { interface L1 { c: number } const l: L1 = { c: 1 }; return l; }\n}\nclass C {\n  k() { return new B().p(); }\n  r() { interface M1 { c: C | null } const l: M1 = { c: null }; return l.c === null ? 1 : 0; }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `X`")
        )]
    );
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
}

#[test]
fn a_chain_of_many_classes_refused_through_their_bodies_is_refused_in_linear_time() {
    // Each class returns a type of the previous one's body: one pass of
    // the work list refuses them all, at a cost linear in the classes.
    let count = 2_000;
    let mut source = String::from(
        "class X0<T> {\n  [k: string]: unknown;\n  n() { interface K0 { a: number } const q: K0 = { a: 1 }; return q; }\n}\n",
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
    let header = "class A {\n  b: B<number> | null = null;\n  n: number = 1;\n  static s: number = 1;\n  m(): number { return 2; }\n}\nclass B<T> {\n  [k: string]: unknown;\n  a: A | null = null;\n}\n";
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
            [(
                "[k: string]: unknown;".to_string(),
                not_lowered("an index signature of the class `B`")
            )],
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
        "class C<U> {{\n  [k: string]: unknown;\n  m(): void {{ {body} }}\n}}\nfunction main(): number {{ return 0; }}\n"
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
    let source = "class A {\n  b: B<number> | null = null;\n  n: number = 1;\n}\nclass B<T> {\n  [k: string]: unknown;\n  a: A | null = null;\n  v: T | null = null;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = at_texts(source, &diagnostics);
    assert_eq!(
        found,
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `B`")
        )]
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
        TypedExprKind::SuperMethodCall { owner, name, args, .. } if *owner == main_of("B")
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
fn an_abstract_method_and_accessor_are_flagged_and_no_field_is_written_for_them() {
    // CD-030 (SUB-2507): `abstract_member`, which defines nothing on the
    // prototype; the body the contract ignores is an empty block. The
    // implementing class's members are not flagged, and a method beside
    // the abstract ones is not.
    let source = "abstract class A {\n  abstract get n(): number;\n  abstract set n(v: number);\n  abstract m(): number;\n  protected abstract p(k: number): string;\n  twice(): number {\n    return this.m() * 2 + this.n;\n  }\n}\nclass B extends A {\n  get n(): number {\n    return 1;\n  }\n  set n(v: number) {}\n  m(): number {\n    return this.n;\n  }\n  protected p(k: number): string {\n    return String(k);\n  }\n}\nfunction main(): number {\n  return new B().twice();\n}\n";
    let typed_ast = lowered(source);
    let a = class(&typed_ast, "A");
    assert!(a.fields.is_empty(), "{:#?}", a.fields);
    let empty = |body| {
        matches!(
            &typed_ast.try_stmt(body).unwrap().kind,
            TypedStmtKind::Block(body) if body.is_empty()
        )
    };
    let flags: Vec<(&str, bool, bool)> = a
        .methods
        .iter()
        .map(|method| {
            (
                method.name.name.as_str(),
                method.abstract_member,
                empty(method.body),
            )
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("m", true, true),
            ("p", true, true),
            ("twice", false, false)
        ]
    );
    let halves: Vec<(bool, bool, bool)> = a
        .accessors
        .iter()
        .map(|accessor| match accessor {
            TypedClassAccessor::Getter { body, .. } => {
                (true, accessor.abstract_member(), empty(*body))
            }
            TypedClassAccessor::Setter { body, .. } => {
                (false, accessor.abstract_member(), empty(*body))
            }
        })
        .collect();
    assert_eq!(halves, [(true, true, true), (false, true, true)]);
    let b = class(&typed_ast, "B");
    assert!(b.methods.iter().all(|method| !method.abstract_member));
    assert!(
        b.accessors
            .iter()
            .all(|accessor| !accessor.abstract_member())
    );
}

#[test]
fn a_member_at_the_pins_error_lowers_as_javascript_runs_it() {
    // An `override` of no base's member (TS4112, TS4113) and a base
    // declared after its class (TS2449, row
    // `class-base-before-declaration`), each under a suppression
    // directive, which hides nothing (row `suppression-directives`): the
    // pin's error and the directive's warning, beside which the program
    // lowers whole (INT-026), with no placeholder.
    let override_of_none = "This member cannot have an 'override' modifier because its containing class 'C' does not extend another class.";
    let before = "Class 'A' used before its declaration.";
    for (source, at, message) in [
        (
            "class C {\n  // @ts-ignore\n  override m(): number {\n    return 1;\n  }\n}\nfunction main(): number { return new C().m(); }",
            "m",
            override_of_none,
        ),
        (
            "class C {\n  // @ts-ignore\n  constructor(override x: number) {}\n}\nfunction main(): number { return 0; }",
            "override x: number",
            override_of_none,
        ),
        (
            "// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nclass A {\n  a = 1;\n}\nfunction main(): number { return new B().a; }",
            "A",
            before,
        ),
        // One that names its subclass back (one component of the build).
        (
            "// @ts-ignore\nclass B extends A {\n  b = 2;\n}\nclass A {\n  a = 1;\n  make(): B {\n    return new B();\n  }\n}\nfunction main(): number { return new A().make().b; }",
            "A",
            before,
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            at_texts(source, &diagnostics),
            [
                (at.to_string(), message.to_string()),
                ("// @ts-ignore".to_string(), IGNORED.to_string()),
            ],
            "{source}"
        );
        assert!(placeholders(&typed_ast).is_empty(), "{source}");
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
    let source = "class B {\n  static s: number = 1;\n  static m(): number {\n    return 2;\n  }\n  x = 3;\n}\nclass D extends B {\n  [k: string]: unknown;\n}\nfunction main(): number {\n  return D.s + D.m() + new D().x;\n}";
    assert_eq!(
        located(source),
        [(
            "[k: string]: unknown;".to_string(),
            not_lowered("an index signature of the class `D`")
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

#[test]
fn an_abstract_methods_destructured_or_defaulted_parameter_lowers() {
    // An abstract method's body is the empty block the contract ignores
    // (CD-030, D-733) after its parameters' prologue, as every function's
    // (it was an internal failure before INT-118's review): a pattern's
    // parameter, a rest's pattern, and a default (the pin's TS2371).
    let source = "abstract class A {\n  abstract m({ a }: { a: number }, [b]: number[], ...[c]: number[]): number;\n}\nclass B extends A {\n  m({ a }: { a: number }, [b]: number[], ...[c]: number[]): number {\n    return a + b + c;\n  }\n}\nfunction main(): number {\n  const x: A = new B();\n  return x.m({ a: 1 }, [2], 3);\n}\n";
    let typed_ast = lowered(source);
    let abstract_method = class(&typed_ast, "A").methods.first().expect("A's method");
    assert!(
        typed_ast
            .parameter_default_prologues
            .contains_key(&abstract_method.body)
    );
    let (_, diagnostics) = typecheck_to_typed_ast(
        "abstract class A {\n  abstract m(a: number = 1): number;\n}\nfunction main(): number {\n  return 0;\n}\n",
        FILE,
    );
    // The pin's error first, and no internal failure: the tree is
    // published. (A refusal of the unchecked default beside it is I-556's.)
    assert!(
        diagnostics[0].message.contains("initializer"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("typed AST is invalid")),
        "{diagnostics:#?}"
    );
}
