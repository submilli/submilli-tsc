//! A static method's or accessor's body for each class it runs on
//! (INT-069, D-435), through the API: a member that reads `this` (or passes
//! it on through `super`) of a class with subclasses has a copy in each, a
//! static method of the subclass whose `this` is that class, which a call
//! through the class reaches (by its name, `this`, `super`); a write
//! through `super` of a base's static field is the running class's own
//! property; a static the copy's `this` reaches below the checker's (a
//! redeclaration) is read at the checker's type; a call through a cast of
//! a type identical to the member's is its call (I-340). The parity crate
//! runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/630_*` to `634_*`); these
//! tests hold the tree's form, each guard, the refusals and the bounds.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedClassDecl, TypedExpr, TypedExprKind, TypedTypeDecl};
use submilli_front_end::{ExprId, FileId, MangledName, Type, TypedAst, Visibility, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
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

fn static_of(class: &str, key: &str) -> MangledName {
    mangle::static_member(&main_of(class), key)
}

fn has_function(typed_ast: &TypedAst, mangled: &MangledName) -> bool {
    typed_ast
        .functions
        .iter()
        .any(|function| &function.mangled_name == mangled)
}

fn calls_of(typed_ast: &TypedAst, mangled: &MangledName) -> usize {
    exprs(typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::Call { mangled: m, .. } if m == mangled))
        .count()
}

fn global_reads_of(typed_ast: &TypedAst, mangled: &MangledName) -> usize {
    exprs(typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::GlobalRef { mangled: m, .. } if m == mangled))
        .count()
}

/// Every function of the tree is named once.
fn assert_functions_apart(typed_ast: &TypedAst, source: &str) {
    let mut names: Vec<&MangledName> = typed_ast
        .functions
        .iter()
        .map(|function| &function.mangled_name)
        .collect();
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count, "{source}");
}

const REDECLARED: &str = "class B {\n  static s: number = 1;\n  static k(): number {\n    return 1;\n  }\n  static m(): number {\n    return this.s + this.k();\n  }\n}\nclass D extends B {\n  static s: number = 2;\n  static k(): number {\n    return 3;\n  }\n}\nfunction main(): number { return B.m() * 10 + D.m(); }\n";

#[test]
fn a_static_method_that_reads_this_has_a_copy_in_each_subclass() {
    let typed_ast = lowered(REDECLARED);
    // B's own reads B's static and calls B's method; D's copy, a static
    // method of D, reads D's and calls D's.
    let copy = static_of("D", "m#<copy>");
    assert!(has_function(&typed_ast, &copy));
    assert_eq!(
        class(&typed_ast, "D").static_methods.get("m#<copy>"),
        Some(&Visibility::Public)
    );
    assert_eq!(global_reads_of(&typed_ast, &static_of("B", "s")), 1);
    assert_eq!(global_reads_of(&typed_ast, &static_of("D", "s")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("B", "k")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("D", "k")), 1);
    // `D.m()` calls the copy, D's own static, with no receiver entry;
    // `B.m()` calls B's.
    assert_eq!(calls_of(&typed_ast, &copy), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("B", "m")), 1);
    assert!(typed_ast.inherited_static_receivers.is_empty());
}

#[test]
fn a_static_that_reads_no_this_has_no_copy_and_is_read_at_the_subclass() {
    let typed_ast = lowered(
        "class B {\n  static m(): number {\n    return 1;\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.m(); }\n",
    );
    assert!(class(&typed_ast, "D").static_methods.is_empty());
    let call = exprs(&typed_ast)
        .iter()
        .position(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if *mangled == static_of("B", "m")))
        .unwrap();
    assert_eq!(
        typed_ast
            .inherited_static_receivers
            .get(&ExprId(u32::try_from(call).unwrap())),
        Some(&main_of("D"))
    );
}

#[test]
fn a_class_with_no_subclass_has_its_member_alone() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nfunction main(): number { return B.m(); }\n",
    );
    assert_eq!(
        typed_ast
            .functions
            .iter()
            .filter(|f| f.mangled_name.as_str().contains("#<copy>"))
            .count(),
        0
    );
}

#[test]
fn every_subclass_has_a_copy_and_super_calls_the_running_classs() {
    // A subclass that redeclares the member still runs it through
    // `super.m()`; its own static's `super.m()` calls its copy, and a
    // subclass's copy of that static calls the subclass's.
    let source = "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: number = 2;\n  static m(): number {\n    return super.m() * 10;\n  }\n}\nclass E extends D {\n  static s: number = 3;\n}\nfunction main(): number { return E.m() + D.m(); }\n";
    let typed_ast = lowered(source);
    for (class_name, key) in [
        ("D", "m#<copy>"),
        ("E", "m#<copy>"),
        ("E", "m#<copy>#<copy>"),
    ] {
        assert!(
            has_function(&typed_ast, &static_of(class_name, key)),
            "{class_name} {key}"
        );
    }
    assert_functions_apart(&typed_ast, source);
    // D's `m` calls D's copy of B's; E's copy of D's `m` calls E's copy of
    // B's; `E.m()` calls E's copy of D's.
    let b_in_d = static_of("D", "m#<copy>");
    assert_eq!(calls_of(&typed_ast, &b_in_d), 1);
    assert_eq!(
        calls_of(&typed_ast, &static_of("E", "m#<copy>"))
            + calls_of(&typed_ast, &static_of("E", "m#<copy>#<copy>")),
        2
    );
}

