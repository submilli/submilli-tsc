//! The run-time checks of class fields (INT-121): the check of a field a
//! subclass redeclares at a narrower type (O-163, `FieldNarrowingCheck`),
//! a class's outer binding (I-425), and the trees of the early accesses
//! whose meaning waits for upstream's back end (I-423, O-165).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    FieldNarrowingCheck, FieldNarrowingTest, TypedClassDecl, TypedExpr, TypedExprKind,
    TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::{ExprId, FileId, MangledName, ObjectField, Type, TypedAst, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower (and the validator accept).
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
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

fn main_of(name: &str) -> MangledName {
    mangle::package_symbol("main", name)
}

/// The check of the field `field` of the class `name`.
fn check_of<'t>(
    typed_ast: &'t TypedAst,
    name: &str,
    field: &str,
) -> Option<&'t FieldNarrowingCheck> {
    class(typed_ast, name)
        .fields
        .iter()
        .find(|candidate| candidate.name.name == field)
        .unwrap_or_else(|| panic!("no field {name}.{field}"))
        .narrowing_check
        .as_deref()
}

/// The check of `N.v` of a class `N` that redeclares `v: <narrow>` over a
/// base `B`'s `v: <wide>`, written through the base. (The value `N`
/// passes to `B`'s constructor is cast to the base's type: an array of the
/// narrower type held at the wider one is row `array-invariance`'s error,
/// O-20, PRF-020.)
fn narrowing_of(wide: &str, narrow: &str, extra: &str) -> Option<FieldNarrowingCheck> {
    let source = format!(
        "{extra}\nclass B {{\n  v: {wide};\n  constructor(v: {wide}) {{\n    this.v = v;\n  }}\n}}\nclass N extends B {{\n  v: {narrow};\n  constructor(v: {narrow}) {{\n    super(v as {wide});\n    this.v = v;\n  }}\n}}\nfunction make(v: {narrow}): number {{\n  const n = new N(v);\n  return n.v === undefined ? 0 : 1;\n}}\nfunction main(): number {{\n  return make === undefined ? 0 : 1;\n}}\n"
    );
    check_of(&lowered(&source), "N", "v").cloned()
}

#[test]
fn a_field_that_narrows_its_base_is_checked_by_presence_where_presence_tells() {
    let check = narrowing_of("string | null", "string", "").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::NonNull);
    assert_eq!(check.declaration, Some(main_of("N")));
    // Only presence tells the values apart: the field's type is the
    // minimal target.
    assert_eq!(check.minimal_test_target, Some(Type::String));
    assert!(
        check.message.starts_with(
            "field `v` holds a value its declaration does not admit: `N.v: string` narrows the inherited `B.v: string | null`"
        ),
        "{}",
        check.message
    );
    // An optional base field: presence tests `null` alone, so the field's
    // shape (upstream's `strip_null`).
    let check = narrowing_of("string | undefined", "string", "").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::String));
}

#[test]
fn a_checks_message_names_a_long_type_at_the_checkers_default_length() {
    // D-822: `submilli` mode prints the types of its diagnostics in full,
    // but a run-time check's message, a text of the TypedAst, keeps the
    // pin's default truncation, as the lowering's refusals do.
    let fields: Vec<String> = (0..30).map(|i| format!("f{i}: string")).collect();
    let object = format!("{{ {} }}", fields.join("; "));
    let check = narrowing_of(&format!("{object} | null"), &object, "").unwrap();
    assert!(check.message.contains("more ..."), "{}", check.message);
    assert!(!check.message.contains("f20: string"), "{}", check.message);
    // A short type is named in full.
    let check = narrowing_of("{ a: string } | null", "{ a: string }", "").unwrap();
    assert!(
        check.message.contains("`N.v: { a: string; }`"),
        "{}",
        check.message
    );
}

#[test]
fn a_field_that_narrows_to_a_shape_is_checked_by_its_shape() {
    let check = narrowing_of("number | string", "number", "").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::Number));
    assert_eq!(check.minimal_test_target, None);
    let check = narrowing_of("\"x\" | \"y\"", "\"y\"", "").unwrap();
    assert!(
        matches!(check.test, FieldNarrowingTest::Shape(_)),
        "{check:?}"
    );
}

#[test]
fn a_field_of_an_interface_is_checked_by_its_shape() {
    // A reference to an interface is tested where a type holds it, with
    // data members, methods or a call signature (upstream's interface
    // test is never reached there).
    for extra in [
        "interface Wide {\n  a: number;\n}",
        "interface Wide {\n  a: number;\n  f(): number;\n}",
        "interface Wide {\n  (x: number): number;\n}",
    ] {
        let check = narrowing_of("Wide | number", "Wide", extra).unwrap();
        assert!(
            matches!(&check.test, FieldNarrowingTest::Shape(Type::InterfaceRef { name, .. }) if name == "Wide"),
            "{extra}: {check:?}"
        );
    }
}

