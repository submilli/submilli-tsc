//! Private names and auto-accessors (INT-130, CD-028, D-744 to D-747),
//! through the API: each declaring class's `#private` member flagged in
//! the tree and the entry, each access naming its declaring class, a
//! receiver of another type viewed as that class, the brand check, a
//! private static through a subclass's `this` (JavaScript's `TypeError`),
//! the auto-accessor's storage and halves, the refusals the contract asks
//! for, and an exported class's declaration. The parity crate runs such
//! trees through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/904_*` to `915_*`); these tests hold the tree's form and the
//! guards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use std::fmt::Write;
use submilli_front_end::typed_ast::{
    TypedClassAccessor, TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};

use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst, Visibility};

const FILE: FileId = FileId(6);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of `source`'s diagnostics.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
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

fn class<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t TypedClassDecl {
    typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) if class.name.name == name => Some(class),
            _ => None,
        })
        .unwrap()
}

/// The declaring classes the private reads of the tree name, by name.
fn private_reads(typed_ast: &TypedAst) -> Vec<(String, String)> {
    exprs(typed_ast)
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::FieldAccess {
                name,
                private_name: Some(owner),
                ..
            } => Some((name.name.clone(), owner.as_str().to_string())),
            _ => None,
        })
        .collect()
}

const MEMBERS: &str = "class C {\n  #x = 1;\n  static #s = 2;\n  #m(): number {\n    return this.#x;\n  }\n  #id<T>(v: T): T {\n    return v;\n  }\n  get #g(): number {\n    return this.#x;\n  }\n  set #g(v: number) {\n    this.#x = v;\n  }\n  run(o: C): number {\n    this.#g = 3;\n    this.#x += 1;\n    o.#x++;\n    C.#s = C.#s + 1;\n    return this.#m() + this.#id(1) + this.#g + o.#x;\n  }\n}\nfunction main(): number {\n  return new C().run(new C());\n}\n";

#[test]
fn each_private_member_is_flagged_private_and_named_with_its_hash() {
    let typed_ast = lowered(MEMBERS);
    let c = class(&typed_ast, "C");
    let field = c
        .fields
        .iter()
        .find(|field| field.name.name == "#x")
        .unwrap();
    assert!(field.private_name);
    assert_eq!(field.visibility, Visibility::Private);
    let method = c
        .methods
        .iter()
        .find(|method| method.name.name == "#m")
        .unwrap();
    assert!(method.private_name && method.visibility == Visibility::Private);
    assert!(
        c.methods
            .iter()
            .any(|method| method.name.name == "#id" && method.private_name)
    );
    let halves: Vec<_> = c
        .accessors
        .iter()
        .filter(|accessor| accessor.name().name == "#g")
        .collect();
    assert_eq!(halves.len(), 2);
    assert!(halves.iter().all(|half| half.private_name()));
    let s = &c.static_fields["#s"];
    assert!(s.private_name && s.visibility == Visibility::Private);
    // (No member named by a string is.)
    assert!(
        c.methods
            .iter()
            .filter(|method| method.name.name == "run")
            .all(|method| !method.private_name)
    );
}