#[test]
fn an_accessors_halves_are_copied_with_their_suffix_last() {
    // The validator knows a setter's call by `#<set>` at its key's end.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static set p(v: number) {\n    this.s = v;\n  }\n}\nclass D extends B {\n  static s: number = 5;\n}\nfunction main(): number {\n  D.p = 7;\n  return D.p + B.p;\n}\n",
    );
    let d = class(&typed_ast, "D");
    assert!(d.static_methods.contains_key("p#<copy>#<get>"));
    assert!(d.static_methods.contains_key("p#<copy>#<set>"));
    assert_eq!(calls_of(&typed_ast, &static_of("D", "p#<copy>#<get>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("D", "p#<copy>#<set>")), 1);
}

#[test]
fn a_half_that_reads_no_this_is_the_bases_half() {
    // Only the getter reads `this`: the setter through D is B's, read at D.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static set p(v: number) {\n    B.s = v;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  D.p = 7;\n  return D.p;\n}\n",
    );
    let d = class(&typed_ast, "D");
    assert!(d.static_methods.contains_key("p#<copy>#<get>"));
    assert!(!d.static_methods.contains_key("p#<copy>#<set>"));
    assert_eq!(calls_of(&typed_ast, &static_of("B", "p#<set>")), 1);
    assert!(
        typed_ast
            .inherited_static_receivers
            .values()
            .all(|subclass| *subclass == main_of("D"))
    );
    assert!(!typed_ast.inherited_static_receivers.is_empty());
}

#[test]
fn a_copys_key_takes_none_another_static_takes() {
    // Statics literally named as a copy's key would be, an own property
    // over a field, and an instance's method `static#m#<copy>`.
    let source = "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n  static get p(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static \"m#<copy>\"(): number {\n    return 2;\n  }\n  static \"p#<copy>#<get>\": number = 3;\n  \"static#m#<copy>#<copy>\"(): number {\n    return 4;\n  }\n  static w(): void {\n    D.s = 9;\n  }\n}\nfunction main(): number {\n  D.w();\n  return D.m() + D[\"m#<copy>\"]() + D.p + D[\"p#<copy>#<get>\"] + new D()[\"static#m#<copy>#<copy>\"]();\n}\n";
    let typed_ast = lowered(source);
    assert_functions_apart(&typed_ast, source);
    let d = class(&typed_ast, "D");
    assert!(
        d.static_methods.contains_key("m#<copy>#<copy>#<copy>"),
        "{:?}",
        d.static_methods
    );
    assert!(
        d.static_methods.contains_key("p#<copy>#<copy>#<get>"),
        "{:?}",
        d.static_methods
    );
}

#[test]
fn a_copy_of_a_method_named_apart_keeps_its_key() {
    // I-335: B's `sm` is `sm#<static>` past an instance's `static#sm`.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static sm(): number {\n    return this.s;\n  }\n  \"static#sm\"(): number {\n    return 2;\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.sm(); }\n",
    );
    assert!(has_function(
        &typed_ast,
        &static_of("D", "sm#<static>#<copy>")
    ));
}

#[test]
fn a_private_static_copy_is_private() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  private static h(): number {\n    return this.s;\n  }\n  static open(): number {\n    return this.h();\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.open(); }\n",
    );
    let d = class(&typed_ast, "D");
    assert_eq!(d.static_methods.get("h#<copy>"), Some(&Visibility::Private));
    assert_eq!(
        d.static_methods.get("open#<copy>"),
        Some(&Visibility::Public)
    );
}

#[test]
fn a_held_static_method_has_no_copy() {
    // One a write names: its field's function runs on the class it is
    // read through; `this` that is one class lowers (D-428), any other is
    // refused (row `class-values`, EXT-001).
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return B.s;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  B.m = (): number => 2;\n  return D.m();\n}\n",
    );
    assert!(class(&typed_ast, "D").static_methods.is_empty());
    assert_eq!(
        messages(
            "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: number = 2;\n}\nfunction main(): number {\n  B.m = (): number => 7;\n  return D.m();\n}\n"
        ),
        [not_lowered("`this` in a static member of the class `B`")]
    );
}

#[test]
fn a_bodyless_static_and_an_instances_method_are_not_copied() {
    let typed_ast = lowered(
        "class B {\n  s: number = 1;\n  static n?(): number;\n  m(): number {\n    return this.s;\n  }\n}\nclass D extends B {}\nfunction main(): number { return new D().m(); }\n",
    );
    assert!(class(&typed_ast, "D").static_methods.is_empty());
}

#[test]
fn a_refused_subclass_has_no_copy() {
    // A subclass refused for its own error (an index signature, CD-024):
    // its refusal is the root of its uses, and no copy is lowered for it.
    let found = messages(
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  [k: string]: unknown;\n}\nfunction main(): number { return B.m(); }\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("index signature"), "{found:?}");
}

#[test]
fn a_copys_refusal_is_reported_once() {
    // `this` as a value: the class read as a value (row `class-values`),
    // in the member's body and in each copy, one error.
    assert_eq!(
        messages(
            "class B {\n  static m(): number {\n    const k = this;\n    return 1;\n  }\n}\nclass D extends B {}\nclass E extends B {}\nfunction main(): number { return D.m(); }\n"
        ),
        [not_lowered("the class `B` read as a value")]
    );
}