#[test]
fn a_type_a_parameter_names_in_any_part_is_substituted_or_presence_tested() {
    // Each part a type parameter may be named in: substituted where no
    // shape tests it, of presence with no minimal target where only
    // `null` is removed.
    let extra = "interface Box<U> {\n  a: U;\n}\nclass P<U> {\n  constructor(public a: U) {}\n}\ntype Tree<U> = { v: number; kids: Tree<U>[] };";
    for (wide, narrow, substituted) in [
        ("T[] | string", "T[]", true),
        ("[T, number] | string", "[T, number]", true),
        ("T | number | string", "T | number", true),
        ("{ a: T } | number", "{ a: T }", true),
        ("{ [k: string]: T } | number", "{ [k: string]: T }", true),
        ("((x: T) => T) | null", "(x: T) => T", false),
        ("Box<T> | null", "Box<T>", false),
        ("P<T> | null", "P<T>", false),
        // A function's parameter alone, its result alone.
        ("((x: T) => number) | null", "(x: T) => number", false),
        ("(() => T) | null", "() => T", false),
        // An alias's arguments (its back edge), a second index signature.
        ("Tree<T> | null", "Tree<T>", false),
        (
            "{ [k: string]: unknown; [n: number]: T } | null",
            "{ [k: string]: unknown; [n: number]: T }",
            false,
        ),
    ] {
        let source = format!(
            "{extra}\nclass B<T> {{\n  v: {wide};\n  constructor(v: {wide}) {{\n    this.v = v;\n  }}\n}}\nclass N<T> extends B<T> {{\n  v: {narrow};\n  constructor(v: {narrow}) {{\n    super(v);\n    this.v = v;\n  }}\n}}\nfunction main(): number {{\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let check = check_of(&typed_ast, "N", "v").unwrap();
        let expected = if substituted {
            FieldNarrowingTest::Substituted
        } else {
            FieldNarrowingTest::NonNull
        };
        assert_eq!(check.test, expected, "{wide}");
        // (An inherited string beside `T[]` is told apart from it by its
        // representation: the array is the minimal target.)
        let minimal = (narrow == "T[]").then(|| Type::Array(Box::new(Type::TypeVar("T".into()))));
        assert_eq!(check.minimal_test_target, minimal, "{wide}");
    }
}

#[test]
fn a_field_of_a_type_parameter_is_checked_where_it_is_read() {
    // `T` over `T | string`: no shape to test, a parameter to substitute
    // at the read.
    let typed_ast = lowered(
        "class B<T> {\n  v: T | string;\n  constructor(v: T | string) {\n    this.v = v;\n  }\n}\nclass N<T> extends B<T> {\n  v: T;\n  constructor(v: T) {\n    super(v);\n    this.v = v;\n  }\n}\nfunction main(): number {\n  return new N<number>(1).v;\n}\n",
    );
    let check = check_of(&typed_ast, "N", "v").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Substituted);
    assert_eq!(check.minimal_test_target, None);
}

#[test]
fn an_array_told_apart_by_its_representation_has_the_minimal_target() {
    let check = narrowing_of("number[] | string", "number[]", "").unwrap();
    assert_eq!(
        check.minimal_test_target,
        Some(Type::Array(Box::new(Type::Number)))
    );
}

#[test]
fn an_array_not_told_apart_by_its_representation_is_checked_by_its_shape() {
    // An inherited array of other elements, an object, an enum's member
    // or a field of no array: the representation tells nothing, the
    // field's shape is tested.
    for (wide, narrow, extra) in [
        ("number[] | string[]", "number[]", ""),
        ("(number | string)[]", "number[]", ""),
        ("number[] | { a: number }", "number[]", ""),
        ("number[] | E", "number[]", "enum E {\n  A = 1,\n}"),
        ("number | string", "number", ""),
    ] {
        let check = narrowing_of(wide, narrow, extra).unwrap();
        assert_eq!(check.minimal_test_target, None, "{wide}: {check:?}");
        assert!(
            matches!(check.test, FieldNarrowingTest::Shape(_)),
            "{wide}: {check:?}"
        );
    }
    // Inherited primitives of each kind: told apart.
    for wide in [
        "number[] | 5 | \"s\" | 1n | undefined",
        "number[] | number | bigint",
    ] {
        let check = narrowing_of(wide, "number[]", "").unwrap();
        assert_eq!(
            check.minimal_test_target,
            Some(Type::Array(Box::new(Type::Number))),
            "{wide}"
        );
    }
    // Beside `null`, an inherited primitive: told apart.
    let check = narrowing_of("number[] | boolean | null", "number[] | null", "").unwrap();
    assert_eq!(
        check.minimal_test_target,
        Some(Type::union(vec![
            Type::Array(Box::new(Type::Number)),
            Type::Null
        ]))
    );
}

#[test]
fn a_redeclaration_the_base_assigns_to_is_not_checked() {
    // Of one type, or of the base's in other words.
    assert_eq!(narrowing_of("string", "string", ""), None);
    assert_eq!(narrowing_of("\"a\" | \"b\"", "\"b\" | \"a\"", ""), None);
    // A field no class above declares.
    let typed_ast = lowered(
        "class B {\n  w: number = 1;\n}\nclass N extends B {\n  v: string = \"n\";\n}\nfunction main(): number {\n  return new N().v.length;\n}\n",
    );
    assert_eq!(check_of(&typed_ast, "N", "v"), None);
    assert_eq!(check_of(&typed_ast, "B", "w"), None);
    // A base's method of the name (which the pin lets a property
    // override) is no data field: the slot is the subclass's alone.
    let typed_ast = lowered(
        "class A {\n  v(): number | string {\n    return \"a\";\n  }\n}\nclass N extends A {\n  v: () => number = (): number => 1;\n}\nfunction main(): number {\n  return new N().v();\n}\n",
    );
    assert_eq!(check_of(&typed_ast, "N", "v"), None);
}

