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

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`, which writes a method at
/// each of `writes` (row `method-slot-write`'s errors, O-192, PRF-024),
/// but those errors.
fn messages_writing_methods(source: &str, writes: &[&str]) -> Vec<String> {
    let (_, others) = common::typecheck_writing_methods(source, FILE, writes);
    others.into_iter().map(|d| d.message).collect()
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The pin's TS2417 at the class `D` that redeclares `B`'s static.
const STATIC_SIDE: &str =
    "Class static side 'typeof D' incorrectly extends base class static side 'typeof B'.";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Asserts that `diagnostics` are row `readonly-member-view`'s TS2417
/// alone (O-22, PRF-020, D-933): the static getter alone of `class` over
/// the writable static `s` or `k` of `base`.
fn assert_getter_alone_rejected(
    diagnostics: &[submilli_front_end::Diagnostic],
    class: &str,
    base: &str,
) {
    let found: Vec<(&str, &[String])> = diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.message.as_str(), diagnostic.help.as_slice()))
        .collect();
    let side = format!(
        "Class static side 'typeof {class}' incorrectly extends base class static side 'typeof {base}'."
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, side, "{found:?}");
    assert!(
        found[0]
            .1
            .iter()
            .any(|help| help.ends_with("because it is a read-only property.")),
        "{found:?}"
    );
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
    common::marked_static(&main_of(class), key)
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

/// The views of a redeclared static's read (`static_copies`'
/// `view_redeclared`, I-352): each `Sequence { const #redeclared_n: T =
/// <read> } #redeclared_n`'s type `T` and read.
fn redeclared_views(typed_ast: &TypedAst) -> Vec<(&Type, &TypedExpr)> {
    use submilli_front_end::typed_ast::TypedStmtKind;
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| {
            let TypedExprKind::Sequence { stmts, result } = &e.kind else {
                return None;
            };
            let [held] = stmts.as_slice() else {
                return None;
            };
            let TypedStmtKind::Const { name, ty, value, .. } =
                &typed_ast.try_stmt(*held).unwrap().kind
            else {
                return None;
            };
            let read = typed_ast.try_expr(*result).unwrap();
            let reads_it = matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name.name);
            (name.name.starts_with("#redeclared_") && reads_it && e.ty == *ty)
                .then(|| (ty, typed_ast.try_expr(*value).unwrap()))
        })
        .collect()
}

/// Whether the class `class` has the global of whether its static `field`
/// is present (`static_shadows`).
fn has_present(typed_ast: &TypedAst, class: &str, field: &str) -> bool {
    let present = static_of(class, &format!("{field}#<present>"));
    typed_ast
        .globals
        .iter()
        .any(|global| global.mangled_name == present)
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
    // B's own reads B's static and calls B's method; D's copy, a function
    // of D, reads D's and calls D's.
    let copy = static_of("D", "m#<copy>");
    assert!(has_function(&typed_ast, &copy));
    // (No static method the source declares: `D`'s are its own.)
    let methods: Vec<&String> = class(&typed_ast, "D").static_methods.keys().collect();
    assert_eq!(methods, ["k"]);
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
    // The validator knows a setter's call by its function's last segment.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static set p(v: number) {\n    this.s = v;\n  }\n}\nclass D extends B {\n  static s: number = 5;\n}\nfunction main(): number {\n  D.p = 7;\n  return D.p + B.p;\n}\n",
    );
    assert!(has_function(&typed_ast, &static_of("D", "p#<copy>#<get>")));
    assert!(has_function(&typed_ast, &static_of("D", "p#<copy>#<set>")));
    assert_eq!(calls_of(&typed_ast, &static_of("D", "p#<copy>#<get>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("D", "p#<copy>#<set>")), 1);
}

#[test]
fn a_half_that_reads_no_this_is_the_bases_half() {
    // Only the getter reads `this`: the setter through D is B's, read at D.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static set p(v: number) {\n    B.s = v;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  D.p = 7;\n  return D.p;\n}\n",
    );
    assert!(has_function(&typed_ast, &static_of("D", "p#<copy>#<get>")));
    assert!(!has_function(&typed_ast, &static_of("D", "p#<copy>#<set>")));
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
fn a_copys_function_is_no_static_the_source_names_as_it() {
    // Statics named as a copy's function is, an own property
    // over a field, and an instance's method `static#m#<copy>`.
    let source = "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n  static get p(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static \"m#<copy>\"(): number {\n    return 2;\n  }\n  static \"p#<copy>#<get>\": number = 3;\n  \"static#m#<copy>#<copy>\"(): number {\n    return 4;\n  }\n  static w(): void {\n    D.s = 9;\n  }\n}\nfunction main(): number {\n  D.w();\n  return D.m() + D[\"m#<copy>\"]() + D.p + D[\"p#<copy>#<get>\"] + new D()[\"static#m#<copy>#<copy>\"]();\n}\n";
    let typed_ast = lowered(source);
    assert_functions_apart(&typed_ast, source);
    for function in [
        static_of("D", "m#<copy>"),
        mangle::static_member(&main_of("D"), "m#<copy>"),
        static_of("D", "p#<copy>#<get>"),
    ] {
        assert!(has_function(&typed_ast, &function), "{function:?}");
    }
    let field = mangle::static_member(&main_of("D"), "p#<copy>#<get>");
    assert!(typed_ast.globals.iter().any(|g| g.mangled_name == field));
}

#[test]
fn a_copy_of_a_method_beside_an_instances_method_named_static_hash() {
    // I-335: an instance's `static#sm` takes no static's name (SUB-2639).
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static sm(): number {\n    return this.s;\n  }\n  \"static#sm\"(): number {\n    return 2;\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.sm(); }\n",
    );
    assert!(has_function(&typed_ast, &static_of("D", "sm#<copy>")));
}

#[test]
fn a_private_static_has_a_copy_too() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  private static h(): number {\n    return this.s;\n  }\n  static open(): number {\n    return this.h();\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.open(); }\n",
    );
    assert!(has_function(&typed_ast, &static_of("D", "h#<copy>")));
    assert!(has_function(&typed_ast, &static_of("D", "open#<copy>")));
    // The visibility the class holds is its declaration's.
    let b = class(&typed_ast, "B");
    assert_eq!(b.static_methods.get("h"), Some(&Visibility::Private));
    assert_eq!(b.static_methods.get("open"), Some(&Visibility::Public));
}

#[test]
fn a_held_static_method_has_no_copy() {
    // One a write names: its field's function runs on the class it is
    // read through; `this` that is one class lowers (D-428), any other is
    // refused (row `class-values`, EXT-001). (The write is row
    // `method-slot-write`'s error, O-192, PRF-024, beside which the program
    // lowers as without it.)
    let typed_ast = lowered_writing_methods(
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return B.s;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  B.m = (): number => 2;\n  return D.m();\n}\n",
        &["B.m"],
    );
    assert!(class(&typed_ast, "D").static_methods.is_empty());
    assert_eq!(
        messages_writing_methods(
            "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: number = 2;\n}\nfunction main(): number {\n  B.m = (): number => 7;\n  return D.m();\n}\n",
            &["B.m"],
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
    assert!(!has_function(&typed_ast, &static_of("B", "s#<own>#<set>")));
}

#[test]
fn super_writes_a_base_static_field_as_the_running_classs_own_property() {
    let source = "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static w(v: number): void {\n    super.s = v;\n  }\n  static bump(): number {\n    super.s += 1;\n    super.s++;\n    ++super.s;\n    super.s ??= 3;\n    return this.s;\n  }\n}\nclass C extends B {}\nclass Own extends A {\n  static s: number = 5;\n  static w(): void {\n    super.s = 6;\n  }\n}\nfunction main(): number {\n  C.w(2);\n  B.w(3);\n  Own.w();\n  return B.bump() + C.bump() + Own.s;\n}\n";
    let typed_ast = lowered(source);
    // B's and C's own properties; Own's own field, its global.
    assert!(has_function(&typed_ast, &static_of("B", "s#<own>#<set>")));
    assert!(has_function(&typed_ast, &static_of("C", "s#<own>#<set>")));
    assert!(!has_function(
        &typed_ast,
        &static_of("Own", "s#<own>#<set>")
    ));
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
fn super_of_a_static_accessor_of_no_getter_read_is_the_rows_error() {
    assert_eq!(
        messages(
            "class A {\n  static set p(x: number) {}\n}\nclass B extends A {\n  static r(): unknown {\n    return super.p;\n  }\n}\nfunction main(): number { return 0; }\n"
        ),
        [common::write_only("p")]
    );
}

#[test]
fn a_super_write_over_a_running_classs_own_accessor_throws() {
    // I-352: JavaScript's `[[Set]]` from the base's field cannot define the
    // receiver's own property over its own accessor: a `TypeError`, after
    // the value.
    let typed_ast = lowered(
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static get s(): number {\n    return 2;\n  }\n  static set s(v: number) {}\n  static w(): void {\n    super.s = 3;\n  }\n}\nfunction main(): number {\n  B.w();\n  return 0;\n}\n",
    );
    let throws = (0..typed_ast.stmts_len())
        .filter(|index| {
            matches!(
                typed_ast
                    .try_stmt(submilli_front_end::StmtId(u32::try_from(*index).unwrap()))
                    .unwrap()
                    .kind,
                submilli_front_end::typed_ast::TypedStmtKind::Throw { .. }
            )
        })
        .count();
    assert_eq!(throws, 1);
    // Below an accessor of no getter: the setter's rule error alone (row
    // `super-write-below-setter`, O-166, INT-078), which covers the
    // lowering's refusal of the write.
    let source = "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static w(): void {\n    super.s = 3;\n  }\n}\nclass C extends B {\n  static set s(v: number) {}\n}\nclass E extends C {}\nfunction main(): number {\n  E.w();\n  return 0;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>(),
        ["the setter `s` hides the field `s` of `A`: a read of `s` gives `undefined`"]
    );
}