#[test]
fn a_write_through_this_gives_each_class_it_runs_on_its_own_property() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static put(v: number): void {\n    this.s = v;\n  }\n}\nclass D extends B {}\nclass E extends D {}\nfunction main(): number {\n  E.put(3);\n  D.put(2);\n  return B.s + D.s + E.s;\n}\n",
    );
    // D's and E's own properties (`static_shadows`), whose setters their
    // copies call; B's own writes B's field.
    assert!(has_function(&typed_ast, &static_of("D", "s#<own>#<set>")));
    assert!(has_function(&typed_ast, &static_of("E", "s#<own>#<set>")));
    assert!(
        !class(&typed_ast, "B")
            .static_methods
            .keys()
            .any(|key| key.contains("<own>"))
    );
}

#[test]
fn super_writes_a_base_static_field_as_the_running_classs_own_property() {
    let source = "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static w(v: number): void {\n    super.s = v;\n  }\n  static bump(): number {\n    super.s += 1;\n    super.s++;\n    ++super.s;\n    super.s ??= 3;\n    return this.s;\n  }\n}\nclass C extends B {}\nclass Own extends A {\n  static s: number = 5;\n  static w(): void {\n    super.s = 6;\n  }\n}\nfunction main(): number {\n  C.w(2);\n  B.w(3);\n  Own.w();\n  return B.bump() + C.bump() + Own.s;\n}\n";
    let typed_ast = lowered(source);
    // B's and C's own properties; Own's own field, its global.
    assert!(has_function(&typed_ast, &static_of("B", "s#<own>#<set>")));
    assert!(has_function(&typed_ast, &static_of("C", "s#<own>#<set>")));
    assert!(
        !class(&typed_ast, "Own")
            .static_methods
            .keys()
            .any(|key| key.contains("<own>"))
    );
    // The reads of `super.s` are A's.
    assert!(global_reads_of(&typed_ast, &static_of("A", "s")) >= 4);
}

#[test]
fn super_reads_and_writes_a_base_static_accessor_on_the_running_class() {
    let typed_ast = lowered(
        "class A {\n  static v: number = 0;\n  static get p(): number {\n    return this.v;\n  }\n  static set p(x: number) {\n    this.v = x;\n  }\n}\nclass B extends A {\n  static r(): number {\n    return super.p;\n  }\n  static w(x: number): void {\n    super.p = x;\n  }\n}\nfunction main(): number {\n  B.w(4);\n  return B.r();\n}\n",
    );
    // B's original runs on B: B's copies of A's getter and setter.
    assert_eq!(calls_of(&typed_ast, &static_of("B", "p#<copy>#<get>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("B", "p#<copy>#<set>")), 1);
}

#[test]
fn super_of_a_static_accessor_of_no_getter_read_is_refused() {
    assert_eq!(
        messages(
            "class A {\n  static set p(x: number) {}\n}\nclass B extends A {\n  static r(): unknown {\n    return super.p;\n  }\n}\nfunction main(): number { return 0; }\n"
        ),
        [not_lowered("the static accessor `A.p` of no getter, read")]
    );
}

#[test]
fn a_super_write_over_a_running_classs_static_of_another_kind_is_refused() {
    // I-352 (INT-025): the running class's own accessor of the name.
    let found = messages(
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static get s(): number {\n    return 2;\n  }\n  static set s(v: number) {}\n  static w(): void {\n    super.s = 3;\n  }\n}\nfunction main(): number {\n  B.w();\n  return 0;\n}\n",
    );
    assert_eq!(
        found,
        [not_lowered(
            "the static field `A.s` written through `super` in a static member run on the class `B`, which has a static `s` of another kind or inherits an accessor of it"
        )]
    );
}

#[test]
fn a_redeclared_static_read_through_a_copy_is_viewed_at_the_checkers_type() {
    let typed_ast = lowered(
        "class U {\n  static v: string | number = \"a\";\n  static t(): string {\n    return this.v.toString();\n  }\n}\nclass N extends U {\n  static v: number = 2;\n}\nfunction main(): string { return N.t(); }\n",
    );
    // N's copy reads N's global, a number, viewed at `string | number`
    // with no check.
    let read = exprs(&typed_ast)
        .iter()
        .position(|e| matches!(&e.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == static_of("N", "v")))
        .unwrap();
    let read = ExprId(u32::try_from(read).unwrap());
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::Cast { value, check: None, target_ty: Type::Union(_) } if *value == read)));
}

#[test]
fn a_redeclared_static_of_one_type_is_read_as_it_is() {
    // A field over a method, an accessor over a field, of one type.
    let typed_ast = lowered(
        "class M {\n  static k(): number {\n    return 1;\n  }\n  static m(): number {\n    return this.k();\n  }\n}\nclass F extends M {\n  static k = (): number => 2;\n}\nclass S {\n  static s: number = 1;\n  static g(): number {\n    return this.s;\n  }\n}\nclass A extends S {\n  static get s(): number {\n    return 5;\n  }\n  static set s(v: number) {}\n}\nfunction main(): number { return F.m() + A.g(); }\n",
    );
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
    );
}