#[test]
fn a_chain_checks_against_its_topmost_declaration() {
    let typed_ast = lowered(
        "class A {\n  v: string | number | null = null;\n}\nclass B extends A {\n  v: string | null = null;\n}\nclass C extends B {\n  v: string = \"c\";\n}\nfunction main(): number {\n  return new C().v.length;\n}\n",
    );
    let check = check_of(&typed_ast, "C", "v").unwrap();
    assert!(
        check
            .message
            .contains("narrows the inherited `A.v: string | number | null`"),
        "{}",
        check.message
    );
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::String));
    // The middle one narrows `A`'s too, by more than `null`.
    let check = check_of(&typed_ast, "B", "v").unwrap();
    assert_eq!(
        check.test,
        FieldNarrowingTest::Shape(Type::Union(vec![Type::String, Type::Null]))
    );
    // And a parameter property is a data field of the chain.
    let typed_ast = lowered(
        "class A {\n  constructor(public v: string | null) {}\n}\nclass B extends A {\n  v: string = \"b\";\n}\nfunction main(): number {\n  return new B(null).v.length;\n}\n",
    );
    let check = check_of(&typed_ast, "B", "v").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::NonNull);
    // (Its owner is the constructor's class.)
    assert!(
        check.message.contains("the inherited `A.v: string | null`"),
        "{}",
        check.message
    );
}

#[test]
fn a_generic_base_is_seen_at_the_subclass_s_instance() {
    let typed_ast = lowered(
        "class Box<T> {\n  item: T | null = null;\n}\nclass Text extends Box<string> {\n  item: string = \"t\";\n}\nclass Held<T> extends Box<T> {\n  constructor(public item: T) {\n    super();\n  }\n}\nclass Same extends Box<string> {\n  item: string | null = null;\n}\nfunction main(): number {\n  return new Text().item.length + (new Held<number>(1).item ?? 0) + (new Same().item ?? \"\").length;\n}\n",
    );
    // `Box<string>`'s `string | null` over `string`: presence.
    assert_eq!(
        check_of(&typed_ast, "Text", "item").unwrap().test,
        FieldNarrowingTest::NonNull
    );
    // `T | null` over `T`: presence, of a type a parameter names (no
    // minimal target).
    let held = check_of(&typed_ast, "Held", "item").unwrap();
    assert_eq!(held.test, FieldNarrowingTest::NonNull);
    assert_eq!(held.minimal_test_target, None);
    // One of the instance's type: none.
    assert_eq!(check_of(&typed_ast, "Same", "item"), None);
}

/// The targets of the guards the tree holds for the instances of the
/// class `name`: each one's field, the class its check names and the type
/// it tests.
fn guard_targets(typed_ast: &TypedAst, name: &str) -> Vec<(MangledName, Type)> {
    let key = Type::ClassRef {
        mangled: main_of(name),
        package: submilli_front_end::Package::user(),
        name: name.to_string(),
        args: Vec::new(),
    };
    typed_ast
        .runtime_field_guards
        .get(&key)
        .unwrap_or_else(|| panic!("no guards of {name}"))
        .iter()
        .filter_map(|guard| {
            let declaration = guard.check.declaration.clone()?;
            Some((declaration, guard.target.clone()))
        })
        .collect()
}

/// `T | null` as the tree writes it, for a class `T` of the program.
fn user_class_or_null(name: &str) -> Type {
    Type::Union(vec![
        Type::Null,
        Type::ClassRef {
            mangled: main_of(name),
            package: submilli_front_end::Package::user(),
            name: name.to_string(),
            args: Vec::new(),
        },
    ])
}

#[test]
fn an_ancestor_s_guard_tests_the_type_it_declares_the_field_at() {
    // A field redeclared at a narrower type down a chain: the instance's
    // member is the lowest declaration's, so each ancestor's guard tests
    // the type that ancestor declares (upstream's
    // `record_runtime_class_fields`; INT-009, parity `964`).
    let typed_ast = lowered(
        "class Animal {}\nclass Dog extends Animal {\n  bark(): void {}\n}\nclass Root {\n  value: unknown = null;\n}\nclass Middle extends Root {\n  value: Animal | null = null;\n}\nclass Child extends Middle {\n  value: Dog | null = null;\n}\nfunction main(): boolean {\n  return new Child().value === null;\n}\n",
    );
    let targets = guard_targets(&typed_ast, "Child");
    assert!(
        targets.contains(&(main_of("Child"), user_class_or_null("Dog"))),
        "{targets:#?}"
    );
    assert!(
        targets.contains(&(main_of("Middle"), user_class_or_null("Animal"))),
        "{targets:#?}"
    );
    // A generic ancestor's field no class below redeclares is read at the
    // instance, and one a class below redeclares at the chain's bindings:
    // both are `string | null`, never the redeclared `"a" | null`.
    let typed_ast = lowered(
        "class Base {\n  v: unknown = null;\n  w: unknown = null;\n}\nclass Mid<T> extends Base {\n  v: T | null = null;\n  w: T | null = null;\n}\nclass Leaf extends Mid<string> {\n  v: \"a\" | null = null;\n}\nfunction main(): boolean {\n  return new Leaf().v === null && new Leaf().w === null;\n}\n",
    );
    let leaf = typed_ast
        .runtime_field_guards
        .get(&Type::ClassRef {
            mangled: main_of("Leaf"),
            package: submilli_front_end::Package::user(),
            name: "Leaf".to_string(),
            args: Vec::new(),
        })
        .expect("Leaf's guards");
    for field in ["v", "w"] {
        let mid = leaf
            .iter()
            .find(|guard| guard.field == field && guard.check.declaration == Some(main_of("Mid")))
            .unwrap_or_else(|| panic!("Mid's guard of {field}: {leaf:#?}"));
        // The members, in the order each way writes them (the declared
        // union's with the bindings, or the checker's at the instance).
        let Type::Union(members) = &mid.target else {
            panic!("{field}: {:?}", mid.target);
        };
        assert_eq!(members.len(), 2, "{field}: {members:?}");
        assert!(
            [Type::Null, Type::String]
                .iter()
                .all(|member| members.contains(member)),
            "{field}: {members:?}"
        );
    }
}