#[test]
fn each_access_names_its_declaring_class() {
    let typed_ast = lowered(MEMBERS);
    let reads = private_reads(&typed_ast);
    assert!(!reads.is_empty());
    assert!(
        reads
            .iter()
            .all(|(name, owner)| name.starts_with('#') && owner.ends_with('C'))
    );
    let writes = stmts(&typed_ast)
        .into_iter()
        .filter(|stmt| {
            matches!(
                stmt,
                TypedStmtKind::AssignField {
                    private_name: Some(_),
                    ..
                }
            )
        })
        .count();
    // `this.#x = v`, `this.#g = 3`, `this.#x += 1` (the compound's
    // store); `o.#x++` is a postfix of its own.
    assert!(writes >= 3, "{writes}");
    let calls = exprs(&typed_ast)
        .iter()
        .filter(|expr| {
            matches!(
                expr.kind,
                TypedExprKind::MethodCall {
                    private_name: Some(_),
                    ..
                } | TypedExprKind::GenericMethodCall {
                    private_name: Some(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!(calls, 2);
}

#[test]
fn a_subclass_s_private_name_of_the_same_text_is_another_member() {
    let typed_ast = lowered(
        "class A {\n  #x = 1;\n  readA(o: B): number {\n    return o.#x;\n  }\n}\nclass B extends A {\n  #x = 2;\n  readB(): number {\n    return this.#x;\n  }\n}\nfunction main(): number {\n  const b = new B();\n  return b.readA(b) + b.readB();\n}\n",
    );
    let mut owners: Vec<String> = private_reads(&typed_ast)
        .into_iter()
        .map(|(_, owner)| owner)
        .collect();
    owners.sort();
    assert_eq!(owners.len(), 2);
    assert!(
        owners[0].ends_with('A') && owners[1].ends_with('B'),
        "{owners:?}"
    );
    assert!(
        class(&typed_ast, "B")
            .fields
            .iter()
            .any(|field| field.name.name == "#x")
    );
}

#[test]
fn a_receiver_of_a_union_is_viewed_as_the_declaring_class() {
    let typed_ast = lowered(
        "class A {\n  #x = 1;\n  static read(o: B | C): number {\n    return o.#x;\n  }\n}\nclass B extends A {\n  b = 1;\n}\nclass C extends A {\n  c = 2;\n}\nfunction main(): number {\n  return A.read(new B()) + A.read(new C());\n}\n",
    );
    let all = exprs(&typed_ast);
    let receiver = all
        .iter()
        .find_map(|expr| match &expr.kind {
            TypedExprKind::FieldAccess {
                receiver,
                private_name: Some(_),
                ..
            } => Some(*receiver),
            _ => None,
        })
        .unwrap();
    let receiver = typed_ast.try_expr(receiver).unwrap();
    assert!(
        matches!(&receiver.ty, Type::ClassRef { name, .. } if name.ends_with('A')),
        "{:?}",
        receiver.ty
    );
}

#[test]
fn a_brand_check_tests_the_instance_or_the_class_itself() {
    let typed_ast = lowered(
        "class C {\n  #x = 1;\n  static #s = 1;\n  static has(o: object): boolean {\n    return #x in o;\n  }\n  static isC(o: object): boolean {\n    return #s in o;\n  }\n  static self(): boolean {\n    return #s in this;\n  }\n}\nclass D extends C {}\nfunction main(): number {\n  return (C.has(new D()) ? 1 : 0) + (C.isC(new C()) ? 1 : 0) + (D.self() ? 1 : 0) + (C.self() ? 1 : 0);\n}\n",
    );
    let all = exprs(&typed_ast);
    assert!(
        all.iter()
            .any(|expr| matches!(&expr.kind, TypedExprKind::InstanceOf { .. }))
    );
    // A static's: the class itself, once its field's initializer has run
    // (`static #x; … #x in C` of an earlier initializer is `false`).
    let class =
        submilli_front_end::mangle::package_symbol(submilli_front_end::mangle::USER_PACKAGE, "C");
    let field = all
        .iter()
        .find_map(|expr| match &expr.kind {
            TypedExprKind::Binary {
                op: submilli_front_end::BinOp::And,
                lhs,
                rhs,
            } if matches!(
                &typed_ast.try_expr(*rhs).unwrap().kind,
                TypedExprKind::PrivateStaticDefined { mangled }
                    if mangled == &submilli_front_end::mangle::static_member(&class, "#s")
            ) =>
            {
                Some(*lhs)
            }
            _ => None,
        })
        .expect("the test of the field");
    assert!(matches!(
        &typed_ast.try_expr(field).unwrap().kind,
        TypedExprKind::Binary { op: submilli_front_end::BinOp::Eq, rhs, .. }
            if matches!(&typed_ast.try_expr(*rhs).unwrap().kind, TypedExprKind::ClassValue { class } if class.as_str().ends_with('C'))
    ));
    // `#s in this`: of `C`'s own function whether the field is defined, of
    // its copy for `D` `false`.
    assert_eq!(self_tests(&typed_ast), ["defined", "false"]);
    // A private static method is the class's before any initializer runs.
    let typed_ast = lowered(
        "class C {\n  static #s(): void {}\n  static isC(o: object): boolean {\n    return #s in o;\n  }\n  static self(): boolean {\n    C.#s();\n    return #s in this;\n  }\n}\nclass D extends C {}\nfunction main(): number {\n  return (C.isC(new C()) ? 1 : 0) + (D.self() ? 1 : 0) + (C.self() ? 1 : 0);\n}\n",
    );
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|expr| matches!(expr.kind, TypedExprKind::PrivateStaticDefined { .. }))
    );
    assert_eq!(self_tests(&typed_ast), ["false", "true"]);
}

/// What `#s in this` is in each copy of the function `self`, sorted.
fn self_tests(typed_ast: &TypedAst) -> Vec<&'static str> {
    let all = exprs(typed_ast);
    let mut tests: Vec<&str> = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name.rsplit('.').next() == Some("self"))
        .flat_map(|function| {
            all.iter()
                .filter(|expr| {
                    function.span.start <= expr.span.start && expr.span.end <= function.span.end
                })
                .filter_map(|expr| match expr.kind {
                    TypedExprKind::PrivateStaticDefined { .. } => Some("defined"),
                    TypedExprKind::Boolean(true) => Some("true"),
                    TypedExprKind::Boolean(false) => Some("false"),
                    _ => None,
                })
        })
        .collect();
    // (Each copy's span is the method's, so its tests are met twice.)
    tests.sort_unstable();
    tests.dedup();
    tests
}

/// Whether the tree has a brand check of the private name `name` guarded
/// by a `typeof` test that throws JavaScript's `TypeError`
/// (`private_names`' `guarded_brand_check`).
fn has_guarded_brand_check(source: &str, name: &str) -> bool {
    let typed_ast = lowered(source);
    let all = exprs(&typed_ast);
    let prefix = format!("Cannot use 'in' operator to search for '{name}' in a ");
    all.iter()
        .any(|expr| matches!(&expr.kind, TypedExprKind::TypeofTag { .. }))
        && all.iter().any(
            |expr| matches!(&expr.kind, TypedExprKind::String(text) if text.starts_with(&prefix)),
        )
}

#[test]
fn a_brand_check_of_a_value_that_may_be_primitive_tests_its_tag_first() {
    // An interface a string has the members of, and `object` (which
    // TypeScript lets such an interface holding a primitive be assigned
    // to): each may hold a primitive (D-748 (c)).
    for (source, name) in [
        (
            "class A {\n  #x = 1;\n  static f(o: object): boolean {\n    return #x in o;\n  }\n}\nfunction main(): number {\n  return A.f(new A()) ? 1 : 0;\n}\n",
            "#x",
        ),
        (
            "interface HasLen {\n  length: number;\n}\nclass A {\n  #x = 1;\n  static f(o: HasLen): boolean {\n    return #x in o;\n  }\n}\nfunction main(): number {\n  return A.f([1]) ? 1 : 0;\n}\n",
            "#x",
        ),
    ] {
        assert!(has_guarded_brand_check(source, name), "{source}");
    }
    // `{}` and a type parameter of `{}`, of a private instance's check or
    // a private static's: the operand of a brand check must be an
    // `object`, which an empty object type is not in `submilli` mode (row
    // `empty-object-type`, O-26, D-906).
    for (source, ty) in [
        (
            "class A {\n  #x = 1;\n  static f(o: {}): boolean {\n    return #x in o;\n  }\n}\nfunction main(): number {\n  return A.f(new A()) ? 1 : 0;\n}\n",
            "{}",
        ),
        (
            "class A {\n  #x = 1;\n  static f<T extends {}>(o: T): boolean {\n    return #x in o;\n  }\n}\nfunction main(): number {\n  return A.f(new A()) ? 1 : 0;\n}\n",
            "T",
        ),
        (
            "class A {\n  static #s = 1;\n  static f(o: {}): boolean {\n    return #s in o;\n  }\n}\nfunction main(): number {\n  return A.f({}) ? 1 : 0;\n}\n",
            "{}",
        ),
    ] {
        assert_eq!(
            messages(source),
            [format!("Type '{ty}' is not assignable to type 'object'.")],
            "{source}"
        );
    }
    // A class's instance, a union of classes: no primitive.
    for source in [
        "class A {\n  #x = 1;\n  static f(o: A): boolean {\n    return #x in o;\n  }\n}\nfunction main(): number {\n  return A.f(new A()) ? 1 : 0;\n}\n",
        "class A {\n  #x = 1;\n  static f(o: A | B): boolean {\n    return #x in o;\n  }\n}\nclass B {\n  y = 1;\n}\nfunction main(): number {\n  return A.f(new B()) ? 1 : 0;\n}\n",
    ] {
        assert!(!has_guarded_brand_check(source, "#x"), "{source}");
    }
}

#[test]
fn a_private_static_through_a_subclass_s_this_throws_a_type_error() {
    let typed_ast = lowered(
        "class A {\n  static #s = 1;\n  static read(): number {\n    return this.#s;\n  }\n}\nclass B extends A {}\nfunction main(): number {\n  return A.read() + B.read();\n}\n",
    );
    // `B`'s copy of `read` throws; `A`'s reads the global.
    let strings: Vec<&str> = exprs(&typed_ast)
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::String(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        strings.contains(
            &"Cannot read private member #s from an object whose class did not declare it"
        ),
        "{strings:?}"
    );
    assert!(exprs(&typed_ast).iter().any(|expr| matches!(
        &expr.kind,
        TypedExprKind::GlobalRef { name, .. } if name.name == "A.#s"
    )));
}

#[test]
fn an_auto_accessor_is_a_private_storage_and_two_halves() {
    let typed_ast = lowered(
        "class C {\n  accessor x = 1;\n  accessor #p = \"p\";\n  #x_accessor_storage = 0;\n  read(): string {\n    return this.#p + this.#x_accessor_storage;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  c.x = c.x + 1;\n  return c.x + c.read().length;\n}\n",
    );
    let c = class(&typed_ast, "C");
    let names: Vec<(&str, bool)> = c
        .fields
        .iter()
        .map(|field| (field.name.name.as_str(), field.private_name))
        .collect();
    // In the order of the declarations: each storage where its member is,
    // of a name no private name the class declares has (D-758).
    assert_eq!(
        names,
        [
            ("#x accessor storage", true),
            ("#p accessor storage", true),
            ("#x_accessor_storage", true),
        ]
    );
    let halves: Vec<(&str, bool, bool)> = c
        .accessors
        .iter()
        .map(|accessor| {
            (
                accessor.name().name.as_str(),
                matches!(accessor, TypedClassAccessor::Getter { .. }),
                accessor.private_name(),
            )
        })
        .collect();
    assert_eq!(
        halves,
        [
            ("x", true, false),
            ("x", false, false),
            ("#p", true, true),
            ("#p", false, true),
        ]
    );
    for field in &c.fields {
        assert_eq!(field.visibility, Visibility::Private);
    }
}

#[test]
fn a_static_auto_accessor_s_copy_for_a_subclass_throws() {
    let typed_ast = lowered(
        "class A {\n  static accessor s = 1;\n}\nclass B extends A {}\nfunction main(): number {\n  A.s = A.s + 1;\n  return A.s + B.s;\n}\n",
    );
    let a = class(&typed_ast, "A");
    assert!(a.static_fields["#s accessor storage"].private_name);
    let strings: Vec<&str> = exprs(&typed_ast)
        .iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::String(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(strings.contains(
        &"Cannot read private member #s accessor storage from an object whose class did not declare it"
    ));
    assert!(strings.contains(
        &"Cannot write private member #s accessor storage to an object whose class did not declare it"
    ));
    // `A`'s halves and `B`'s copies of them.
    let halves = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name.ends_with(" s"))
        .count();
    assert_eq!(halves, 4);
}

#[test]
fn what_the_contract_has_no_form_for_is_refused_with_its_construct() {
    let cases = [
        (
            "class C {\n  #x = 1;\n  \"#x\" = 2;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "the private name `#x` beside a member named by its text, of the class `C`",
        ),
        (
            "class C {\n  \"#x\" = 2;\n  #x = 1;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "the private name `#x` beside a member named by its text, of the class `C`",
        ),
        (
            "class C {\n  static accessor s: number;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "the static auto-accessor `s` of the class `C` of no initializer",
        ),
        (
            "class C {\n  static #x = 1;\n  static \"#x\" = 2;\n}\nfunction main(): number {\n  return 0;\n}\n",
            "the private name `#x` beside a member named by its text, of the class `C`",
        ),
        // A checked cast to a generic class whose parameter only a private
        // name (or an auto-accessor) names: the back end's test reads no
        // such field, so the cast is tested in part (D-667, D-748).
        (
            "class Box<T> {\n  #v: T;\n  constructor(v: T) {\n    this.#v = v;\n  }\n  get(): T {\n    return this.#v;\n  }\n}\nfunction main(): number {\n  const u: unknown = new Box<string>(\"s\");\n  return (u as Box<number>).get();\n}\n",
            "a cast to `Box<number>`",
        ),
        (
            "class Box<T> {\n  accessor v: T;\n  constructor(v: T) {\n    this.v = v;\n  }\n}\nfunction main(): number {\n  const u: unknown = new Box<string>(\"s\");\n  return (u as Box<number>).v;\n}\n",
            "a cast to `Box<number>`",
        ),
        // A public getter's property, which the back end's test of the
        // cast reads no more than a private name (D-748 (a)).
        (
            "class G<T> {\n  #v: T;\n  constructor(v: T) {\n    this.#v = v;\n  }\n  get v(): T {\n    return this.#v;\n  }\n}\nfunction main(): number {\n  const u: unknown = new G<string>(\"s\");\n  return (u as G<number>).v;\n}\n",
            "a cast to `G<number>`",
        ),
        // A host class's internal slot (a `Set`'s data) names no type
        // parameter the back end's test of the cast reads (D-748 (a)).
        (
            "class Bag<T> extends Set<T> {}\nfunction main(): string {\n  const u: unknown = new Bag<string>([\"s\"]);\n  const b = u as Bag<number>;\n  return String(b.size);\n}\n",
            "a cast to `Bag<number>`",
        ),
        // A read a brand check narrows, in a static member of a generic
        // class, to the class's declared type, whose parameter no static
        // member has (D-748, I-643).
        (
            "class Box<T> {\n  #v: T;\n  constructor(v: T) {\n    this.#v = v;\n  }\n  static peek(o: object): unknown {\n    return #v in o ? o.#v : \"none\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
            "the type `Box<T>`",
        ),
    ];
    for (source, construct) in cases {
        let found = messages(source);
        let wanted = if construct.starts_with("a cast to") {
            format!("{construct} cannot be checked at run time")
        } else {
            format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
        };
        assert!(found.contains(&wanted), "{source}\n{found:#?}");
    }
    // A cast to a generic class one of whose public fields names its
    // parameter is tested whole; a bare brand check in a generic class's
    // static member lowers.
    lowered(
        "class Box<T> {\n  #v: T;\n  w: T;\n  constructor(v: T) {\n    this.#v = v;\n    this.w = v;\n  }\n  static peek(o: object): string {\n    return #v in o ? \"yes\" : \"no\";\n  }\n}\nfunction main(): number {\n  const u: unknown = new Box<number>(1);\n  return (u as Box<number>).w + Box.peek(u as Box<number>).length;\n}\n",
    );
    // A readonly private field written in its constructor is its own
    // field's write (no lone getter's).
    lowered(
        "class C {\n  readonly #d: number;\n  constructor() {\n    this.#d = 4;\n  }\n  get d(): number {\n    return this.#d;\n  }\n}\nfunction main(): number {\n  return new C().d;\n}\n",
    );
    // A static `#x` beside an instance's `"#x"` is in another table.
    lowered(
        "class C {\n  static #x = 1;\n  \"#x\" = 2;\n  static read(): number {\n    return C.#x;\n  }\n}\nfunction main(): number {\n  return C.read() + new C()[\"#x\"];\n}\n",
    );
}

#[test]
fn what_the_pin_rejects_of_private_names_under_a_directive_is_its_error() {
    // What the pin rejects (a write of a private method or of a getter
    // alone, `#constructor`, an abstract or static abstract private member,
    // a private name both static and of the instance, a brand check of a
    // primitive), under a suppression directive, which hides nothing (row
    // `suppression-directives`, PRF-002): the pin's errors, which cover the
    // refusals of the forms, and the directive's warning.
    let duplicate = "Duplicate identifier '#x'. Static and instance elements cannot share the same private name.";
    let pins_errors: [(&str, &[&str]); 8] = [
        (
            "class C {\n  #m(): number {\n    return 1;\n  }\n  w(): void {\n    // @ts-ignore\n    this.#m = () => 2;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "Cannot assign to private method '#m'. Private methods are not writable.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "class C {\n  get #g(): number {\n    return 1;\n  }\n  w(): void {\n    // @ts-ignore\n    this.#g = 2;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "Cannot assign to '#g' because it is a read-only property.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "class C {\n  // @ts-ignore\n  #constructor(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "'#constructor' is a reserved word.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "abstract class C {\n  // @ts-ignore\n  abstract #x: number;\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "'abstract' modifier cannot be used with a private identifier.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "abstract class C {\n  // @ts-ignore\n  static abstract accessor s: number;\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "'static' modifier cannot be used with 'abstract' modifier.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "class C {\n  #x = 1;\n  // @ts-ignore\n  static #x = 2;\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                duplicate,
                duplicate,
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "class C {\n  static get #x(): number {\n    return 1;\n  }\n  // @ts-ignore\n  set #x(v: number) {}\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                duplicate,
                duplicate,
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
        (
            "class C {\n  #x = 1;\n  static t(): boolean {\n    // @ts-ignore\n    return #x in 1;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
            &[
                "Type 'number' is not assignable to type 'object'.",
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            ],
        ),
    ];
    for (source, expected) in pins_errors {
        assert_eq!(messages(source), expected, "{source}");
    }
}

#[test]
fn a_setter_over_an_auto_accessor_hides_its_getter() {
    // An auto-accessor is a getter and a setter: a subclass's setter alone
    // hides the getter (the operator's O-156), as over a written pair.
    let found = messages(
        "class A {\n  accessor x = 1;\n}\nclass B extends A {\n  override set x(v: number) {}\n}\nfunction main(): number {\n  return new B().x;\n}\n",
    );
    assert!(
        found.contains(
            &"the setter `x` hides the getter `x` of `A`: a read of `x` gives `undefined`"
                .to_string()
        ),
        "{found:#?}"
    );
    // A getter beside it is no hiding.
    lowered(
        "class A {\n  accessor x = 1;\n}\nclass B extends A {\n  override get x(): number {\n    return 2;\n  }\n  override set x(v: number) {}\n}\nfunction main(): number {\n  return new B().x;\n}\n",
    );
}

#[test]
fn a_class_of_many_auto_accessors_of_one_name_is_named_in_linear_time() {
    // Each auto-accessor after the first of a name and side is a second
    // declaration (TS2300), refused: it takes no storage name, so `n` of
    // them try no `n²` names.
    let n = 16_000;
    let mut source = String::from("class C {\n");
    for _ in 0..n {
        source.push_str("  accessor a = 1;\n");
    }
    source.push_str("}\nfunction main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let found = messages(&source);
    assert!(!found.is_empty());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_class_of_many_private_names_and_their_uses_lowers_in_linear_time() {
    // Each private name's declaring class is found once per class, an
    // auto-accessor's storage named once per class, a write's getter test
    // read off the checker's symbol, and the validator's clash test is one
    // set per class: `n` members and `n` uses of each kind are no `n²`.
    let n = 2000;
    let mut source = String::from("class C {\n");
    for index in 0..n {
        let _ = write!(
            source,
            "  readonly #r{index} = {index};\n  #f{index} = {index};\n  accessor a{index} = {index};\n"
        );
    }
    // (A method each: one function of them all is too large for the
    // pin's control flow analysis, TS2563.)
    for index in 0..n {
        let _ = write!(
            source,
            "  u{index}(o: object): number {{\n    this.#f{index} = this.#r{index} + this.a{index};\n    return #f{index} in o ? 1 : 0;\n  }}\n"
        );
    }
    source.push_str("}\nfunction main(): number {\n  return new C().u0({});\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert_eq!(class(&typed_ast, "C").fields.len(), 3 * n);
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}