#[test]
fn a_redeclared_method_of_wider_parameters_is_called() {
    lowered(
        "class W {\n  static k(x: string): number {\n    return x.length;\n  }\n  static m(): number {\n    return this.k(\"a\");\n  }\n}\nclass V extends W {\n  static k(x: string | number): number {\n    return 1;\n  }\n}\nfunction main(): number { return V.m(); }\n",
    );
}

#[test]
fn a_redeclared_method_of_narrower_parameters_is_refused() {
    // Method bivariance: row `method-parameter-variance` (O-23, PRF-004);
    // fewer parameters: row `rest-and-overrides` (O-35, PRF-004).
    for (redeclared, construct) in [
        (
            "static k(x: string): number {\n    return x.length;\n  }",
            "the static method `D.k`, whose parameters are narrower than `B.k`'s, called through `this` of a static member run on the class `D`",
        ),
        (
            "static k(): number {\n    return 2;\n  }",
            "the static method `D.k`, which declares fewer parameters than `B.k`, called through `this` of a static member run on the class `D`",
        ),
    ] {
        let source = format!(
            "class B {{\n  static k(x: string | number): number {{\n    return 1;\n  }}\n  static m(): number {{\n    return this.k(5);\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{ return D.m(); }}\n"
        );
        assert_eq!(messages(&source), [not_lowered(construct)], "{source}");
    }
    // An optional parameter past the base's: the call omits it.
    lowered(
        "class B {\n  static k(x: string): number {\n    return x.length;\n  }\n  static m(): number {\n    return this.k(\"ab\");\n  }\n}\nclass D extends B {\n  static k(x: string, y?: number): number {\n    return y ?? 9;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
}

#[test]
fn a_redeclared_field_written_at_a_narrower_type_is_refused_and_at_its_own_written() {
    // Row `field-redeclaration-narrowing` (PRF-008).
    assert_eq!(
        messages(
            "class B {\n  static s: string = \"b\";\n  static put(): void {\n    this.s = \"z\";\n  }\n}\nclass D extends B {\n  static s: \"d\" = \"d\";\n}\nfunction main(): string {\n  D.put();\n  return D.s;\n}\n"
        ),
        [not_lowered(
            "the static `s`, which the class `D` redeclares at a narrower type than `B.s`, written through `this` of a static member run on it"
        )]
    );
    // A setter of a wider parameter takes the value.
    lowered(
        "class B {\n  static s: string = \"b\";\n  static put(): void {\n    this.s = \"z\";\n  }\n}\nclass D extends B {\n  static n: number = 0;\n  static get s(): string {\n    return \"d\";\n  }\n  static set s(v: string | number) {\n    D.n = 1;\n  }\n}\nfunction main(): number {\n  D.put();\n  return D.n;\n}\n",
    );
}

#[test]
fn a_redeclared_function_value_of_another_type_is_refused() {
    // I-352 (INT-025).
    assert_eq!(
        messages(
            "class B {\n  static k: () => string | number = (): string | number => \"x\";\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k = (): number => 2;\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n"
        ),
        [not_lowered(
            "the static `k`, which the class `D` redeclares at another type or of another kind than `B.k`, through `this` of a static member run on it"
        )]
    );
}

#[test]
fn a_call_through_a_cast_of_its_own_type_is_the_members_call() {
    // I-340: on the class it names, a subclass's copy.
    let typed_ast = lowered(
        "class C {\n  static s: number = 2;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends C {}\nfunction main(): number { return (D.m as () => number)() + (<() => number>C.m)(); }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "m#<copy>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("C", "m")), 1);
    // A cast's operand that is no member (`f`), and a cast of another type,
    // are values.
    lowered(
        "function f(): number {\n  return 1;\n}\nfunction main(): number { return (f as () => number)(); }\n",
    );
}

#[test]
fn a_static_initializer_and_block_of_a_subclass_call_its_copy() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: number = 4;\n  static z: number = this.m();\n  static w: number = 0;\n  static {\n    D.w = this.m();\n  }\n}\nfunction main(): number { return D.z + D.w; }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "m#<copy>")), 2);
}