/// The source of a class `D` whose static initializer calls `readT`, a
/// function outside its body that reads `D.t` (`use`), with `members`
/// besides.
fn outer_source(use_: &str, members: &str) -> String {
    format!(
        "function readT(): number {{\n  {use_}\n}}\nclass D {{\n  v: number = 3;\n  static t: number = 1;\n  static m(): number {{\n    return 2;\n  }}\n  {members}\n}}\nfunction main(): number {{\n  return readT();\n}}\n"
    )
}

fn defined(class: &str) -> MangledName {
    common::marked_static(&main_of(class), "#<defined>")
}

/// The reads of the global of whether the class `class` is defined.
fn guard_reads(typed_ast: &TypedAst, class: &str) -> usize {
    let guard = defined(class);
    exprs(typed_ast)
        .iter()
        .filter(
            |e| matches!(&e.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == guard),
        )
        .count()
}

fn has_guard(typed_ast: &TypedAst, class: &str) -> bool {
    let guard = defined(class);
    typed_ast
        .globals
        .iter()
        .any(|global| global.mangled_name == guard && global.ty == Type::Boolean)
}

#[test]
fn a_use_of_a_class_outside_its_body_reads_its_outer_binding_first() {
    for (use_, reads) in [
        ("return D.t;", 1),
        ("return D.m();", 1),
        ("return new D().v;", 1),
        ("D.t = 2;\n  return 0;", 1),
        ("D.t += 2;\n  return D.t;", 2),
        ("return ({} instanceof D) ? 1 : 0;", 2),
        ("return D.t + D.m();", 2),
        // A pattern's targets and a loop's head (the guard read first).
        ("[D.t] = [5];\n  return 0;", 1),
        ("({ x: D.t } = { x: 6 });\n  return 0;", 1),
        ("let g = 0;\n  [g, D.t] = [3, 5];\n  return g;", 1),
        ("for (D.t of [7]) {}\n  return 0;", 1),
        ("[D.inner.a] = [2];\n  return 0;", 1),
        // Each step to the name JavaScript evaluates first.
        ("D.t++;\n  return 0;", 1),
        ("return ++D.t;", 1),
        ("return D.t-- + 1;", 1),
        ("const h = D.g<number>;\n  return h(1);", 1),
        ("return D.t > 0 ? 1 : 0;", 1),
        ("return typeof D.t === \"number\" ? 1 : 0;", 1),
        ("void D.t;\n  return 0;", 1),
        ("return D.inner!.a;", 1),
        (
            "return (D.t as number) + (D.t satisfies number) + <number>D.t;",
            3,
        ),
        ("return ((D.t));", 1),
        ("return D[\"t\"];", 1),
        ("return D.tag`x`;", 1),
        ("[D.s] = [9];\n  return 0;", 1),
        ("for (D.s of [1]) {}\n  return 0;", 1),
        (
            "const it = new Set<number>([1]);\n  [D.t] = it;\n  return 0;",
            1,
        ),
        ("delete D.inner.b;\n  return 0;", 1),
        // A written name through parentheses, `!` or `satisfies`.
        ("(D.t) = 3;\n  return 0;", 1),
        ("D.t! = 3;\n  return 0;", 1),
        ("(D.t satisfies number) = 3;\n  return 0;", 1),
    ] {
        let typed_ast = lowered(&outer_source(
            use_,
            "static x: number = readT();\n  static inner: { a: number; b?: number } = { a: 1 };\n  static g<T>(x: T): T {\n    return x;\n  }\n  static tag(s: readonly string[]): number {\n    return s.length;\n  }\n  static set s(v: number) {}",
        ));
        assert!(has_guard(&typed_ast, "D"), "{use_}");
        assert_eq!(guard_reads(&typed_ast, "D"), reads, "{use_}");
    }
    // The global is declared after the last static initializer.
    let typed_ast = lowered(&outer_source(
        "return D.t;",
        "static x: number = readT();\n  static { D.t = 4; }",
    ));
    let last = typed_ast.top_level_statements.last().unwrap();
    assert!(matches!(
        &typed_ast.try_stmt(*last).unwrap().kind,
        TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == defined("D")
    ));
}

#[test]
fn a_class_whose_static_initialization_runs_no_code_has_no_outer_binding() {
    for members in [
        "",
        "static x: number = 2;",
        "static x: number[] = [1, -2];",
        "static x = { a: 1, f: (): number => 2, g() { return 3; } };",
        "static x: () => number = (): number => readT();",
        "static x: () => number = function (): number {\n    return readT();\n  };",
        "static x: () => number = readT;",
        "static x = { readT };",
        "static x: bigint = 1n;",
        "static x: string = \"s\";",
        "static x: string = `s`;",
        "static x: boolean = true;",
        "static x: null = null;",
        "static x: number = (1 as number);",
        "static x: number = (((1)));",
        "static x: boolean = false;",
        "static x: number = (1 satisfies number);",
        "static x: number = <number>1;",
        "static x: number = 1!;",
        "static x: bigint = -1n;",
    ] {
        let typed_ast = lowered(&outer_source("return D.t;", members));
        assert!(!has_guard(&typed_ast, "D"), "{members}");
        assert_eq!(guard_reads(&typed_ast, "D"), 0, "{members}");
    }
    // A static block, a call or a spread runs code.
    for members in [
        "static { D.t = 3; }",
        "static x: number = D.m();",
        "static x = { ...{ a: 1 } };",
        "static x: string = `${D.t}`;",
        "static x = { a: readT() };",
        "static x = { [\"a\"]: 1 };",
        // Through a cast, an assertion or parentheses.
        "static x: number = (readT() as number);",
        "static x: number = readT()!;",
        "static x: number = (readT() satisfies number);",
        "static x: number = ((readT()));",
        "static x: number = <number>readT();",
        "static x: number = -readT();",
        "static x: number[] = [readT()];",
    ] {
        let typed_ast = lowered(&outer_source("return D.t;", members));
        assert!(has_guard(&typed_ast, "D"), "{members}");
    }
}