#[test]
fn a_super_write_below_an_inherited_accessor_defines_an_own_property() {
    // I-352: each class the member runs on below `C`'s accessor has an own
    // property over it, whose `define` the write through `super` calls,
    // and whose getter and setter run `C`'s halves until it is present.
    let typed_ast = lowered(
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static put(v: number): void {\n    super.s = v;\n  }\n}\nclass C extends B {\n  static k: number = 7;\n  static get s(): number {\n    return C.k;\n  }\n  static set s(v: number) {\n    C.k = v;\n  }\n}\nclass E extends C {}\nfunction main(): number {\n  E.put(3);\n  E.s = 4;\n  return E.s;\n}\n",
    );
    let define = static_of("E", "s#<own>#<define>#<set>");
    assert!(has_function(&typed_ast, &define));
    assert!(has_function(&typed_ast, &static_of("E", "s#<own>#<get>")));
    assert!(has_function(&typed_ast, &static_of("E", "s#<own>#<set>")));
    // The copy of `put` for `E` defines it; `C`'s copy throws.
    assert_eq!(calls_of(&typed_ast, &define), 1);
    assert!(has_present(&typed_ast, "E", "s"));
}

#[test]
fn a_redeclared_static_read_through_a_copy_is_viewed_at_the_checkers_type() {
    let typed_ast = lowered(
        "class U {\n  static v: string | number = \"a\";\n  static t(): string {\n    return this.v.toString();\n  }\n}\nclass N extends U {\n  static v: number = 2;\n}\nfunction main(): string { return N.t(); }\n",
    );
    // N's copy reads N's global, a number, held at `string | number`.
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    let (ty, read) = views[0];
    assert!(matches!(ty, Type::Union(_)), "{ty:?}");
    assert!(
        matches!(&read.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == static_of("N", "v"))
    );
    assert_eq!(read.ty, Type::Number);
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
fn a_redeclared_method_of_narrower_parameters_is_the_rules_error() {
    // Method bivariance: row `method-parameter-variance` (O-23, PRF-018),
    // the strict check's TS2417 at `D`; fewer parameters: row
    // `rest-and-overrides` (O-35, PRF-018), STC0074 at `D.k`. Each covers
    // the copy's call (D-918).
    for (redeclared, error) in [
        (
            "static k(x: string): number {\n    return x.length;\n  }",
            STATIC_SIDE,
        ),
        (
            "static k(): number {\n    return 2;\n  }",
            "The static method 'D.k' declares no parameter where 'B.k', which it overrides, declares 1 parameter; this language profile requires an override to declare every parameter of the member it overrides.",
        ),
    ] {
        let source = format!(
            "class B {{\n  static k(x: string | number): number {{\n    return 1;\n  }}\n  static m(): number {{\n    return this.k(5);\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{ return D.m(); }}\n"
        );
        assert_eq!(messages(&source), [error], "{source}");
    }
    // The error at a class between covers the copy's call of a class
    // below it that inherits the narrower method.
    assert_eq!(
        messages(
            "class B {\n  static k(x: string | number): number {\n    return 1;\n  }\n  static m(): number {\n    return this.k(5);\n  }\n}\nclass C extends B {\n  static k(x: number): number {\n    return x;\n  }\n}\nclass D extends C {}\nfunction main(): number { return D.m(); }\n"
        ),
        ["Class static side 'typeof C' incorrectly extends base class static side 'typeof B'."]
    );
    // An optional parameter past the base's: the call omits it.
    lowered(
        "class B {\n  static k(x: string): number {\n    return x.length;\n  }\n  static m(): number {\n    return this.k(\"ab\");\n  }\n}\nclass D extends B {\n  static k(x: string, y?: number): number {\n    return y ?? 9;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
}

#[test]
fn a_narrower_static_of_a_function_type_or_an_interface_of_methods_is_checked() {
    // The inherited value is checked as an instance's narrowed field is: a
    // function by its arity, an interface by its methods (I-581, INT-131).
    let typed_ast = lowered(
        "class B {\n  static s: (() => number) | number = 1;\n}\nclass D extends B {\n  static x: string = D.k();\n  static s: () => number = (): number => 2;\n  static k(): string {\n    return typeof D.s;\n  }\n}\nfunction main(): number {\n  return D.x.length;\n}\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    let typed_ast = lowered(
        "interface Runner {\n  run(): number;\n}\nclass B {\n  static s: Runner | number = 1;\n}\nclass D extends B {\n  static x: string = D.k();\n  static s: Runner = { run: () => 2 };\n  static k(): string {\n    return typeof D.s;\n  }\n}\nfunction main(): number {\n  return D.x.length;\n}\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    // An intersection with a class by its `instanceof`, as a cast.
    let typed_ast = lowered(
        "class S {\n  a = 1;\n}\nclass T extends S {\n  b = 2;\n}\nclass B {\n  static s: unknown = 1;\n}\nclass D extends B {\n  static x: string = D.k();\n  static s: S & { b: number } = new T();\n  static k(): string {\n    return typeof D.s;\n  }\n}\nfunction main(): number {\n  return D.x.length;\n}\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    let nominal = (0..typed_ast.exprs_len()).any(|index| {
        let expr = typed_ast
            .try_expr(submilli_front_end::ExprId(u32::try_from(index).unwrap()))
            .unwrap();
        matches!(&expr.kind, TypedExprKind::Cast { check: Some(check), .. }
            if matches!(check.as_ref(), Type::Intersection(parts)
                if parts.iter().any(|part| matches!(part, Type::ClassRef { .. }))))
    });
    assert!(nominal, "the getter tests the class by its `instanceof`");
    // A string mapping TypeScript leaves unevaluated is checked as the
    // string it is, which every inherited value is.
    let typed_ast = lowered(
        "class B {\n  static s: string = \"b\";\n}\nclass D extends B {\n  static x: string = D.k();\n  static s: Uppercase<string> = \"S\";\n  static k(): string {\n    return typeof D.s;\n  }\n}\nfunction main(): number {\n  return D.x.length;\n}\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
}

#[test]
fn a_redeclared_field_written_at_a_narrower_type_is_refused_and_at_its_own_written() {
    // Row `field-redeclaration-narrowing` (INT-178).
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
fn a_redeclared_function_value_of_another_type_is_viewed() {
    // I-352: the subclass's function, held at the base's function type,
    // which the back end converts as it does an argument.
    let typed_ast = lowered(
        "class B {\n  static k: () => string | number = (): string | number => \"x\";\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k = (): number => 2;\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
    );
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    assert!(matches!(views[0].0, Type::Function { .. }));
    assert!(
        matches!(&views[0].1.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == static_of("D", "k"))
    );
    // A method read as a value at another signature: its function.
    let typed_ast = lowered(
        "class B {\n  static k(): string | number {\n    return \"x\";\n  }\n  static m(): () => string | number {\n    return this.k;\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  D.m()();\n  return 0;\n}\n",
    );
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    assert!(
        matches!(&views[0].1.kind, TypedExprKind::FunctionRef { mangled, .. } if *mangled == static_of("D", "k"))
    );
    // Of narrower parameters, where the checker's is a method (method
    // bivariance): row `method-parameter-variance`'s error at `D` (O-23,
    // D-918), which covers the read.
    assert_eq!(
        messages(
            "class B {\n  static k(x: string | number): number {\n    return 1;\n  }\n  static m(): (x: string | number) => number {\n    return this.k;\n  }\n}\nclass D extends B {\n  static k = (x: number): number => x;\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n"
        ),
        [STATIC_SIDE]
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
fn a_redeclared_statics_view_is_as_deep_as_an_assignment_used_as_a_value() {
    // The view of a redeclared static's read in a copy holds the read in a
    // declaration of a sequence (`enter`), two levels, as an assignment
    // used as a value holds its value.
    let nested = |count: usize, read: &str| {
        format!(
            "function id(x: string | number): string | number {{\n  return x;\n}}\nclass N {{\n  static v: number = 1;\n}}\nclass B {{\n  static v: string | number = 2;\n  static f(): string | number {{\n    return {}{read}{};\n  }}\n}}\nclass D extends B {{\n  static v: number = 3;\n}}\nfunction main(): number {{\n  D.f();\n  return 0;\n}}\n",
            "id(".repeat(count),
            ")".repeat(count)
        )
    };
    let view = height_threshold(&|count| nested(count, "this.v"));
    let held = height_threshold(&|count| nested(count, "(N.v = 4)"));
    assert_eq!(view, held);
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
    assert!(has_function(&typed_ast, &static_of("R", "set#<copy>")));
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
    // Written through a copy: JavaScript's write replaces the class's own
    // method, held in a static field of its own (`static_shadows`, I-352),
    // and gives a class below it an own property over it.
    let typed_ast = lowered(
        "class B {\n  static k: () => number = (): number => 1;\n  static put(): void {\n    this.k = (): number => 5;\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nclass E extends D {}\nfunction main(): number {\n  D.put();\n  E.put();\n  return D.k() + E.k();\n}\n",
    );
    let held = static_of("D", "k");
    assert!(
        typed_ast
            .globals
            .iter()
            .any(|global| global.mangled_name == held)
    );
    assert!(has_function(&typed_ast, &static_of("D", "k#<held>")));
    assert!(has_present(&typed_ast, "E", "k"));
}

#[test]
fn a_redeclared_methods_narrower_result_is_viewed_at_the_calls_type() {
    let typed_ast = lowered(
        "class B {\n  static k(): string | number {\n    return \"abcd\";\n  }\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 7;\n  }\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
    );
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    assert!(matches!(views[0].0, Type::Union(_)));
    assert!(
        matches!(&views[0].1.kind, TypedExprKind::Call { mangled, .. } if *mangled == static_of("D", "k"))
    );
    assert_eq!(views[0].1.ty, Type::Number);
    // A method over a field of a function's type, whose result is
    // narrower: its call viewed so too.
    let typed_ast = lowered(
        "class B {\n  static k: () => string | number = (): string | number => \"x\";\n  static m(): string | number {\n    return this.k();\n  }\n}\nclass D extends B {\n  static k(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  D.m();\n  return 0;\n}\n",
    );
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    assert!(
        matches!(&views[0].1.kind, TypedExprKind::Call { mangled, .. } if *mangled == static_of("D", "k"))
    );
}

#[test]
fn a_redeclared_static_of_any_assigned_type_is_viewed() {
    // An object type, an array, an interface's instance, an enum's member
    // (I-352): held at the checker's type.
    for (base, redeclared, init, sub, read) in [
        (
            "{ a: number; b?: string }",
            "{ a: number; b: string }",
            "{ a: 1 }",
            "{ a: 2, b: \"x\" }",
            "this.v.a",
        ),
        (
            "(string | number)[]",
            "number[]",
            "[1]",
            "[2]",
            "this.v.length",
        ),
        ("I", "J", "{ a: 1 }", "{ a: 2, b: 3 }", "this.v.a"),
        ("E", "E.Y", "E.X", "E.Y", "this.v"),
    ] {
        let source = format!(
            "interface I {{\n  a: number;\n}}\ninterface J extends I {{\n  b: number;\n}}\nenum E {{\n  X,\n  Y,\n}}\nclass B {{\n  static v: {base} = {init};\n  static m(): number {{\n    return {read};\n  }}\n}}\nclass D extends B {{\n  static v: {redeclared} = {sub};\n}}\nfunction main(): number {{ return D.m(); }}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(redeclared_views(&typed_ast).len(), 1, "{source}");
    }
}

#[test]
fn a_redeclaration_typescript_does_not_assign_is_its_errors() {
    // TS2417 at the class: rooted at it, no error of the lowering's own,
    // under a suppression directive too (which hides nothing).
    let source = "class B {\n  static s: number = 1;\n  static read(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: string = \"x\";\n}\nfunction main(): number { return D.read(); }\n";
    assert_eq!(messages(source), [STATIC_SIDE]);
    let source = source.replace("class D extends B {", "// @ts-ignore\nclass D extends B {");
    assert_eq!(messages(&source), [STATIC_SIDE, IGNORED]);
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
    // (The write of `B.r` is row `method-slot-write`'s error, O-192,
    // PRF-024, beside which the program lowers as without it.)
    for body in [
        "super.s = 7;\n    return 0;",
        "return super.p;",
        "return super.m();",
    ] {
        let source = format!(
            "class A {{\n  static s: number = 1;\n  static get p(): number {{\n    return this.s;\n  }}\n  static m(): number {{\n    return this.s;\n  }}\n}}\nclass B extends A {{\n  static r(): number {{\n    {body}\n  }}\n}}\nclass D extends B {{}}\nfunction main(): number {{\n  if (A.s > 5) {{\n    B.r = (): number => 0;\n  }}\n  return D.r();\n}}\n"
        );
        assert_eq!(
            messages_writing_methods(&source, &["B.r"]),
            [not_lowered(
                "`super` in the static method `B.r`, which a write replaces, run on a class that extends it"
            )],
            "{source}"
        );
    }
    // A field read through `super` reads the base, whatever runs it.
    lowered_writing_methods(
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static r(): number {\n    return super.s;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  B.r = (): number => 0;\n  return D.r();\n}\n",
        &["B.r"],
    );
}

#[test]
fn a_new_of_this_in_a_static_member_constructs_the_class_it_runs_on() {
    // I-353: B's own constructs B; D's copy constructs D, viewed at the
    // checker's type of the `new` (B's instance).
    let typed_ast = lowered(
        "class B {\n  static make(): B {\n    return new this();\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  D.make();\n  return 0;\n}\n",
    );
    assert_eq!(
        calls_of(&typed_ast, &mangle::extend(&main_of("B"), "constructor")),
        1
    );
    let views = redeclared_views(&typed_ast);
    assert_eq!(views.len(), 1, "{views:#?}");
    assert!(
        matches!(&views[0].1.kind, TypedExprKind::Call { mangled, .. } if *mangled == mangle::extend(&main_of("D"), "constructor"))
    );
    assert!(matches!(views[0].0, Type::ClassRef { name, .. } if name == "B"));
    // A constructor of fewer parameters: every argument held, the ones it
    // declares passed.
    let typed_ast = lowered(
        "class B {\n  constructor(n: number) {}\n  static make(): B {\n    return new this(5);\n  }\n}\nclass D extends B {\n  constructor() {\n    super(1);\n  }\n}\nfunction main(): number {\n  D.make();\n  return 0;\n}\n",
    );
    let construct = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if *mangled == mangle::extend(&main_of("D"), "constructor")))
        .unwrap();
    assert!(matches!(&construct.kind, TypedExprKind::Call { args, .. } if args.is_empty()));
    // Written type arguments are the base's (a generic base, a class of
    // no type parameters extending it).
    lowered(
        "class Box<T> {\n  items: T[] = [];\n  static empty(): Box<number> {\n    return new this<number>();\n  }\n}\nclass NumBox extends Box<number> {}\nfunction main(): number {\n  return NumBox.empty().items.length;\n}\n",
    );
}

#[test]
fn a_new_of_this_left_is_rejected_at_the_constructor_or_refused() {
    // A constructor whose parameters do not take the base's arguments, or
    // that requires more: row `static-this-construct` (O-160), the rule's
    // error at the parameter alone (INT-078).
    for (sub, at) in [
        ("constructor(s: string) {\n    super(1);\n  }", "s: string"),
        (
            "constructor(n: number, m: number) {\n    super(n + m);\n  }",
            "m: number",
        ),
    ] {
        let source = format!(
            "class B {{\n  constructor(n: number) {{}}\n  static make(): B {{\n    return new this(1);\n  }}\n}}\nclass D extends B {{\n  {sub}\n}}\nfunction main(): number {{\n  D.make();\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        let span = &diagnostics[0].span;
        let start = usize::try_from(span.start).unwrap();
        let end = usize::try_from(span.end).unwrap();
        assert_eq!(&source[start..end], at, "{diagnostics:#?}");
        assert!(
            diagnostics[0].message.starts_with(
                "`new this(…)` in the static member `B.make` constructs `D` where it runs on it"
            ),
            "{diagnostics:#?}"
        );
    }
    // A generic class whose `extends` names its type parameter inside
    // another type: its type arguments are not decided (I-428, EXT-001; one
    // that names it alone is constructed since INT-075, I-421).
    let source = "class Box<T> {\n  static empty(): Box<number[]> {\n    return new this();\n  }\n}\nclass G<U> extends Box<U[]> {}\nfunction main(): number {\n  G.empty();\n  return 0;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>(),
        [not_lowered(
            "a `new` of `this` in a static member run on the generic class `G`, whose type arguments its base's do not decide"
        )]
    );
    let note = diagnostics[0]
        .notes
        .first()
        .map(|note| note.1.clone())
        .unwrap_or_default();
    assert!(note.contains("I-421") && note.contains("EXT-001"), "{note}");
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
        assert!(!redeclared_views(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn a_copy_reads_a_setter_alone_as_a_static_of_no_getter() {
    // O-156's form: the setter's rule error, which covers the lowering's
    // refusal of the read (row `setter-only-read`; INT-078).
    let found = messages(
        "class B {\n  static x: number = 1;\n  static get p(): number {\n    return this.x;\n  }\n  static set p(v: number) {\n    this.x = v;\n  }\n  static get2(): number {\n    return this.p;\n  }\n}\nclass D extends B {\n  static set p(v: number) {\n    B.x = v;\n  }\n}\nfunction main(): number { return D.get2(); }\n",
    );
    assert_eq!(
        found,
        ["the setter `p` hides the getter `p` of `B`: a read of `p` gives `undefined`"]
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
    // A pattern's and a loop's target: checked by the value's type, what
    // the element writes or the loop iterates (I-356); a narrower value
    // refused (row `field-redeclaration-narrowing`).
    for write in [
        "[this.v] = [7];",
        "({ k: this.v } = { k: 7 });",
        "[this.v = 3] = [];",
        "[[this.v]] = [[7]];",
        "for (this.v of [1, 2]) {}",
    ] {
        lowered(&format!(
            "class B {{\n  static v: number | string = 1;\n  static put(): void {{\n    {write}\n  }}\n}}\nclass D extends B {{\n  static v: number = 2;\n}}\nfunction main(): number {{\n  D.put();\n  return D.v;\n}}\n"
        ));
    }
    for write in [
        "[this.v] = [\"x\"];",
        "[this.v = \"d\"] = [];",
        "for (this.v of [1, \"a\"]) {}",
    ] {
        assert_eq!(
            messages(&format!(
                "class B {{\n  static v: number | string = 1;\n  static put(): void {{\n    {write}\n  }}\n}}\nclass D extends B {{\n  static v: number = 2;\n}}\nfunction main(): number {{\n  D.put();\n  return D.v;\n}}\n"
            )),
            [not_lowered(
                "the static `v`, which the class `D` redeclares at a narrower type than `B.v`, written through `this` of a static member run on it"
            )],
            "{write}"
        );
    }
}

#[test]
fn a_ts2417_under_a_directive_is_its_error_beside_an_unrelated_one() {
    // The suppression directive hides nothing: TS2417 within the
    // redeclaring class roots its uses, beside an unrelated error.
    let found = messages(
        "class B {\n  static v: number = 1;\n  static m(): number {\n    return this.v;\n  }\n}\n// @ts-ignore\nclass D extends B {\n  static v: string = \"x\";\n}\nconst z: number = \"q\";\nfunction main(): number { return B.m(); }\n",
    );
    assert_eq!(
        found,
        [
            STATIC_SIDE,
            "Type 'string' is not assignable to type 'number'.",
            IGNORED
        ]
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
fn a_redeclared_field_its_class_may_read_before_its_initializer_reads_the_base_until_then() {
    // I-354: JavaScript reads the base's until the subclass's own
    // initializer has run: the field is an own property, present from its
    // initializer on, whose getter reads the base's before.
    for early in [
        "static x: number = this.read();",
        "static x: number = super.read();",
        "static {\n    const r = this.read();\n  }",
        "static x: number = D.k();",
        // An implicit call: a template's span, an operator on an object.
        "static x: string = `${{ toString: (): string => String(D.read()) }}`;",
        // (`+{ valueOf }` is row `unary-numeric`'s error since PRF-003; a
        // string's `+` converts the object so too.)
        "static x: string = \"\" + { valueOf: (): number => D.read() };",
    ] {
        let source = format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  {early}\n  static s: number = 5;\n  static k(): number {{\n    return D.s;\n  }}\n}}\nfunction main(): number {{ return D.read(); }}\n"
        );
        let typed_ast = lowered(&source);
        assert!(has_present(&typed_ast, "D", "s"), "{source}");
        // `D.s` by its name reads the getter.
        assert!(
            calls_of(&typed_ast, &static_of("D", "s#<own>#<get>")) >= 1,
            "{source}"
        );
    }
    // The field's own initializer runs before the class has the property.
    for own in ["this.read() + 10", "D.read() + 10"] {
        let source = format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  static s: number = {own};\n}}\nfunction main(): number {{ return D.s; }}\n"
        );
        assert!(has_present(&lowered(&source), "D", "s"), "{source}");
    }
    // An earlier initializer that runs no code, or one after the field:
    // the field's global alone.
    for late in [
        "static x: number = 2;\n  static s: number = 5;",
        "static s: number = 5;\n  static x: number = this.read();",
        "static x: () => number = (): number => this.read();\n  static s: number = 5;",
        "static x: number = -1;\n  static y: string = \"a\";\n  static s: number = 5;",
    ] {
        let typed_ast = lowered(&format!(
            "class B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  {late}\n}}\nfunction main(): number {{ return D.read(); }}\n"
        ));
        assert!(!has_present(&typed_ast, "D", "s"), "{late}");
    }
    // Over a base's accessor: its getter runs on the class until then.
    let typed_ast = lowered(
        "class B {\n  static get s(): number {\n    return 1;\n  }\n  static read(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static x: number = D.read();\n  static s: number = 5;\n}\nfunction main(): number { return D.x; }\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    // Redeclared at a narrower type: the own property's getter checks the
    // inherited value at the field's type until then (row
    // `field-redeclaration-narrowing`, O-163, I-422, INT-121).
    let typed_ast = lowered(
        "class B {\n  static s: number | string = \"b\";\n}\nclass D extends B {\n  static x: number = D.k();\n  static s: number = 5;\n  static k(): number {\n    return D.s;\n  }\n}\nfunction main(): number { return D.x; }\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    let checked = |typed_ast: &TypedAst| {
        exprs(typed_ast)
            .iter()
            .filter(|expr| {
                matches!(
                    &expr.kind,
                    TypedExprKind::Cast { check: Some(check), .. } if **check == Type::Number
                )
            })
            .count()
    };
    assert_eq!(checked(&typed_ast), 1);
    // One of the field's type is read unchecked (I-354).
    let typed_ast = lowered(
        "class B {\n  static s: number = 3;\n}\nclass D extends B {\n  static x: number = D.k();\n  static s: number = 5;\n  static k(): number {\n    return D.s;\n  }\n}\nfunction main(): number { return D.x; }\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    assert_eq!(checked(&typed_ast), 0);
}

#[test]
fn super_writes_in_a_held_static_method_are_refused_by_what_they_write() {
    // Through `super`, a setter that reads `this`, and the running class's
    // own field: each depends on the class the method runs on.
    // (The write of `B.r` is row `method-slot-write`'s error, O-192,
    // PRF-024, beside which the program lowers as without it.)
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
            messages_writing_methods(&source, &["B.r"]),
            [not_lowered(
                "`super` in the static method `B.r`, which a write replaces, run on a class that extends it"
            )],
            "{source}"
        );
    }
    // A base's setter that reads no `this` runs alike on any class.
    lowered_writing_methods(
        "class A {\n  static s: number = 1;\n  static set p(x: number) {\n    A.s = x;\n  }\n  static get p(): number {\n    return 0;\n  }\n}\nclass B extends A {\n  static r(): number {\n    super.p = 9;\n    return 0;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  if (A.s > 5) {\n    B.r = (): number => 0;\n  }\n  D.r();\n  return A.s;\n}\n",
        &["B.r"],
    );
}

#[test]
fn super_in_a_held_static_method_of_a_class_of_no_subclass_lowers() {
    // (The write is row `method-slot-write`'s error, O-192, PRF-024.)
    let typed_ast = lowered_writing_methods(
        "class A {\n  static s: number = 1;\n  static get p(): number {\n    return this.s;\n  }\n  static m(): number {\n    return this.s;\n  }\n}\nclass B extends A {\n  static r(): number {\n    super.s = 7;\n    return super.p + super.m();\n  }\n}\nfunction main(): number {\n  if (A.s > 5) {\n    B.r = (): number => 0;\n  }\n  return B.r();\n}\n",
        &["B.r"],
    );
    assert!(has_function(&typed_ast, &static_of("B", "s#<own>#<set>")));
    assert_eq!(calls_of(&typed_ast, &static_of("B", "m#<copy>")), 1);
    assert_eq!(calls_of(&typed_ast, &static_of("B", "p#<copy>#<get>")), 1);
}

#[test]
fn a_super_write_to_the_running_classs_own_narrower_field_is_checked() {
    // Row `field-redeclaration-narrowing` (INT-178), as through `this`.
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
fn a_redeclared_method_without_the_bases_rest_parameter_is_the_rules_error() {
    // Row `rest-and-overrides` (O-35, PRF-018, D-918): a method of no rest
    // parameter over one of a rest parameter is the strict check's TS2417
    // at `D`, which covers the copy's call.
    let source = "class B {\n  static f(...xs: number[]): number {\n    return xs.length;\n  }\n  static m(): number {\n    return this.f(1, 2, 3);\n  }\n}\nclass D extends B {\n  static f(x?: number, y?: number): number {\n    return 2;\n  }\n}\nfunction main(): number { return D.m(); }\n";
    assert_eq!(messages(source), [STATIC_SIDE], "{source}");
    // The error at a class between the one the copy runs on and the base
    // (`D`'s, which `E` redeclares as it is) covers the call too.
    let source = "class B {\n  static f(...xs: number[]): number {\n    return xs.length;\n  }\n  static m(): number {\n    return this.f(1, 2, 3);\n  }\n}\nclass D extends B {\n  static f(x?: number, y?: number): number {\n    return 2;\n  }\n}\nclass E extends D {\n  static f(x?: number, y?: number): number {\n    return 3;\n  }\n}\nfunction main(): number { return E.m(); }\n";
    assert_eq!(messages(source), [STATIC_SIDE], "{source}");
}

#[test]
fn a_redeclared_method_of_a_rest_parameter_takes_the_bases_arguments() {
    // A rest parameter over the base's fixed ones declares every one
    // (D-918): the copy's call packs the arguments by its own slots.
    let typed_ast = lowered(
        "class B {\n  static f(x: number, y: number): number {\n    return x + y;\n  }\n  static m(): number {\n    return this.f(1, 2);\n  }\n}\nclass D extends B {\n  static f(...xs: number[]): number {\n    return xs.length;\n  }\n}\nfunction main(): number { return D.m() + B.m(); }\n",
    );
    assert_eq!(calls_of(&typed_ast, &static_of("D", "f")), 1);
    // And of fixed parameters before it.
    lowered(
        "class B {\n  static f(x: number, y: number, z: number): number {\n    return x + y + z;\n  }\n  static m(): number {\n    return this.f(1, 2, 3);\n  }\n}\nclass D extends B {\n  static f(x: number, ...xs: number[]): number {\n    return x + xs.length;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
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
    // (`may_run_code`.) Each initializer comes before `D`'s redeclared `s`:
    // where it may run code, `D.s` is an own property (I-354).
    let program = |early: &str| {
        format!(
            "function f(): number {{\n  return 1;\n}}\nconst o = {{ a: 1 }};\nclass B {{\n  static s: number = 1;\n  static read(): number {{\n    return this.s;\n  }}\n}}\nclass D extends B {{\n  static x: unknown = {early};\n  static s: number = 5;\n  static k(): number {{\n    return 1;\n  }}\n}}\nfunction main(): number {{ return D.read(); }}\n"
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
        assert!(!has_present(&lowered(&source), "D", "s"), "{source}");
    }
    for runs in [
        "{ ...o }",
        "[...[1]]",
        "f()",
        "{ [f()]: 1 }",
        "o.a",
        // (`-o` is row `unary-numeric`'s error since PRF-003.)
        "\"\" + o",
        "`${o}`",
        // A global's call converts or calls an object or a function.
        "String({ toString: (): string => \"v\" })",
        "Array.from([1], (): number => 1)",
        // A class of the script's static method.
        "D.k()",
        "new B()",
    ] {
        let source = program(runs);
        assert!(has_present(&lowered(&source), "D", "s"), "{source}");
    }
}

#[test]
fn a_copys_call_of_a_method_over_a_field_is_held_to_the_fields_parameters() {
    // A static method a subclass declares over a base's field of a
    // function's type (I-352): one of fewer parameters (row
    // `rest-and-overrides`, STC0074 at it), or of no rest parameter where
    // the field's function has one (the strict check's TS2417 at `D`), is
    // the rule's error, as over a method (D-918).
    for (base, redeclared, call, error) in [
        (
            "static f: (x: number) => number = (x: number): number => x;",
            "static f(): number {\n    return 2;\n  }",
            "this.f(1)",
            "The static method 'D.f' declares no parameter where 'B.f', which it overrides, declares 1 parameter; this language profile requires an override to declare every parameter of the member it overrides.",
        ),
        (
            "static f: (...xs: number[]) => number = (...xs: number[]): number => xs.length;",
            "static f(x?: number, y?: number): number {\n    return 2;\n  }",
            "this.f(1, 2)",
            STATIC_SIDE,
        ),
    ] {
        let source = format!(
            "class B {{\n  {base}\n  static m(): number {{\n    return {call};\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{ return D.m(); }}\n"
        );
        assert_eq!(messages(&source), [error], "{source}");
    }
    // One of wider parameters takes the field's arguments.
    lowered(
        "class B {\n  static f: (x: number) => number = (x: number): number => x;\n  static m(): number {\n    return this.f(1);\n  }\n}\nclass D extends B {\n  static f(x: number | string): number {\n    return 2;\n  }\n}\nfunction main(): number { return D.m(); }\n",
    );
}

#[test]
fn a_super_write_over_a_running_classs_own_method_replaces_it() {
    // I-352: JavaScript's write replaces the class's own method (a data
    // property), which is held in a static field of its own.
    let typed_ast = lowered(
        "class A {\n  static g: () => number = (): number => 1;\n}\nclass S extends A {\n  static put(): void {\n    super.g = (): number => 9;\n  }\n}\nclass T extends S {\n  static g(): number {\n    return 5;\n  }\n}\nfunction main(): number {\n  T.put();\n  return T.g();\n}\n",
    );
    let held = static_of("T", "g");
    assert!(
        typed_ast
            .globals
            .iter()
            .any(|global| global.mangled_name == held)
    );
    assert!(has_function(&typed_ast, &static_of("T", "g#<held>")));
    // The copy for `T` writes its field; `S`'s own gives `S` an own property.
    assert!(has_present(&typed_ast, "S", "g"));
}

#[test]
fn an_early_redeclared_field_over_a_method_reads_its_function() {
    // I-354: over a base's method that reads no `this`, the method's
    // function until the field's initializer has run; over one that reads
    // `this` (row `static-method-value-this`) or an accessor of no getter
    // (row `setter-only-read`), the field keeps its global alone.
    let typed_ast = lowered(
        "class B {\n  static f(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  static x: number = D.k();\n  static f = (): number => 2;\n  static k(): number {\n    return D.f();\n  }\n}\nfunction main(): number { return D.x; }\n",
    );
    assert!(has_present(&typed_ast, "D", "f"));
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::FunctionRef { mangled, .. } if *mangled == static_of("B", "f"))));
    for base in [
        "static s(): number {\n    return this.t;\n  }\n  static t: number = 1;",
        "static set s(v: number) {}",
    ] {
        let source = format!(
            "class B {{\n  {base}\n}}\nclass D extends B {{\n  static x: number = D.k();\n  static s: number = 5;\n  static k(): number {{\n    return 1;\n  }}\n}}\nfunction main(): number {{ return D.x; }}\n"
        );
        let (typed_ast, _) = typecheck_to_typed_ast(&source, FILE);
        assert!(!has_present(&typed_ast, "D", "s"), "{source}");
    }
}

#[test]
fn the_class_statics_lower_in_programs_with_errors() {
    // INT-026: the forms INT-074 lowers, beside an error of the checker's
    // elsewhere, give that error alone.
    let source = "class B {\n  static k: () => string | number = (): string | number => \"x\";\n  static s: number = 1;\n  static v: number | string = 1;\n  static read(): number {\n    return this.s;\n  }\n  static m(): string | number {\n    return this.k();\n  }\n  static put(): void {\n    [this.v] = [7];\n  }\n  static make(): B {\n    return new this();\n  }\n  static g<U>(...xs: U[]): number {\n    return xs.length;\n  }\n}\nclass D extends B {\n  static k = (): number => 2;\n  static x: number = D.read();\n  static s: number = 5;\n  static v: number = 2;\n}\nclass A {\n  static t: number = 1;\n}\nclass S extends A {\n  static w(): void {\n    super.t = 2;\n  }\n}\nclass R extends S {\n  static get t(): number {\n    return 3;\n  }\n  static set t(v: number) {}\n}\nconst z: number = \"q\";\nfunction main(): number {\n  D.put();\n  D.make();\n  R.w();\n  return D.x + B.g(1, 2);\n}\n";
    let found = messages(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("is not assignable to type 'number'"),
        "{found:?}"
    );
}

#[test]
fn own_properties_of_a_long_chain_lower_in_bounded_time() {
    // A chain of classes, each redeclaring a field its initializer reads
    // early, below a base whose static method writes `this` and `super`
    // (the walk of the writes over the classes, each class's own property
    // over the chain, I-352, I-354).
    let count = 120;
    let mut source = String::from(
        "class A {\n  static t: number = 0;\n}\nclass C0 extends A {\n  static s: number = 0;\n  static f: () => number = (): number => 0;\n  static read(): number {\n    return this.s;\n  }\n  static put(): void {\n    this.f = (): number => 1;\n    super.t = 1;\n  }\n}\n",
    );
    for index in 1..count {
        write!(
            source,
            "class C{index} extends C{} {{\n  static x: number = C{index}.read();\n  static s: number = {index};\n}}\n",
            index - 1
        )
        .unwrap();
    }
    writeln!(
        source,
        "function main(): number {{\n  C{0}.put();\n  return C{0}.read();\n}}",
        count - 1
    )
    .unwrap();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert!(has_present(&typed_ast, &format!("C{}", count - 1), "s"));
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn writes_of_many_static_members_over_a_long_chain_lower_in_bounded_time() {
    // Each class of a chain has a static method that writes `this` and
    // `super` (the walk of the writes over the classes each runs on, each
    // class's nearest static of the name found once, I-352).
    let count = 150;
    let mut source = String::from(
        "class A {\n  static t: number = 0;\n}\nclass C0 extends A {\n  static f: () => number = (): number => 0;\n  static put0(): void {\n    this.f = (): number => 1;\n    super.t = 1;\n  }\n}\n",
    );
    for index in 1..count {
        write!(
            source,
            "class C{index} extends C{} {{\n  static put{index}(): void {{\n    this.f = (): number => {index};\n    super.t = {index};\n  }}\n}}\n",
            index - 1
        )
        .unwrap();
    }
    writeln!(
        source,
        "function main(): number {{\n  C{0}.put0();\n  return C{0}.f();\n}}",
        count - 1
    )
    .unwrap();
    let started = std::time::Instant::now();
    lowered(&source);
    let elapsed = started.elapsed();
    assert!(elapsed.as_secs() < 30, "{elapsed:?}");
}

#[test]
fn a_generic_redeclared_method_is_related_as_typescript_relates_signatures() {
    // (Round 1.) A generic method a subclass redeclares at the same
    // signature, its type parameter renamed, or a rest of it: instantiated
    // in the context of the checker's (`compareSignaturesRelated`), its
    // parameters take the base's; one of a narrower parameter is row
    // `method-parameter-variance`'s error (O-23, D-918).
    for redeclared in [
        "static s<U>(x: U): number {\n    return 100;\n  }",
        "static s<V>(x: V): number {\n    return 100;\n  }",
    ] {
        let source = format!(
            "class K {{\n  static s<U>(x: U): number {{\n    return 1;\n  }}\n  static run(): number {{\n    return this.s(5);\n  }}\n}}\nclass L extends K {{\n  {redeclared}\n}}\nfunction main(): number {{ return L.run() + K.run(); }}\n"
        );
        lowered(&source);
    }
    lowered(
        "class K {\n  static s<U>(...xs: U[]): number {\n    return xs.length;\n  }\n  static run(): number {\n    return this.s(1, 2);\n  }\n}\nclass L extends K {\n  static s<U>(...xs: U[]): number {\n    return 200;\n  }\n}\nfunction main(): number { return L.run(); }\n",
    );
    assert_eq!(
        messages(
            "class K {\n  static s<U>(x: U, y: string | number): number {\n    return 1;\n  }\n  static run(): number {\n    return this.s(5, \"a\");\n  }\n}\nclass L extends K {\n  static s<U>(x: U, y: number): number {\n    return 100;\n  }\n}\nfunction main(): number { return L.run(); }\n"
        ),
        ["Class static side 'typeof L' incorrectly extends base class static side 'typeof K'."]
    );
}

#[test]
fn a_new_of_this_takes_rest_spread_and_abstract_forms() {
    // (Round 1.) A constructor of a rest parameter, one of none below a
    // base's rest, a spread into one of fewer parameters (every argument
    // held, the written list at the call's own span), and an abstract
    // subclass of no abstract member (one of an abstract member is
    // rejected, row `abstract-this-construct`, O-167).
    for (base, sub, make) in [
        (
            "constructor(...xs: number[]) {}",
            "constructor() {\n    super(9);\n  }",
            "new this(1, 2)",
        ),
        (
            "constructor(a: number) {}",
            "constructor(...xs: number[]) {\n    super(xs.length);\n  }",
            "new this(4)",
        ),
        (
            "constructor(a: number, b: number) {}",
            "constructor(a: number) {\n    super(a, 1);\n  }",
            "new this(...PAIR)",
        ),
        (
            "constructor(a: number, b?: number, c?: number) {}",
            "constructor(a: number) {\n    super(a);\n  }",
            "new this(5, ...PAIR)",
        ),
        (
            "constructor(a: number) {}",
            "m(): number {\n    return 5;\n  }",
            "new this(1)",
        ),
    ] {
        let abstract_sub = if make == "new this(1)" {
            "abstract "
        } else {
            ""
        };
        let source = format!(
            "const PAIR: [number, number] = [3, 4];\nclass P {{\n  {base}\n  static make(): P {{\n    return {make};\n  }}\n}}\n{abstract_sub}class Q extends P {{\n  {sub}\n}}\nfunction main(): number {{\n  return Q.make() instanceof Q ? 1 : 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            calls_of(&typed_ast, &mangle::extend(&main_of("Q"), "constructor")) == 1,
            "{source}"
        );
    }
    // An abstract class's own `new this()` is the pin's TS2511 (its error
    // alone).
    let found = messages(
        "abstract class P {\n  abstract m(): number;\n  static make(): P {\n    return new this();\n  }\n}\nclass Q extends P {\n  m(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  return Q.make().m();\n}\n",
    );
    assert_eq!(found, ["Cannot create an instance of an abstract class."]);
}

#[test]
fn a_for_in_head_writes_strings_to_a_redeclared_static() {
    // (Round 1, I-356.) A `for…in`'s head writes the keys, strings.
    lowered(
        "class B {\n  static k: string | number = 1;\n  static put(): void {\n    for (this.k in { a: 1, b: 2 }) {}\n  }\n}\nclass D extends B {\n  static k: string = \"d\";\n}\nfunction main(): number {\n  D.put();\n  return D.k.length;\n}\n",
    );
}

#[test]
fn a_copys_write_of_a_getter_alone_throws() {
    // (Round 1, I-352.) A copy's write of a static the running class
    // redeclares as a getter alone: JavaScript's `TypeError`, after the
    // value; a write of it by its name stays refused (TS2540 under a
    // directive). (The getter alone over `A`'s writable static is now row
    // `readonly-member-view`'s TS2417, O-22, PRF-020, D-933; the program
    // with the error still lowers, INT-026.)
    let source = "class A {\n  static s: number = 1;\n  static setThis(v: number): void {\n    this.s = v;\n  }\n}\nclass C extends A {\n  static get s(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  C.setThis(5);\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_getter_alone_rejected(&diagnostics, "C", "A");
    let throws = (0..typed_ast.stmts_len())
        .filter(|index| {
            matches!(
                typed_ast
                    .try_stmt(submilli_front_end::StmtId(u32::try_from(*index).unwrap()))
                    .unwrap()
                    .kind,
                submilli_front_end::typed_ast::TypedStmtKind::Throw { .. }
            )
        })
        .count();
    assert_eq!(throws, 1);
}

#[test]
fn an_early_read_from_outside_its_class_reads_the_fields_global() {
    // (Round 1, I-354.) Outside the class's body JavaScript's binding of
    // the class is not initialized until the class is: a read there throws,
    // as the field's guard does; inside, the own property's getter.
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n}\nfunction outside(): number {\n  return D.s;\n}\nclass D extends B {\n  static x: number = D.k();\n  static s: number = 5;\n  static k(): number {\n    return D.s;\n  }\n  static o(): number {\n    return outside();\n  }\n}\nfunction main(): number { return D.x + D.o(); }\n",
    );
    assert!(has_present(&typed_ast, "D", "s"));
    // `k` (inside) calls the getter; `outside` reads the global.
    assert_eq!(calls_of(&typed_ast, &static_of("D", "s#<own>#<get>")), 1);
    assert!(global_reads_of(&typed_ast, &static_of("D", "s")) >= 2);
}

#[test]
fn parameters_past_a_rest_are_held_to_the_bases_arguments() {
    // (Round 2.) Positions past the shorter list are compared where a
    // rest takes them, as TypeScript's relation of signatures compares
    // them: a subclass's constructor whose optional parameter a base's rest
    // argument reaches at another type, or whose rest is narrower than the
    // base's fixed parameters (row `static-this-construct`, O-160: the
    // rule's error at the parameter, INT-078); a
    // function value or a method of a narrower rest read through a copy
    // (row `method-parameter-variance`).
    for (base, sub, make, parameter) in [
        (
            "constructor(a: number, ...xs: string[]) {}",
            "c: number;\n  constructor(a: number, b?: string, c?: number) {\n    super(a);\n    this.c = c ?? 0;\n  }",
            "new this(1, \"x\", \"y\")",
            "c",
        ),
        (
            "constructor(a: number, b: string, c: boolean) {}",
            "constructor(...xs: (number | string)[]) {\n    super(1, \"\", false);\n  }",
            "new this(1, \"s\", true)",
            "xs",
        ),
    ] {
        let source = format!(
            "class P {{\n  {base}\n  static make(): P {{\n    return {make};\n  }}\n}}\nclass Q extends P {{\n  {sub}\n}}\nfunction main(): number {{\n  return Q.make() instanceof Q ? 1 : 0;\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [format!(
                "`new this(…)` in the static member `P.make` constructs `Q` where it runs on it, and the parameter `{parameter}` of `Q`'s constructor does not take the type of `P`'s parameter at its position, which TypeScript checks the arguments against"
            )],
            "{source}"
        );
    }
    for redeclared in [
        "static k = (...xs: number[]): number => xs.length;",
        "static k(...xs: number[]): number {\n    return xs.length;\n  }",
    ] {
        let source = format!(
            "class B {{\n  static k(a: number, b: number | string): number {{\n    return 0;\n  }}\n  static value(): (a: number, b: number | string) => number {{\n    return this.k;\n  }}\n}}\nclass D extends B {{\n  {redeclared}\n}}\nfunction main(): number {{\n  return D.value()(1, \"s\");\n}}\n"
        );
        // (Row `method-parameter-variance`'s error at `D`, O-23, D-918.)
        assert_eq!(messages(&source), [STATIC_SIDE], "{source}");
    }
    // A rest that takes the base's arguments at their types lowers.
    lowered(
        "class P {\n  constructor(a: number, ...xs: string[]) {}\n  static make(): P {\n    return new this(1, \"x\");\n  }\n}\nclass Q extends P {\n  constructor(a: number, ...ys: (string | number)[]) {\n    super(a);\n  }\n}\nfunction main(): number {\n  return Q.make() instanceof Q ? 1 : 0;\n}\n",
    );
}

#[test]
fn throwing_and_defining_writes_lower_in_keyed_and_pattern_forms() {
    // (Round 2.) A write by a key of several names, and an assignment
    // pattern used as a value, whose target throws (a getter alone, an own
    // accessor through `super`) or defines an own property over an
    // inherited accessor; a static setter in a pattern used as a value too
    // (the base's internal failure).
    // (A getter alone over the base's writable static, the keyed writes and
    // the pattern of `this.k`, is now row `readonly-member-view`'s TS2417,
    // O-22, PRF-020, D-933; the program with the error still lowers,
    // INT-026.)
    for source in [
        "class B {\n  static s: number = 1;\n  static t: number = 2;\n  static w(k: \"s\" | \"t\"): void {\n    this[k] = 5;\n  }\n}\nclass D extends B {\n  static get s(): number {\n    return 7;\n  }\n}\nfunction main(): number {\n  D.w(\"t\");\n  return D.t;\n}\n",
        "class B {\n  static s: number = 1;\n  static t: number = 2;\n  static w(k: \"s\" | \"t\"): number {\n    const r = (this[k] = 5);\n    return r;\n  }\n}\nclass D extends B {\n  static get s(): number {\n    return 7;\n  }\n}\nfunction main(): number {\n  return D.w(\"t\");\n}\n",
        "class B {\n  static k: number = 1;\n  static w(): number[] {\n    const r = ([this.k] = [5]);\n    return r;\n  }\n}\nclass D extends B {\n  static get k(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  return D.w().length;\n}\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_getter_alone_rejected(&diagnostics, "D", "B");
    }
    for source in [
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static w(): number[] {\n    const r = ([super.s] = [7]);\n    return r;\n  }\n}\nclass C extends B {\n  static get s(): number {\n    return 2;\n  }\n  static set s(v: number) {}\n}\nclass E extends C {}\nfunction main(): number {\n  return C.w().length + E.w().length;\n}\n",
        "class A {\n  static s: number = 1;\n}\nclass B extends A {\n  static w(): { a: number } {\n    const r = ({ a: super.s } = { a: 8 });\n    return r;\n  }\n}\nclass C extends B {\n  static get s(): number {\n    return 2;\n  }\n  static set s(v: number) {}\n}\nclass E extends C {}\nfunction main(): number {\n  return E.w().a;\n}\n",
        "class C {\n  static n: number = 0;\n  static get s(): number {\n    return C.n;\n  }\n  static set s(v: number) {\n    C.n = v;\n  }\n}\nfunction main(): number {\n  const r = ([C.s] = [5]);\n  return r.length + C.n;\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn spreads_into_fewer_parameters_of_several_copies_keep_no_written_arguments() {
    // (Round 2.) Each copy's `new this(...t)` into a constructor of fewer
    // parameters holds its arguments and keeps no written arguments under
    // the span the copies share.
    let typed_ast = lowered(
        "class P {\n  n: number;\n  constructor(a: number, b: number) {\n    this.n = a + b;\n  }\n  static make(): number {\n    const t = [1, 2] as const;\n    return new this(...t).n;\n  }\n}\nclass Q1 extends P {\n  constructor(a: number) {\n    super(a, 100);\n  }\n}\nclass Q2 extends P {\n  constructor(a: number) {\n    super(a, 200);\n  }\n}\nfunction main(): number {\n  return P.make() + Q1.make() + Q2.make();\n}\n",
    );
    for list in typed_ast.authored_arguments.values() {
        for argument in list {
            let read = typed_ast.try_expr(argument.expr_id()).unwrap();
            assert!(
                !matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#argument_")),
                "{read:?}"
            );
        }
    }
}

#[test]
fn a_dropped_new_and_a_throwing_write_are_as_deep_as_their_forms() {
    // (Round 2.) The held `new` of a constructor of fewer parameters, a
    // sequence of held arguments under the view, and a throwing write used
    // as a value: each lowers up to the height limit as its sibling form.
    let new_of = |count: usize, make: &str| {
        format!(
            "function id(x: number): number {{\n  return x;\n}}\nclass P {{\n  n: number;\n  constructor(a: number, b: number) {{\n    this.n = a + b;\n  }}\n  static make(): number {{\n    return {}{make}{};\n  }}\n}}\nclass Q extends P {{\n  constructor(a: number) {{\n    super(a, 1);\n  }}\n}}\nfunction main(): number {{\n  return Q.make();\n}}\n",
            "id(".repeat(count),
            ")".repeat(count)
        )
    };
    let dropped = height_threshold(&|count| new_of(count, "new this(1, 2).n"));
    let plain = height_threshold(&|count| new_of(count, "new P(1, 2).n"));
    assert!(dropped <= plain, "{dropped} {plain}");
    // (Beside a static setter's write used as a value, which takes the
    // same route, the setter's call its store.)
    let write_of = |count: usize, write: &str| {
        format!(
            "function id(x: number): number {{\n  return x;\n}}\nclass A {{\n  static s: number = 1;\n}}\nclass X {{\n  static get p(): number {{\n    return 0;\n  }}\n  static set p(v: number) {{}}\n}}\nclass B extends A {{\n  static w(): number {{\n    return {}{write}{};\n  }}\n}}\nclass C extends B {{\n  static get s(): number {{\n    return 2;\n  }}\n  static set s(v: number) {{}}\n}}\nfunction main(): number {{\n  return C.w();\n}}\n",
            "id(".repeat(count),
            ")".repeat(count)
        )
    };
    let throwing = height_threshold(&|count| write_of(count, "(super.s = 3)"));
    let written = height_threshold(&|count| write_of(count, "(X.p = 3)"));
    // (The throw's message, an argument of its `TypeError`'s constructor
    // in a block's `throw`, is a level below the setter's argument.)
    assert_eq!(throwing.saturating_add(1), written);
}

#[test]
fn generic_redeclarations_lower_where_identical_and_are_refused_otherwise() {
    // (Round 3.) A generic method redeclared at a signature identical to
    // the checker's (its type parameters renamed), or a method over a field
    // of that generic function's type, is called with the checker's type
    // arguments and result; a function part of an intersection is viewed.
    for source in [
        "class K {\n  static s<U>(x: U): U {\n    return x;\n  }\n  static run(): number {\n    return this.s(5);\n  }\n}\nclass L extends K {\n  static s<V>(x: V): V {\n    return x;\n  }\n}\nfunction main(): number {\n  return L.run() + K.run();\n}\n",
        "class B {\n  static k: <T>(x: T) => T = <T>(x: T): T => x;\n  static m(): number {\n    return this.k(3);\n  }\n}\nclass D extends B {\n  static k<U>(x: U): U {\n    return x;\n  }\n}\nfunction main(): number {\n  return D.m() + B.m();\n}\n",
        // (The intersection's object part is `readonly length`, which a
        // function declares: an optional `tag?` no function declares would be
        // row `optional-member-width`'s error, O-33, PRF-020, D-933.)
        "class B {\n  static k: ((x: number) => number) & { readonly length: number } = (x: number): number => x;\n  static m(): number {\n    return this.k(3);\n  }\n}\nclass D extends B {\n  static k(x: number): number {\n    return x + 1;\n  }\n}\nfunction main(): number {\n  return B.m() * 10 + D.m();\n}\n",
    ] {
        lowered(source);
    }
    // A generic value at another generic type, read, called or read early:
    // I-426 (owner INT-047).
    for source in [
        "class B {\n  static k<T>(x: T): T {\n    return x;\n  }\n  static m(): number {\n    const f = this.k;\n    return f(3);\n  }\n}\nclass D extends B {\n  static k: <T>(x: T) => T = <T>(x: T): T => x;\n}\nfunction main(): number {\n  return D.m() + B.m();\n}\n",
        "class B {\n  static k<T>(x: T): T | string {\n    return x;\n  }\n  static m(): number | string {\n    return this.k(3);\n  }\n}\nclass D extends B {\n  static k<T>(x: T): T {\n    return x;\n  }\n}\nfunction main(): number {\n  return String(D.m()).length;\n}\n",
        "class B {\n  static k<T>(x: T): T {\n    return x;\n  }\n  static read(): number {\n    return this.k(3);\n  }\n}\nclass D extends B {\n  static f: number = this.read();\n  static k: <T>(x: T) => T = <T>(x: T): T => x;\n}\nfunction main(): number {\n  return D.f;\n}\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0].message.contains("at another generic type"),
            "{source}\n{diagnostics:#?}"
        );
        let note = diagnostics[0]
            .notes
            .first()
            .map(|note| note.1.clone())
            .unwrap_or_default();
        assert!(note.contains("I-426") && note.contains("INT-047"), "{note}");
    }
    // An early read over an inherited generic function where the
    // redeclaration is the pin's TS2417: that error alone.
    let found = messages(
        "class B {\n  static k: <T>(x: T) => T = <T>(x: T): T => x;\n  static read(): number {\n    return this.k(3);\n  }\n}\nclass D extends B {\n  static f: number = this.read();\n  static k: (x: number) => number = (x: number): number => x;\n}\nfunction main(): number {\n  return D.f;\n}\n",
    );
    assert!(
        found
            .iter()
            .all(|message| !message.contains("internal") && !message.contains("cannot lower")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|message| message.contains("incorrectly extends")),
        "{found:?}"
    );
}

#[test]
fn a_static_copy_s_write_through_an_assertion_or_satisfies_finds_its_value() {
    // A redeclared static written through `!` and `satisfies` in a copied
    // member: its value's type found out of them (INT-075's review, round
    // 2), so the write lowers where the value fits the redeclaration.
    lowered(
        "class C {\n  static s: number | string = \"c\";\n  static w(): string {\n    this.s! = 2;\n    (this.s satisfies number | string) = 3;\n    return String(this.s);\n  }\n}\nclass D extends C {\n  static s: number = 4;\n}\nfunction main(): number {\n  C.w();\n  D.w();\n  return 0;\n}\n",
    );
}