#[test]
fn copies_of_a_long_chain_lower_in_bounded_time() {
    // A chain of classes, each with a static method that reads `this` and
    // a static it redeclares: each class has a copy of each method above
    // it (quadratic in the chain, D-204); each copy's statics are read
    // through one walk up the chain.
    let count = 120;
    let mut source = String::from(
        "class C0 {\n  static s: number = 0;\n  static m0(): number {\n    return this.s;\n  }\n}\n",
    );
    for index in 1..count {
        write!(
            source,
            "class C{index} extends C{} {{\n  static s: number = {index};\n  static m{index}(): number {{\n    return this.s + this.m0();\n  }}\n}}\n",
            index - 1
        )
        .unwrap();
    }
    writeln!(
        source,
        "function main(): number {{ return C{}.m0(); }}",
        count - 1
    )
    .unwrap();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    let copies = typed_ast
        .functions
        .iter()
        .filter(|function| function.mangled_name.as_str().contains("#<copy>"))
        .count();
    assert_eq!(copies, count * (count - 1) / 2);
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn copies_of_a_base_with_many_subclasses_lower_in_bounded_time() {
    let count = 2_000;
    let mut source = String::from(
        "class B {\n  static s: number = 0;\n  static m(): number {\n    return this.s;\n  }\n  static n(): number {\n    return this.m() + this.s;\n  }\n}\n",
    );
    for index in 0..count {
        writeln!(source, "class D{index} extends B {{}}").unwrap();
    }
    source.push_str("function main(): number { return D7.n(); }\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert_eq!(
        typed_ast
            .functions
            .iter()
            .filter(|function| function.mangled_name.as_str().contains("#<copy>"))
            .count(),
        2 * count
    );
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

/// The least nesting count of `program` (from 1,000) whose tree meets the
/// height limit: below it the tree lowers with no diagnostic, at it the
/// limit's error, never an internal failure.
fn height_threshold(program: &dyn Fn(usize) -> String) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_040 {
        let source = program(count);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(
            messages.iter().all(|message| !message.contains("internal")),
            "{count}: {messages:?}"
        );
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
fn a_redeclared_statics_view_is_as_deep_as_a_written_cast() {
    // The view of a redeclared static's read in a copy is a level of its
    // own (`enter`), as a written cast of a static's read is.
    let nested = |count: usize, read: &str| {
        format!(
            "function id(x: string | number): string | number {{\n  return x;\n}}\nclass N {{\n  static v: number = 1;\n}}\nclass B {{\n  static v: string | number = 2;\n  static f(): string | number {{\n    return {}{read}{};\n  }}\n}}\nclass D extends B {{\n  static v: number = 3;\n}}\nfunction main(): number {{\n  D.f();\n  return 0;\n}}\n",
            "id(".repeat(count),
            ")".repeat(count)
        )
    };
    let view = height_threshold(&|count| nested(count, "this.v"));
    let cast = height_threshold(&|count| nested(count, "(N.v as string | number)"));
    assert_eq!(view, cast);
}

#[test]
fn a_copy_writes_a_static_its_class_redeclares_at_its_own_type() {
    // The running class's own field, its global, as `R.s = v` writes it.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static set(v: number): void {\n    this.s = v;\n  }\n}\nclass R extends B {\n  static s: number = 30;\n}\nfunction main(): number {\n  R.set(4);\n  return R.s;\n}\n",
    );
    let writes = |mangled: &MangledName| {
        (0..typed_ast.stmts_len())
            .filter(|index| {
                matches!(
                    &typed_ast
                        .try_stmt(submilli_front_end::StmtId(u32::try_from(*index).unwrap()))
                        .unwrap()
                        .kind,
                    submilli_front_end::typed_ast::TypedStmtKind::AssignGlobal { mangled: m, .. }
                        if m == mangled
                )
            })
            .count()
    };
    // Its initializer's, and the copy's write.
    assert_eq!(writes(&static_of("R", "s")), 2);
    assert!(
        class(&typed_ast, "R")
            .static_methods
            .contains_key("set#<copy>")
    );
}

#[test]
fn a_copy_reads_a_method_its_class_redeclares_of_one_signature_as_its_value() {
    let typed_ast = lowered(
        "class B {\n  static k(): number {\n    return 1;\n  }\n  static m(): number {\n    const f = this.k;\n    return f();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::FunctionRef { mangled, .. } if *mangled == static_of("D", "k"))));
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
    );
}

#[test]
fn a_copy_calls_a_static_of_another_kind_of_one_type() {
    // The checker's static is a field of a function's type, the running
    // class's a method of that type: called as it is.
    let typed_ast = lowered(
        "class B {\n  static k: () => number = (): number => 1;\n  static m(): number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "k")), 1);
    // Written: JavaScript gives the class an own property over its method
    // (I-352, INT-025).
    assert_eq!(
        messages(
            "class B {\n  static k: () => number = (): number => 1;\n  static put(): void {\n    this.k = (): number => 5;\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  D.put();\n  return 0;\n}\n"
        ),
        [not_lowered(
            "the static `k`, which the class `D` redeclares at another type or of another kind than `B.k`, through `this` of a static member run on it"
        )]
    );
}

#[test]
fn a_redeclared_methods_narrower_result_is_viewed_at_the_calls_type() {
    let typed_ast = lowered(
        "class B {\n  static k(): string | number {\n    return \"abcd\";\n  }\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 7;\n  }\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
    );
    let call = exprs(&typed_ast)
        .iter()
        .position(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if *mangled == static_of("D", "k")))
        .unwrap();
    let call = ExprId(u32::try_from(call).unwrap());
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::Cast { value, check: None, target_ty: Type::Union(_) } if *value == call)));
}

#[test]
fn a_redeclared_static_of_a_type_no_upcast_holds_is_refused() {
    // An object type, an array, an interface's instance (I-352, INT-025).
    for (base, redeclared, read) in [
        (
            "{ a: number; b?: string }",
            "{ a: number; b: string }",
            "this.v.a",
        ),
        ("(string | number)[]", "number[]", "this.v.length"),
    ] {
        let source = format!(
            "class B {{\n  static v: {base} = {init};\n  static m(): number {{\n    return {read};\n  }}\n}}\nclass D extends B {{\n  static v: {redeclared} = {sub};\n}}\nfunction main(): number {{ return D.m(); }}\n",
            init = if base.starts_with('{') {
                "{ a: 1 }"
            } else {
                "[1]"
            },
            sub = if base.starts_with('{') {
                "{ a: 2, b: \"x\" }"
            } else {
                "[2]"
            },
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "the static `v`, which the class `D` redeclares at another type or of another kind than `B.v`, through `this` of a static member run on it"
            )],
            "{source}"
        );
    }
}