#[test]
fn only_static_initialization_that_runs_code_gives_an_outer_binding() {
    // An instance field's initializer runs where the class is constructed.
    let typed_ast = lowered(&outer_source("return D.t;", "w: number = D.m();"));
    assert!(!has_guard(&typed_ast, "D"));
    // A class used by its name only inside its body and at the top level.
    let typed_ast = lowered(
        "class D {\n  static t: number = 1;\n  static m(): number {\n    return D.t;\n  }\n  static x: number = D.m();\n}\nconst after: number = D.x;\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(!has_guard(&typed_ast, "D"));
    assert_eq!(guard_reads(&typed_ast, "D"), 0);
}

#[test]
fn the_outer_binding_s_name_is_no_static_s() {
    // A static named as the global's mark has a name of its own (`mangle`
    // escapes its `#`, SUB-2639).
    let typed_ast = lowered(&outer_source(
        "return D.t;",
        "static \"#<defined>\": number = 5;\n  static x: number = readT();",
    ));
    let written = mangle::static_member(&main_of("D"), "#<defined>");
    assert_ne!(written, defined("D"));
    assert!(
        typed_ast
            .globals
            .iter()
            .any(|global| global.mangled_name == written && global.ty == Type::Number)
    );
    assert!(has_guard(&typed_ast, "D"));
}

#[test]
fn a_use_that_runs_where_the_top_level_does_reads_no_outer_binding() {
    // Inside the body (the inner binding), at the top level after the
    // class, and a name the class does not own.
    let typed_ast = lowered(
        "class D {\n  static t: number = 1;\n  static m(): number {\n    return D.t;\n  }\n  static x: number = D.m();\n}\nconst after: number = D.t + D.m();\nfunction main(): number {\n  const D = { t: 5 };\n  return D.t + after;\n}\n",
    );
    assert_eq!(guard_reads(&typed_ast, "D"), 0);
    // An instance field's initializer of another class runs where it is
    // constructed (and `main`'s read is one too).
    let typed_ast = lowered(
        "class E {\n  e: number = D.t;\n}\nclass D {\n  static t: number = 1;\n  static x: number = new E().e;\n}\nfunction main(): number {\n  return D.x;\n}\n",
    );
    assert_eq!(guard_reads(&typed_ast, "D"), 2);
    // Another class's static initializer runs where the top level does.
    let typed_ast = lowered(
        "function readT(): number {\n  return D.t;\n}\nclass D {\n  static t: number = 1;\n  static x: number = readT();\n}\nclass E {\n  static e: number = D.t;\n}\nfunction main(): number {\n  return E.e;\n}\n",
    );
    assert_eq!(guard_reads(&typed_ast, "D"), 1);
}

#[test]
fn a_static_written_before_its_initializer_lowers() {
    // I-423: JavaScript's write defines the property (`1` after the
    // initializer), upstream's back end throws at its guard (to file):
    // the tree is the program's.
    lowered(
        "class S {\n  static a: number = S.put();\n  static b: number = 1;\n  static put(): number {\n    S.b = 5;\n    return 0;\n  }\n}\nfunction main(): number {\n  return S.b;\n}\n",
    );
    // Over a base's field: the class's own (the base's stays `40`).
    lowered(
        "class B {\n  static k: number = 40;\n}\nclass D extends B {\n  static e: number = (D.put(), 0);\n  static override k: number = 5;\n  static put(): void {\n    D.k = 3;\n  }\n}\nfunction main(): number {\n  return B.k + D.k;\n}\n",
    );
}

#[test]
fn an_instance_field_read_before_its_initializer_lowers() {
    // O-165: a throw, which upstream's back end gives as the slot's
    // default (to file): the tree is the program's.
    for (ty, value) in [("number", "10"), ("string", "\"s\""), ("P", "new P()")] {
        lowered(&format!(
            "class P {{\n  p: number = 1;\n}}\nclass A {{\n  a: unknown = this.m();\n  m(): unknown {{\n    return 1;\n  }}\n}}\nclass B extends A {{\n  b: {ty} = {value};\n  m(): unknown {{\n    return this.b;\n  }}\n}}\nfunction main(): number {{\n  return new B().a === undefined ? 0 : 1;\n}}\n"
        ));
    }
}

#[test]
fn the_widest_declaration_is_found_past_a_class_that_does_not_redeclare() {
    // `B` declares no `v`: `C` narrows `A`'s.
    let typed_ast = lowered(
        "class A {\n  v: string | null = null;\n}\nclass B extends A {\n  w: number = 1;\n}\nclass C extends B {\n  v: string = \"c\";\n}\nfunction main(): number {\n  return new C().v.length;\n}\n",
    );
    let check = check_of(&typed_ast, "C", "v").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::NonNull);
    assert!(
        check.message.contains("the inherited `A.v: string | null`"),
        "{}",
        check.message
    );
    // A bodyless optional method is a data field of the base.
    let typed_ast = lowered(
        "class A {\n  m?(): number | string;\n}\nclass B extends A {\n  m: () => number = (): number => 1;\n}\nfunction main(): number {\n  return new B().m();\n}\n",
    );
    assert!(check_of(&typed_ast, "B", "m").is_some());
    // A property of a class of the global scope is a data field of the
    // chain too: `Error`'s code may write any string.
    let typed_ast = lowered(
        "class E extends Error {\n  override message: \"fixed\" = \"fixed\";\n}\nfunction main(): number {\n  return new E().message.length;\n}\n",
    );
    let check = check_of(&typed_ast, "E", "message").unwrap();
    assert_eq!(
        check.test,
        FieldNarrowingTest::Shape(Type::StringLiteral("fixed".to_string()))
    );
    assert!(
        check
            .message
            .contains("the inherited `Error.message: string`"),
        "{}",
        check.message
    );
}

#[test]
fn presence_checks_a_type_only_null_is_apart_from() {
    // `null` alone apart from the field's type: presence, the first test.
    let typed_ast = lowered(
        "class B {\n  v: { a: `x${string}` } | null = null;\n  clear(): void {\n    this.v = null;\n  }\n}\nclass N extends B {\n  v: { a: `x${string}` } = { a: \"xy\" };\n}\nfunction main(): number {\n  return new N().v.a.length;\n}\n",
    );
    assert_eq!(
        check_of(&typed_ast, "N", "v").unwrap().test,
        FieldNarrowingTest::NonNull
    );
}

/// ``{ a: `x${string}` }``.
fn template_member() -> Type {
    Type::Object {
        fields: BTreeMap::from([(
            "a".to_string(),
            ObjectField::required(Type::TemplateLiteral {
                parts: vec!["x".to_string(), String::new()],
                substitutions: vec![Type::String],
            }),
        )]),
        index: None,
        more_indexes: Vec::new(),
    }
}

#[test]
fn a_field_that_admits_null_is_tested_by_its_shape() {
    // The field admits `null`: a value the base writes may be one, and its
    // shape tests the rest (I-574, INT-131).
    let typed_ast = lowered(
        "class B {\n  v: { a: `x${string}` } | number | null = 0;\n  clear(): void {\n    this.v = null;\n  }\n}\nclass N extends B {\n  v: { a: `x${string}` } | null = { a: \"xy\" };\n}\nfunction main(): number {\n  const n = new N();\n  n.clear();\n  return String(n.v).length;\n}\n",
    );
    assert_eq!(
        check_of(&typed_ast, "N", "v").unwrap().test,
        FieldNarrowingTest::Shape(Type::union(vec![template_member(), Type::Null]))
    );
}

#[test]
fn an_object_type_is_tested_by_its_members_of_a_template_literal_type() {
    // (I-574, INT-131.)
    let typed_ast = lowered(
        "class B {\n  v: { a: `x${string}` } | number = 0;\n}\nclass N extends B {\n  v: { a: `x${string}` } = { a: \"xy\" };\n}\nfunction main(): number {\n  return typeof new N().v === \"number\" ? 1 : 0;\n}\n",
    );
    assert_eq!(
        check_of(&typed_ast, "N", "v").unwrap().test,
        FieldNarrowingTest::Shape(template_member())
    );
}

#[test]
fn checks_of_a_long_chain_lower_in_bounded_time() {
    // Each class redeclares the field (each walks the classes above it
    // once), the last at a narrower type.
    let count = 300;
    let mut source = String::from("class C0 {\n  v: number | null = null;\n}\n");
    for index in 1..count {
        let ty = if index == count - 1 {
            "number = 1"
        } else {
            "number | null = null"
        };
        write!(
            source,
            "class C{index} extends C{} {{\n  v: {ty};\n  w{index}: number = {index};\n}}\n",
            index - 1
        )
        .unwrap();
    }
    write!(
        source,
        "function main(): number {{\n  return new C{}().w{};\n}}\n",
        count - 1,
        count - 1
    )
    .unwrap();
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let elapsed = started.elapsed();
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.first());
    let last = format!("C{}", count - 1);
    assert!(
        check_of(&typed_ast, &last, "v")
            .unwrap()
            .message
            .contains("`C0.v: number | null`")
    );
    assert_eq!(check_of(&typed_ast, "C1", "v"), None);
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn outer_binding_reads_of_many_uses_lower_in_bounded_time() {
    // A function of many uses of the class's statics, and many classes
    // each with its global.
    let uses = 3000;
    let body = vec!["D.t"; uses].join(", ");
    let source = format!(
        "function readT(): number {{\n  const xs: number[] = [{body}];\n  return xs.length;\n}}\nclass D {{\n  static t: number = 1;\n  static x: number = readT();\n}}\nfunction main(): number {{\n  return D.x;\n}}\n"
    );
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.first());
    assert!(guard_reads(&typed_ast, "D") >= uses);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    let classes = 400;
    let mut source = String::new();
    for index in 0..classes {
        write!(
            source,
            "function f{index}(): number {{\n  return D{index}.t;\n}}\nclass D{index} {{\n  static t: number = 1;\n  static x: number = f{index}();\n}}\n"
        )
        .unwrap();
    }
    source.push_str("function main(): number {\n  return D0.x;\n}\n");
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(diagnostics.is_empty(), "{:?}", diagnostics.first());
    assert!(has_guard(&typed_ast, &format!("D{}", classes - 1)));
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn a_variadic_tuple_field_names_its_type_parameter_as_a_fixed_one_does() {
    // Its variadic element is a type parameter's (upstream's
    // `type_mentions_erased_parameter` walks `all_types`): checked as the
    // tuple of a fixed element of it is (INT-091's behavior review, round
    // 2).
    let check = |narrow: &str| {
        let source = format!(
            "class B<T extends unknown[]> {{\n  v: {narrow} | null;\n  constructor(v: {narrow} | null) {{\n    this.v = v;\n  }}\n}}\nclass N<T extends unknown[]> extends B<T> {{\n  v: {narrow};\n  constructor(v: {narrow}) {{\n    super(v);\n    this.v = v;\n  }}\n}}\nfunction main(): number {{\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        check_of(&typed_ast, "N", "v").unwrap().clone()
    };
    let fixed = check("[string, T]");
    let variadic = check("[string, ...T]");
    assert_eq!(variadic.test, fixed.test);
    assert_eq!(variadic.minimal_test_target, None);
    assert_eq!(fixed.minimal_test_target, None);
}

/// The check of `N.v` of a class `N` (`class N extends B` with the body
/// `body`, made by `new_n`) under an abstract `B` of the members
/// `accessor`.
fn over_accessor(
    above: &str,
    accessor: &str,
    body: &str,
    new_n: &str,
) -> Option<FieldNarrowingCheck> {
    let source = format!(
        "{above}\nabstract class B{extends} {{\n{accessor}\n}}\nclass N extends B {{\n{body}\n}}\nfunction main(): number {{\n  return {new_n}.v === undefined ? 0 : 1;\n}}\n",
        extends = if above.is_empty() { "" } else { " extends A" },
    );
    check_of(&lowered(&source), "N", "v").cloned()
}

#[test]
fn a_field_that_implements_an_abstract_accessor_is_checked_as_over_a_field() {
    // INT-071 (D-736): an abstract accessor defines nothing, so the field
    // is the property's storage, and code that sees the accessor writes
    // what its setter takes.
    const PAIR: &str = "  abstract get v(): string | null;\n  abstract set v(x: string | null);";
    let check = over_accessor("", PAIR, "  v: string = \"n\";", "new N()").unwrap();
    assert_eq!(check.test, FieldNarrowingTest::NonNull);
    assert_eq!(check.declaration, Some(main_of("N")));
    assert!(
        check.message.starts_with(
            "field `v` holds a value its declaration does not admit: `N.v: string` narrows the inherited `B.v: string | null`"
        ),
        "{}",
        check.message
    );
    // A field of the accessor's own type holds whatever is written.
    assert_eq!(
        over_accessor("", PAIR, "  v: string | null = null;", "new N()"),
        None
    );
    // A parameter property is such a field.
    let check = over_accessor(
        "",
        "  abstract get v(): number | string;\n  abstract set v(x: number | string);",
        "  constructor(public v: number) {\n    super();\n  }",
        "new N(1)",
    )
    .unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::Number));
    // The setter's type is what a write gives: a getter of the field's
    // type beside a wider setter is checked, and one beside a setter of
    // the field's type is not.
    let check = over_accessor(
        "",
        "  abstract get v(): number;\n  abstract set v(x: number | string);",
        "  v: number = 1;",
        "new N()",
    )
    .unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::Number));
    assert_eq!(
        over_accessor(
            "",
            "  abstract get v(): number | string;\n  abstract set v(x: number);",
            "  v: number = 1;",
            "new N()",
        ),
        None
    );
    // A getter alone: the property's type (a write through the class is
    // TypeScript's error, and under a directive the field's own).
    let check = over_accessor(
        "",
        "  abstract get v(): number | string;",
        "  v: number = 1;",
        "new N()",
    )
    .unwrap();
    assert_eq!(check.test, FieldNarrowingTest::Shape(Type::Number));
    assert_eq!(
        over_accessor(
            "",
            "  abstract get v(): number;",
            "  v: number = 1;",
            "new N()"
        ),
        None
    );
}