#[test]
fn a_redeclaration_typescript_does_not_assign_is_its_errors() {
    // TS2417 at the class: rooted at it, no error of the lowering's own;
    // under a suppression directive, refused (PRF-002).
    let source = "class B {\n  static s: number = 1;\n  static read(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: string = \"x\";\n}\nfunction main(): number { return D.read(); }\n";
    let found = messages(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("incorrectly extends"), "{found:?}");
    let source = source.replace("class D extends B {", "// @ts-ignore\nclass D extends B {");
    assert_eq!(
        messages(&source),
        [not_lowered(
            "the static `s` that a class redeclares at a type TypeScript does not assign to `B.s`'s (TS2417 under a suppression directive), through `this` of a static member run on it"
        )]
    );
}

#[test]
fn a_write_of_a_value_the_redeclaration_takes_is_written() {
    // The written value's type, not the base's, is what the redeclared
    // field takes.
    lowered(
        "class B {\n  static v: string | number = \"a\";\n  static put(): void {\n    this.v = 5;\n  }\n}\nclass N extends B {\n  static v: number = 1;\n}\nfunction main(): number {\n  N.put();\n  return N.v;\n}\n",
    );
}

#[test]
fn super_in_a_held_static_method_is_refused_where_it_depends_on_the_class() {
    // Its field's function runs on the class it is read through (row
    // `class-values`, EXT-001).
    for body in [
        "super.s = 7;\n    return 0;",
        "return super.p;",
        "return super.m();",
    ] {
        let source = format!(
            "class A {{\n  static s: number = 1;\n  static get p(): number {{\n    return this.s;\n  }}\n  static m(): number {{\n    return this.s;\n  }}\n}}\nclass B extends A {{\n  static r(): number {{\n    {body}\n  }}\n}}\nclass D extends B {{}}\nfunction main(): number {{\n  if (A.s > 5) {{\n    B.r = (): number => 0;\n  }}\n  return D.r();\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "`super` in the static method `B.r`, which a write replaces, run on a class that extends it"
            )],
            "{source}"
        );
    }
    // A field read through `super` reads the base, whatever runs it.
    lowered(
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static r(): number {\n    return super.s;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  B.r = (): number => 0;\n  return D.r();\n}\n",
    );
}

#[test]
fn a_new_of_this_in_a_static_member_is_refused() {
    // I-353 (INT-025; row `static-this-construct`, `Proposed`).
    assert_eq!(
        messages(
            "class B {\n  static make(): B {\n    return new this();\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  D.make();\n  return 0;\n}\n"
        ),
        [not_lowered("a `new` of `this` in a static member")]
    );
}

#[test]
fn a_call_through_nested_identical_casts_is_the_members_call() {
    let typed_ast = lowered(
        "class C {\n  static s: number = 2;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends C {}\nfunction main(): number { return ((D.m as () => number) as () => number)() + ((D.m satisfies () => number) as () => number)(); }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "m#<copy>")), 2);
}

#[test]
fn a_copys_refusal_is_reported_once_where_a_subclass_comes_first() {
    // D's copy is lowered before B's own body: one error at the place.
    let found = messages(
        "class D extends B {\n  static s: number = 2;\n}\nclass B {\n  static s: number = 1;\n  static m(): number {\n    const k = this;\n    return this.s;\n  }\n}\nfunction main(): number { return B.m() + D.m(); }\n",
    );
    assert_eq!(
        found
            .iter()
            .filter(|message| message.contains("the class `B` read as a value"))
            .count(),
        1,
        "{found:?}"
    );
}

#[test]
fn a_redeclared_static_of_a_global_classs_instance_is_viewed_at_its_base() {
    // `TypeError` over `Error`: a field, a getter, a method's result, a
    // union (the validator reads the chain the lowering noted).
    for (base, redeclared, read) in [
        (
            "static s: Error = new Error(\"q\");",
            "static s: TypeError = new TypeError(\"ab\");",
            "this.s.message.length",
        ),
        (
            "static get s(): Error {\n    return new Error(\"q\");\n  }",
            "static get s(): RangeError {\n    return new RangeError(\"ab\");\n  }",
            "this.s.message.length",
        ),
        (
            "static k(): Error {\n    return new Error(\"q\");\n  }",
            "static k(): RangeError {\n    return new RangeError(\"ab\");\n  }",
            "this.k().message.length",
        ),
        (
            "static s: Error | null = null;",
            "static s: TypeError = new TypeError(\"ab\");",
            "this.s === null ? 0 : this.s.message.length",
        ),
    ] {
        let source = format!(
            "class B {{\n  {base}\n  static m(): number {{\n    return {read};\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{ return B.m() * 10 + D.m(); }}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast)
                .iter()
                .any(|e| matches!(e.kind, TypedExprKind::Cast { check: None, .. })),
            "{source}"
        );
    }
}

#[test]
fn a_copy_reads_a_setter_alone_as_a_static_of_no_getter() {
    // Row `setter-only-read` (PRF-008), O-156's form.
    let found = messages(
        "class B {\n  static x: number = 1;\n  static get p(): number {\n    return this.x;\n  }\n  static set p(v: number) {\n    this.x = v;\n  }\n  static get2(): number {\n    return this.p;\n  }\n}\nclass D extends B {\n  static set p(v: number) {\n    B.x = v;\n  }\n}\nfunction main(): number { return D.get2(); }\n",
    );
    assert!(
        found.contains(&not_lowered("the static accessor `D.p` of no getter, read")),
        "{found:?}"
    );
}

#[test]
fn a_logical_compound_or_update_write_is_checked_by_its_value() {
    for write in ["this.v ??= 3;", "this.v ||= 4;", "this.v &&= 5;"] {
        lowered(&format!(
            "class B {{\n  static v: number | undefined = undefined;\n  static w: number | string = 1;\n  static put(): void {{\n    {write}\n  }}\n}}\nclass D extends B {{\n  static v: number = 2;\n  static w: number = 3;\n}}\nfunction main(): number {{\n  D.put();\n  return D.v;\n}}\n"
        ));
    }
    // A compound one by its result's type (a `number`, which the literal
    // type does not take).
    assert_eq!(
        messages(
            "class B {\n  static w: number = 1;\n  static put(): void {\n    this.w += 2;\n  }\n}\nclass D extends B {\n  static w: 3 = 3;\n}\nfunction main(): number {\n  D.put();\n  return D.w;\n}\n"
        ),
        [not_lowered(
            "the static `w`, which the class `D` redeclares at a narrower type than `B.w`, written through `this` of a static member run on it"
        )]
    );
    // A pattern's target: checked by the base's type (I-356, INT-025).
    assert_eq!(
        messages(
            "class B {\n  static v: number | string = 1;\n  static put(): void {\n    [this.v] = [7];\n  }\n}\nclass D extends B {\n  static v: number = 2;\n}\nfunction main(): number {\n  D.put();\n  return D.v;\n}\n"
        ),
        [not_lowered(
            "the static `v`, which the class `D` redeclares at a narrower type than `B.v`, written through `this` of a static member run on it"
        )]
    );
}

#[test]
fn a_hidden_ts2417_is_refused_beside_an_unrelated_error() {
    // Rooted only at an error within the redeclaring class.
    let found = messages(
        "class B {\n  static v: number = 1;\n  static m(): number {\n    return this.v;\n  }\n}\n// @ts-ignore\nclass D extends B {\n  static v: string = \"x\";\n}\nconst z: number = \"q\";\nfunction main(): number { return B.m(); }\n",
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .any(|message| message.contains("TS2417 under a suppression directive")),
        "{found:?}"
    );
}

#[test]
fn a_member_called_through_an_identical_cast_is_its_call() {
    // I-340: any member, an instance's and a package's too, is called on
    // its receiver.
    let typed_ast = lowered(
        "class P {\n  v: number = 8;\n  get(): number {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const p = new P();\n  return (p.get as () => number)() + (p[\"get\"] as () => number)() + (Math.max as (...a: number[]) => number)(1, 5, 2);\n}\n",
    );
    assert_eq!(
        exprs(&typed_ast)
            .iter()
            .filter(|e| matches!(e.kind, TypedExprKind::MethodCall { .. }))
            .count(),
        2
    );
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
    );
}

#[test]
fn a_redeclared_field_its_class_may_read_before_its_initializer_is_refused() {
    // I-354 (INT-025): JavaScript reads the base's until the subclass's
    // own initializer has run.
    for early in [
        "static x: number = this.read();",
        "static x: number = super.read();",
        "static {\n    const r = this.read();\n  }",
        // An implicit call: a template's span, an operator on an object.
        "static x: string = `${{ toString: (): string => String(D.read()) }}`;",
        "static x: number = 1 + +{ valueOf: (): number => D.read() };",
    ] {
        let source = format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  {early}\n  static s: number = 5;\n}}\nfunction main(): number {{ return D.read(); }}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "the static field `D.s`, which the class `D` redeclares, through `this` of a static member that its class's static initializers may run before the field's"
            )],
            "{source}"
        );
    }
    // The field's own initializer runs before the class has the property.
    for own in ["this.read() + 10", "D.read() + 10"] {
        let source = format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  static s: number = {own};\n}}\nfunction main(): number {{ return D.s; }}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "the static field `D.s`, which the class `D` redeclares, through `this` of a static member that its class's static initializers may run before the field's"
            )],
            "{source}"
        );
    }
    // An earlier initializer that runs no code, or one after the field.
    for late in [
        "static x: number = 2;\n  static s: number = 5;",
        "static s: number = 5;\n  static x: number = this.read();",
        "static x: () => number = (): number => this.read();\n  static s: number = 5;",
        "static x: number = -1;\n  static y: string = \"a\";\n  static s: number = 5;",
    ] {
        lowered(&format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  {late}\n}}\nfunction main(): number {{ return D.read(); }}\n"
        ));
    }
}