/// The guards the tree holds for the instances of the class `name`: each
/// one's field and the class its check names.
fn guards_of(typed_ast: &TypedAst, name: &str) -> Vec<(String, Option<MangledName>)> {
    let key = Type::ClassRef {
        mangled: main_of(name),
        package: submilli_front_end::Package::user(),
        name: name.to_string(),
        args: Vec::new(),
    };
    typed_ast
        .runtime_field_guards
        .get(&key)
        .unwrap_or_else(|| panic!("no guards of {name}"))
        .iter()
        .map(|guard| (guard.field.clone(), guard.check.declaration.clone()))
        .collect()
}

#[test]
fn an_accessor_s_property_takes_no_check() {
    // An accessor's property is in the class's entry beside its fields and
    // is no storage: a write through the declaration above calls its
    // setter, and the back end has no slot to guard (a guard of one is its
    // internal failure). A concrete accessor that implements an abstract
    // property at a narrower type, and one that implements an abstract
    // accessor (INT-071, D-736): row `writable-member-invariance`'s error
    // (O-21, PRF-020, D-933: O-163 checks a field, no accessor), and no
    // guard in the tree lowered with it (INT-026).
    for source in [
        "abstract class A {\n  abstract v: string | number;\n  put(): void {\n    this.v = 5;\n  }\n}\nclass B extends A {\n  calls: number = 0;\n  get v(): string {\n    return \"g\";\n  }\n  set v(x: string) {\n    this.calls += 1;\n  }\n}\nfunction main(): number {\n  const b = new B();\n  b.put();\n  return b.calls;\n}\n",
        "abstract class A {\n  abstract get v(): string | number;\n  abstract set v(x: string | number);\n  put(): void {\n    this.v = 5;\n  }\n}\nclass B extends A {\n  calls: number = 0;\n  get v(): string {\n    return \"g\";\n  }\n  set v(x: string) {\n    this.calls += 1;\n  }\n}\nfunction main(): number {\n  const b = new B();\n  b.put();\n  return b.calls;\n}\n",
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            ["Class 'B' incorrectly extends base class 'A'."],
            "{source}"
        );
        assert_eq!(guards_of(&typed_ast, "B"), []);
    }
    // An abstract accessor that a class in the middle declares again (at
    // its type: at a narrower one it is row `writable-member-invariance`'s
    // error, O-21, PRF-020): the field below is the storage, checked once,
    // against the topmost declaration; a class below it that declares
    // the field again at a narrower type has its own check too.
    let typed_ast = lowered(
        "abstract class A {\n  abstract get v(): string | number;\n  abstract set v(x: string | number);\n}\nabstract class B extends A {\n  abstract get v(): string | number;\n  abstract set v(x: string | number);\n}\nclass N extends B {\n  v: string = \"n\";\n}\nclass M extends N {\n  v: \"m\" = \"m\";\n}\nfunction main(): number {\n  return new N().v.length + new M().v.length;\n}\n",
    );
    assert_eq!(
        guards_of(&typed_ast, "N"),
        [("v".to_string(), Some(main_of("N")))]
    );
    assert_eq!(
        guards_of(&typed_ast, "M"),
        [
            ("v".to_string(), Some(main_of("M"))),
            ("v".to_string(), Some(main_of("N")))
        ]
    );
    let check = check_of(&typed_ast, "N", "v").unwrap();
    assert!(
        check
            .message
            .contains("narrows the inherited `A.v: string | number`"),
        "{}",
        check.message
    );
    // A field of a class that declares an accessor of another name is
    // checked as before.
    let typed_ast = lowered(
        "class A {\n  v: string | number = 1;\n}\nclass B extends A {\n  v: string = \"b\";\n  get w(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  return new B().w;\n}\n",
    );
    assert_eq!(
        guards_of(&typed_ast, "B"),
        [("v".to_string(), Some(main_of("B")))]
    );
}