#[test]
fn super_writes_in_a_held_static_method_are_refused_by_what_they_write() {
    // Through `super`, a setter that reads `this`, and the running class's
    // own field: each depends on the class the method runs on.
    for (members, body) in [
        (
            "static s: number = 1;\n  static set p(x: number) {\n    this.s = x;\n  }\n  static get p(): number {\n    return 0;\n  }",
            "super.p = 9;",
        ),
        ("static s: number = 1;", "super.s = 9;"),
    ] {
        let own = if body.starts_with("super.s") {
            "static s: number = 2;\n  "
        } else {
            ""
        };
        let source = format!(
            "class A {{\n  {members}\n}}\nclass B extends A {{\n  {own}static r(): number {{\n    {body}\n    return 0;\n  }}\n}}\nclass D extends B {{}}\nfunction main(): number {{\n  if (A.s > 5) {{\n    B.r = (): number => 0;\n  }}\n  D.r();\n  return D.s;\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "`super` in the static method `B.r`, which a write replaces, run on a class that extends it"
            )],
            "{source}"
        );
    }
    // A base's setter that reads no `this` runs alike on any class.
    lowered(
        "class A {\n  static s: number = 1;\n  static set p(x: number) {\n    A.s = x;\n  }\n  static get p(): number {\n    return 0;\n  }\n}\nclass B extends A {\n  static r(): number {\n    super.p = 9;\n    return 0;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  if (A.s > 5) {\n    B.r = (): number => 0;\n  }\n  D.r();\n  return A.s;\n}\n",
    );
}

#[test]
fn super_in_a_held_static_method_of_a_class_of_no_subclass_lowers() {
    let typed_ast = lowered(
        "class A {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static m(): number {\n    return this.s;\n  }\n}\nclass B extends A {\n  static r(): number {\n    super.s = 7;\n    return super.p + super.m();\n  }\n}\nfunction main(): number {\n  if (A.s > 5) {\n    B.r = (): number => 0;\n  }\n  return B.r();\n}\n",
    );
    assert!(has_function(&typed_ast, &static_of("B", "s#<own>#<set>")));
    assert_eq!(calls_of(&typed_ast, &static_of("B", "m#<copy>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("B", "p#<copy>#<get>")), 1);
}

#[test]
fn a_super_write_to_the_running_classs_own_narrower_field_is_checked() {
    // Row `field-redeclaration-narrowing` (PRF-008), as through `this`.
    assert_eq!(
        messages(
            "class A {\n  static s: number | string = 1;\n}\nclass B extends A {\n  static m(v: string): number {\n    super.s = v;\n    return 0;\n  }\n}\nclass C extends B {\n  static s: number = 3;\n}\nfunction main(): number {\n  C.m(\"x\");\n  return 0;\n}\n"
        ),
        [not_lowered(
            "the static `s`, which the class `C` redeclares at a narrower type than `A.s`, written through `super` of a static member run on it"
        )]
    );
    // A value it takes is written.
    lowered(
        "class A {\n  static s: number | string = 1;\n}\nclass B extends A {\n  static m(v: number): number {\n    super.s = v;\n    return 0;\n  }\n}\nclass C extends B {\n  static s: number = 3;\n}\nfunction main(): number {\n  C.m(4);\n  return C.s;\n}\n",
    );
}

#[test]
fn a_redeclared_methods_rest_parameter_must_be_the_bases() {
    // Row `rest-and-overrides` (O-35, PRF-004).
    for (base, redeclared, call) in [
        (
            "static f(x: number, y: number): number {\n    return x + y;\n  }",
            "static f(...xs: number[]): number {\n    return xs.length;\n  }",
            "this.f(1, 2)",
        ),
        (
            "static f(...xs: number[]): number {\n    return xs.length;\n  }",
            "static f(x?: number, y?: number): number {\n    return 2;\n  }",
            "this.f(1, 2, 3)",
        ),
    ] {
        let source = format!(
            "class B {{\n  {base}\n  static m(): number {{\n    return {call};\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{ return D.m(); }}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(
                "the static method `D.f`, whose rest parameter is not `B.f`'s, called through `this` of a static member run on the class `D`"
            )],
            "{source}"
        );
    }
}

#[test]
fn a_call_through_an_identical_cast_of_an_asserted_member_is_its_call() {
    let typed_ast = lowered(
        "class C {\n  static s: number = 2;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends C {}\nfunction main(): number { return (D.m! as () => number)(); }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "m#<copy>")), 1);
}

#[test]
fn an_earlier_initializer_runs_code_by_what_it_holds() {
    // (`may_run_code`.) Each initializer comes before `D`'s redeclared `s`.
    let program = |early: &str| {
        format!(
            "function f(): number {{\n  return 1;\n}}\nconst o = {{ a: 1 }};\nclass B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  static x: unknown = {early};\n  static s: number = 5;\n}}\nfunction main(): number {{ return D.read(); }}\n"
        )
    };
    for runs_none in [
        "{ a: 1, b: [2, -3], [\"c\"]: true, d, m(): number { return 1; } }",
        "new Error(\"q\")",
        "Math.max(1, 2)",
        "String(f)",
        "[1, \"a\"]",
    ] {
        let source = program(runs_none).replace("d, m()", "f, m()");
        lowered(&source);
    }
    for runs in [
        "{ ...o }",
        "[...[1]]",
        "f()",
        "{ [f()]: 1 }",
        "o.a",
        "-o",
        "`${o}`",
        // A global's call converts or calls an object or a function.
        "String({ toString: (): string => \"v\" })",
        "Array.from([1], (): number => 1)",
    ] {
        let source = program(runs);
        assert_eq!(
            messages(&source),
            [not_lowered(
                "the static field `D.s`, which the class `D` redeclares, through `this` of a static member that its class's static initializers may run before the field's"
            )],
            "{source}"
        );
    }
}