#[test]
fn an_optional_field_s_check_brings_its_shapes() {
    // An optional field's check tests the field's read type, the written
    // type with `undefined`, which no other part of the tree need write:
    // the class is used nowhere here, so the check alone brings the
    // shape (I-606: "a field's guard's test has no shape" before). Over a
    // field, over an abstract optional property, and at an object type:
    for (source, class_name, field) in [
        (
            "class A {\n  x?: number | string;\n}\nclass D extends A {\n  x?: number = 1;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "D",
            "x",
        ),
        (
            "abstract class A {\n  abstract x?: number | string;\n}\nclass D extends A {\n  x?: number;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "D",
            "x",
        ),
        (
            "class A {\n  x?: { a: number } | string;\n}\nclass D extends A {\n  x?: { a: number } = { a: 1 };\n}\nfunction main(): number {\n  return 1;\n}\n",
            "D",
            "x",
        ),
        // Over an abstract accessor (D-736; the pin's TS2416, which the
        // suppression directive does not hide), a pair and a getter alone.
        (
            "abstract class A {\n  abstract get x(): number | string;\n  abstract set x(v: number | string);\n}\nclass D extends A {\n  // @ts-ignore\n  x?: number;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "D",
            "x",
        ),
        (
            "abstract class A {\n  abstract get x(): number | string;\n}\nclass D extends A {\n  // @ts-ignore\n  x?: number;\n}\nfunction main(): number {\n  return 1;\n}\n",
            "D",
            "x",
        ),
    ] {
        // The pin's TS2416 and the directive's warning where it stands (a
        // directive hides nothing, row `suppression-directives`): the
        // program lowers with its error, the field's check kept.
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        if source.contains("@ts-ignore") {
            assert_eq!(
                messages,
                [
                    "Property 'x' in type 'D' is not assignable to the same property in base type 'A'.",
                    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                ],
                "{source}"
            );
        } else {
            assert!(messages.is_empty(), "{source}\n{diagnostics:#?}");
        }
        let check = check_of(&typed_ast, class_name, field)
            .unwrap_or_else(|| panic!("a check of {class_name}.{field}: {source}"));
        let FieldNarrowingTest::Shape(tested) = &check.test else {
            panic!("a shape: {check:#?}\n{source}");
        };
        assert!(
            matches!(tested, Type::Union(members) if members.contains(&Type::Undefined)),
            "{tested:?}\n{source}"
        );
    }
    // Without the directive the checker's error stands alone too.
    let (_, diagnostics) = typecheck_to_typed_ast(
        "abstract class A {\n  abstract get x(): number | string;\n  abstract set x(v: number | string);\n}\nclass D extends A {\n  x?: number;\n}\nfunction main(): number {\n  return 1;\n}\n",
        FILE,
    );
    let [error] = diagnostics.as_slice() else {
        panic!("one error: {diagnostics:#?}");
    };
    assert!(
        error.message.starts_with(
            "Property 'x' in type 'D' is not assignable to the same property in base type 'A'."
        ),
        "{}",
        error.message
    );
    // A field that is not optional has a check of its written type, as
    // before, with no `undefined`.
    let typed_ast = lowered(
        "class A {\n  x?: number | string;\n}\nclass D extends A {\n  x: number = 1;\n}\nfunction main(): number {\n  return 1;\n}\n",
    );
    assert_eq!(
        check_of(&typed_ast, "D", "x").map(|check| &check.test),
        Some(&FieldNarrowingTest::Shape(Type::Number))
    );
}

#[test]
fn an_accessor_above_an_abstract_one_is_no_inherited_declaration_of_a_field() {
    // A concrete accessor above the abstract one is no storage of the
    // field's and no declaration the check names: the abstract accessor
    // is the widest, whatever the concrete one takes. (The abstract
    // accessor takes the concrete one's type: at a narrower one it is row
    // `writable-member-invariance`'s error, O-21, PRF-020.)
    const ABOVE: &str = "class A {\n  s: number | string | boolean = 0;\n  get v(): number | string | boolean {\n    return this.s;\n  }\n  set v(x: number | string | boolean) {\n    this.s = x;\n  }\n}";
    const WIDE: &str = "  abstract get v(): number | string | boolean;\n  abstract set v(x: number | string | boolean);";
    let check = over_accessor(ABOVE, WIDE, "  v: number = 1;", "new N()").unwrap();
    assert!(
        check
            .message
            .contains("narrows the inherited `B.v: string | number | boolean`"),
        "{}",
        check.message
    );
    assert_eq!(
        over_accessor(
            ABOVE,
            WIDE,
            "  v: number | string | boolean = 1;",
            "new N()"
        ),
        None
    );
}
