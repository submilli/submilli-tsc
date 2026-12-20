//! The class forms upstream's nodes express that INT-066 left (INT-067,
//! D-427, D-428), through the API: a static method's function apart from
//! an instance's method `static#<name>` (I-335), optional static methods,
//! a computed name the checker names by one literal (`[k]`), a method
//! `["constructor"]`, a getter alone over a base's pair (a setter that
//! throws), `super.toString()` of a chain of the script's classes, a method
//! over a base's bodyless optional method, `this` of a static method or
//! accessor, a static field written through a subclass (its own property),
//! a static method written (held in a static field), a narrowed `this` as
//! a value, twice and to no subclass, a class's optional method called off
//! a narrowed `this` or a tested receiver, a union of subclasses that
//! redeclare a member (I-333), and a pattern's key of numbers over a
//! class's instance. The parity crate runs such trees through upstream's
//! back end (`submilli-tsc-contract-parity/tests/lowering/612_*` to
//! `618_*`); these tests hold the tree's form, the guards and the bounds.
//! What INT-067 leaves to its owners is refused (`lowering_class_members`,
//! `lowering_classes`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedClassAccessor, TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::{ExprId, FileId, MangledName, StmtId, Type, TypedAst, mangle};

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

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The typed AST of `source`, a program with errors (INT-026), whose
/// diagnostics are each of `expected`: its code, the source text it is at
/// and its row of `docs/divergences.md` (PRF-020, D-933), the checker's
/// alone.
fn lowered_beside(source: &str, expected: &[(&str, &str, &'static str)]) -> TypedAst {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&submilli_front_end::PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&submilli_front_end::PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&submilli_front_end::PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let at = |start: u32, end: u32| {
        source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()].to_string()
    };
    let rows: Vec<(String, String, Option<&'static str>)> =
        submilli_tsc::oracle::check_submilli(source, &request)
            .unwrap()
            .unwrap()
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code.to_string(),
                    at(diagnostic.span.start, diagnostic.span.end),
                    diagnostic.rule,
                )
            })
            .collect();
    let expected_rows: Vec<(String, String, Option<&'static str>)> = expected
        .iter()
        .map(|(code, text, row)| ((*code).to_string(), (*text).to_string(), Some(*row)))
        .collect();
    assert_eq!(rows, expected_rows, "{source}");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let located: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| at(diagnostic.span.start, diagnostic.span.end))
        .collect();
    let expected_at: Vec<String> = expected
        .iter()
        .map(|(_, text, _)| (*text).to_string())
        .collect();
    assert_eq!(located, expected_at, "{source}\n{diagnostics:#?}");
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
        .unwrap_or_else(|| panic!("no class {name}: {:#?}", typed_ast.types))
}

fn main_of(name: &str) -> MangledName {
    mangle::package_symbol("main", name)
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

/// The checker's diagnostics of `source` alone: none of the lowering's own.
fn assert_checker_errors_alone(source: &str) {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(!diagnostics.is_empty(), "{source}");
    for diagnostic in &diagnostics {
        assert!(
            !diagnostic.message.contains("this compiler cannot lower")
                && !diagnostic.message.contains("internal"),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn a_static_methods_function_is_named_apart_from_an_instances_method_named_static_hash() {
    // I-335: an instance's method `static#sm` is upstream's function
    // `<class>#static#sm`, which the static `sm`'s would be too.
    let typed_ast = lowered(
        "class A {\n  static sm(): number {\n    return 1;\n  }\n  \"static#sm\"(): number {\n    return 2;\n  }\n}\nclass B extends A {}\nfunction main(): number {\n  const f = A.sm;\n  return A.sm() + B.sm() + f() + new A()[\"static#sm\"]();\n}\n",
    );
    let apart = mangle::static_member(&main_of("A"), "sm#<static>");
    assert!(has_function(&typed_ast, &apart));
    assert!(!has_function(
        &typed_ast,
        &mangle::static_member(&main_of("A"), "sm")
    ));
    assert_eq!(calls_of(&typed_ast, &apart), 2);
    assert!(exprs(&typed_ast).iter().any(
        |e| matches!(&e.kind, TypedExprKind::FunctionRef { mangled, .. } if *mangled == apart)
    ));
    assert!(
        class(&typed_ast, "A")
            .static_methods
            .contains_key("sm#<static>")
    );
    // With no such method, the plain key.
    let typed_ast = lowered(
        "class A {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number { return A.sm(); }\n",
    );
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("A"), "sm")
    ));
}

#[test]
fn an_optional_static_method_is_a_static_method_and_a_bodyless_one_a_static_field() {
    let typed_ast = lowered_writing_methods(
        "class C {\n  static m?(): number {\n    return 1;\n  }\n  static n?(): number;\n}\nclass D extends C {}\nfunction main(): number {\n  const f = C.m;\n  const g = C.n;\n  C.n = (): number => 5;\n  return (C.m?.() ?? 0) + C.m!() + (D.m?.() ?? 0) + (C.n?.() ?? 0) + (g === undefined ? 1 : 0) + f!();\n}\n",
        &["C.n"],
    );
    let m = mangle::static_member(&main_of("C"), "m");
    assert!(has_function(&typed_ast, &m));
    // Its `?.` and `!` call it: the function is defined.
    assert_eq!(calls_of(&typed_ast, &m), 3);
    // Its value is the function's, of the function's own type.
    let reference = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(&e.kind, TypedExprKind::FunctionRef { mangled, .. } if *mangled == m))
        .unwrap();
    assert!(
        matches!(reference.ty, Type::Function { .. }),
        "{:?}",
        reference.ty
    );
    // The bodyless one: a static field, `undefined` where the class is
    // defined, of the method's type with `undefined`.
    let n = mangle::static_member(&main_of("C"), "n");
    let global = typed_ast
        .globals
        .iter()
        .find(|global| global.mangled_name == n)
        .unwrap();
    assert!(global.ty.holds_undefined(), "{:?}", global.ty);
    assert!(stmts(&typed_ast).iter().any(|s| matches!(s,
        TypedStmtKind::AssignGlobal { mangled, value, .. }
            if *mangled == n
                && matches!(typed_ast.try_expr(*value).unwrap().kind, TypedExprKind::Undefined))));
    assert!(typed_ast.rebindable_globals.contains_key(&n));
}

#[test]
fn a_computed_name_the_checker_names_by_one_literal_names_its_member_and_runs_where_the_class_is_defined()
 {
    let typed_ast = lowered(
        "const k = \"z\";\nconst n = 2;\nconst o = { q: \"w\" } as const;\nclass C {\n  [k]: number = 1;\n  [n](): number {\n    return 7;\n  }\n  static [k]: number = 3;\n  get [o.q](): number {\n    return 9;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  return c.z + c[k] + c[2]() + C.z + c.w;\n}\n",
    );
    let c = class(&typed_ast, "C");
    assert!(c.fields.iter().any(|field| field.name.name == "z"));
    assert!(c.methods.iter().any(|method| method.name.name == "2"));
    assert!(
        c.accessors
            .iter()
            .any(|accessor| accessor.name().name == "w")
    );
    assert!(
        typed_ast
            .globals
            .iter()
            .any(|global| global.mangled_name == mangle::static_member(&main_of("C"), "z"))
    );
    // Each name's expression is a statement where the class is defined,
    // before the static field's initializer: `k`, `n`, `k`, `o.q`.
    let point = typed_ast.class_declaration_points[&main_of("C")];
    let after: Vec<&TypedStmtKind> = typed_ast.top_level_statements[point..]
        .iter()
        .map(|id| &typed_ast.try_stmt(*id).unwrap().kind)
        .collect();
    let keys = after
        .iter()
        .take_while(|s| matches!(s, TypedStmtKind::Expr(_)))
        .count();
    assert_eq!(keys, 4, "{after:#?}");
    assert!(matches!(after[4], TypedStmtKind::AssignGlobal { .. }));
}

#[test]
fn a_method_named_constructor_by_a_computed_name_is_a_method() {
    let typed_ast = lowered(
        "class C {\n  v: number = 2;\n  [\"constructor\"](): number {\n    return 1;\n  }\n}\nfunction main(): number { return new C().constructor() + new C().v; }\n",
    );
    let c = class(&typed_ast, "C");
    assert!(
        c.methods
            .iter()
            .any(|method| method.name.name == "constructor")
    );
    assert!(c.constructor.is_none());
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { member: submilli_front_end::typed_ast::Member::Named(name), .. }
            if name.name == "constructor")));
}

#[test]
fn a_getter_alone_over_a_bases_pair_has_a_setter_that_throws_and_a_setter_alone_is_refused() {
    // (A getter alone over a base's pair is row `readonly-member-view`'s
    // error at the class, and at the subclass's instance held at the base,
    // O-22, PRF-020, D-933: the tree is the one of a program with errors,
    // INT-026.)
    let typed_ast = lowered_beside(
        "class A {\n  _g = 0;\n  get g(): number {\n    return this._g;\n  }\n  set g(v: number) {\n    this._g = v;\n  }\n}\nclass R extends A {\n  get g(): number {\n    return 7;\n  }\n}\nclass S extends R {}\nfunction main(): number {\n  const a: A = new S();\n  a.g = 1;\n  return a.g;\n}\n",
        &[
            ("TS2415", "R", "readonly-member-view"),
            ("TS2322", "a", "readonly-member-view"),
        ],
    );
    let r = class(&typed_ast, "R");
    let setter = r
        .accessors
        .iter()
        .find_map(|accessor| match accessor {
            TypedClassAccessor::Setter {
                name, param, body, ..
            } if name.name == "g" => Some((param, *body)),
            _ => None,
        })
        .unwrap();
    assert_eq!(setter.0.ty, Type::Number);
    // Its body throws JavaScript's message, naming the class that
    // declares the getter (which a subclass inherits).
    let TypedStmtKind::Block(body) = &typed_ast.try_stmt(setter.1).unwrap().kind else {
        panic!("a setter's body is a block");
    };
    assert!(matches!(
        typed_ast.try_stmt(body[0]).unwrap().kind,
        TypedStmtKind::Throw { .. }
    ));
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::String(text) if text == "Cannot set property g of #<R> which has only a getter")));
    // A subclass that declares nothing of it has no setter of its own; a
    // class of the pair, and one whose getter is over a getter alone, none.
    assert!(class(&typed_ast, "S").accessors.is_empty());
    assert_eq!(class(&typed_ast, "A").accessors.len(), 2);
    let typed_ast = lowered(
        "class A {\n  get g(): number {\n    return 1;\n  }\n}\nclass R extends A {\n  get g(): number {\n    return 7;\n  }\n}\nfunction main(): number { return new R().g; }\n",
    );
    assert_eq!(class(&typed_ast, "R").accessors.len(), 1);
}

#[test]
fn super_to_string_of_a_chain_of_the_scripts_classes_is_object_prototypes() {
    let typed_ast = lowered(
        "class A {\n  x = 1;\n}\nclass D extends A {\n  t(): string {\n    return super.toString() + super[\"toString\"]();\n  }\n  toString(): string {\n    return \"D\";\n  }\n}\nfunction main(): string { return new D().t(); }\n",
    );
    let constants = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::String(text) if text == "[object Object]"))
        .count();
    assert_eq!(constants, 2);
    // A class's own `toString` is a method of the class: through `super`,
    // the one the chain declares.
    let typed_ast = lowered(
        "class A {\n  toString(): string {\n    return \"A\";\n  }\n}\nclass D extends A {\n  t(): string {\n    return super.toString();\n  }\n}\nfunction main(): string { return new D().t(); }\n",
    );
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::SuperMethodCall { .. }))
    );
}

#[test]
fn a_method_over_a_bases_bodyless_optional_method_is_upstreams_form() {
    let typed_ast = lowered(
        "class O {\n  m?(): number;\n  call(): number {\n    return this.m?.() ?? -1;\n  }\n}\nclass P extends O {\n  m(): number {\n    return 2;\n  }\n}\nfunction main(): number { return new P().call() + new P().m(); }\n",
    );
    let o = class(&typed_ast, "O");
    assert!(
        o.fields
            .iter()
            .any(|field| field.name.name == "m" && field.method_signature)
    );
    assert!(
        class(&typed_ast, "P")
            .methods
            .iter()
            .any(|method| method.name.name == "m")
    );
}

#[test]
fn this_of_a_static_method_or_accessor_is_its_class_where_every_class_it_runs_on_reads_the_same() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static get p(): number {\n    return this.s + 10;\n  }\n  static m(): number {\n    return this.s + this.p + this.k();\n  }\n  static k(): number {\n    return 100;\n  }\n}\nclass D extends B {}\nfunction main(): number {\n  return B.m() + D.m();\n}\n",
    );
    // `this.s` in `p` and `m`, `B.s`.
    assert!(global_reads_of(&typed_ast, &mangle::static_member(&main_of("B"), "s")) >= 2);
    assert!(calls_of(&typed_ast, &mangle::static_member(&main_of("B"), "k")) >= 1);
    // With no subclass, a static field written through `this` is the
    // class's.
    lowered(
        "class B {\n  static count: number = 0;\n  static inc(): number {\n    this.count++;\n    this.count += 1;\n    return this.count;\n  }\n}\nfunction main(): number { return B.inc(); }\n",
    );
}

#[test]
fn a_static_field_written_through_a_subclass_is_the_subclasss_own_property() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n}\nclass D extends B {\n  static {\n    this.s = 20;\n  }\n}\nclass E extends D {}\nclass F extends B {}\nfunction main(): number {\n  E.s++;\n  D.s -= 1;\n  const x = (E.s = 100);\n  return B.s + D.s + E.s + F.s + x;\n}\n",
    );
    let d = main_of("D");
    let getter = mangle::static_member(&d, "s#<own>#<get>");
    let setter = mangle::static_member(&d, "s#<own>#<set>");
    let e_getter = mangle::static_member(&main_of("E"), "s#<own>#<get>");
    assert!(has_function(&typed_ast, &getter));
    assert!(has_function(&typed_ast, &setter));
    assert!(has_function(&typed_ast, &e_getter));
    // `D`'s own: a value and whether it is present, `false` where `D` is
    // defined.
    let present = mangle::static_member(&d, "s#<present>");
    let value = mangle::static_member(&d, "s#<own>");
    for global in [&present, &value] {
        assert!(typed_ast.globals.iter().any(|g| g.mangled_name == *global));
        assert!(typed_ast.rebindable_globals.contains_key(global));
    }
    assert!(stmts(&typed_ast).iter().any(|s| matches!(s,
        TypedStmtKind::AssignGlobal { mangled, value, .. }
            if *mangled == present
                && matches!(typed_ast.try_expr(*value).unwrap().kind, TypedExprKind::Boolean(false)))));
    assert!(
        class(&typed_ast, "D")
            .static_methods
            .contains_key("s#<own>#<get>")
    );
    // `F`, written through by none, reads `B.s` as it is.
    assert!(!has_function(
        &typed_ast,
        &mangle::static_member(&main_of("F"), "s#<own>#<get>")
    ));
    // `E`'s getter reads `D`'s own where `E` has none.
    assert!(calls_of(&typed_ast, &getter) >= 2);
}

#[test]
fn a_static_method_a_write_names_is_held_in_a_static_field() {
    let typed_ast = lowered_writing_methods(
        "class C {\n  static k: number = C.sm();\n  static sm(): number {\n    return 1;\n  }\n}\nclass D extends C {}\nfunction main(): number {\n  const before = C.sm;\n  D.sm = (): number => 3;\n  C.sm = (): number => 2;\n  return C.sm() + D.sm() + before();\n}\n",
        &["D.sm", "C.sm"],
    );
    let c = main_of("C");
    let field = mangle::static_member(&c, "sm");
    let function = mangle::static_member(&c, "sm#<held>");
    assert!(has_function(&typed_ast, &function));
    assert!(typed_ast.globals.iter().any(|g| g.mangled_name == field));
    // The field holds the function from where the class is defined, before
    // the initializer that calls it.
    let point = typed_ast.class_declaration_points[&c];
    let first = typed_ast
        .try_stmt(typed_ast.top_level_statements[point])
        .unwrap();
    let TypedStmtKind::AssignGlobal { mangled, value, .. } = &first.kind else {
        panic!("{first:?}");
    };
    assert_eq!(*mangled, field);
    assert!(matches!(&typed_ast.try_expr(*value).unwrap().kind,
        TypedExprKind::FunctionRef { mangled, .. } if *mangled == function));
    // A call is the field's value's.
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::CallClosure { .. }))
    );
    // Through `D`, `D`'s own property's setter.
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("D"), "sm#<own>#<set>")
    ));
}

#[test]
fn a_narrowed_this_is_a_value_twice_narrowed_and_narrowed_to_no_subclass() {
    // As an argument and a pattern's value: the narrowing of `this`.
    let typed_ast = lowered(
        "class A {\n  v: number = 1;\n  m(): number {\n    if (this instanceof B) {\n      const { v, w } = this;\n      let x = 0;\n      ({ w: x } = this);\n      return v + w + x + take(this);\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  w: number = 2;\n}\nfunction take(b: B): number {\n  return b.w;\n}\nfunction main(): number { return new B().m(); }\n",
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::Narrowed { path, .. }
            if path.root == submilli_front_end::narrowing::BindingId::This)));
    // Twice (`this & B & C`): the most derived class's instance.
    lowered(
        "class A {\n  k(): number {\n    if (this instanceof B) {\n      if (this instanceof C) {\n        const c: C = this;\n        return this.c + this.b + c.c;\n      }\n      return this.b;\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  b: number = 2;\n}\nclass C extends B {\n  c: number = 3;\n}\nfunction main(): number { return new C().k(); }\n",
    );
    // To no subclass: the receiver of its class's member as it is.
    let typed_ast = lowered(
        "interface Named {\n  label: string;\n}\nclass C {\n  x: number = 1;\n  isNamed(): this is Named {\n    return \"label\" in this;\n  }\n  k(): number {\n    if (\"z\" in this) {\n      return this.x;\n    }\n    if (this.isNamed()) {\n      this.x = 3;\n      return this.x;\n    }\n    if (this instanceof D) {\n      return this.x + 100;\n    }\n    return this.x;\n  }\n}\nclass D {\n  y: number = 2;\n}\nfunction main(): number { return new C().k(); }\n",
    );
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::Cast { .. }))
    );
}

#[test]
fn a_classs_optional_method_is_read_as_its_property_off_a_narrowed_this_or_a_tested_receiver() {
    // Through `?.` or `!`, the property's value, which a write may have
    // replaced (`own_calls`, I-387, INT-084): read by name off the
    // receiver's object view, and called with the receiver.
    let typed_ast = lowered(
        "class A {\n  m?(): number {\n    return 1;\n  }\n  t(): number {\n    if (this instanceof B) {\n      return (this.m?.() ?? 0) + this.m!();\n    }\n    return 0;\n  }\n}\nclass B extends A {}\nfunction f(w: A | undefined): number {\n  return (w?.m?.() ?? -1) + (w?.m!() ?? -2);\n}\nfunction main(): number { return new B().t() + f(new A()); }\n",
    );
    let calls = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::MethodCall { iface, member: submilli_front_end::Member::Named(name), .. } if *iface == main_of("A") && name.name == "m"))
        .count();
    assert_eq!(calls, 0);
    let reads = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "m"))
        .count();
    let passed = exprs(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(
                &e.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!((reads, passed), (4, 4));
}

#[test]
fn a_union_of_subclasses_that_redeclare_a_member_is_viewed_as_the_class_that_declares_it_first() {
    // I-333. (PRF-021, D-935: `u.x = 4` writes through the union `B | C`,
    // row `union-member-write`'s error; the tree is the same.)
    let typed_ast = lowered_writing(
        "class A {\n  x: number = 0;\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  x: number = 20;\n  m(): number {\n    return 2;\n  }\n}\nclass C extends A {\n  m(): number {\n    return 3;\n  }\n}\nfunction f(u: B | C): number {\n  u.x = 4;\n  return u.m() + u.x;\n}\nfunction main(): number { return f(new B()); }\n",
        &["u.x"],
    );
    let a = main_of("A");
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { iface, .. } if *iface == a)));
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::Cast { target_ty: Type::ClassRef { mangled, .. }, check: None, .. } if *mangled == a)));
}

#[test]
fn a_patterns_key_of_numbers_names_a_class_instances_members() {
    let typed_ast = lowered(
        "class P {\n  x: number = 1;\n  [0]: number = 5;\n}\nfunction f(p: P, k: \"x\" | 0): number {\n  const { [k]: v, 0: z } = p;\n  return v + z;\n}\nfunction main(): number { return f(new P(), 0); }\n",
    );
    let zero = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "0"))
        .count();
    assert_eq!(zero, 2);
}

#[test]
fn many_statics_written_through_subclasses_and_statics_this_lower_in_bounded_time() {
    // 200 classes in one chain, each writing the base's static through
    // itself and reading it; a static method of the base whose `this`
    // reads 200 statics, beside the 200 subclasses.
    let mut source = String::from("class K0 {\n  static s: number = 0;\n");
    for index in 0..200 {
        writeln!(source, "  static t{index}: number = {index};").unwrap();
    }
    source.push_str("  static sum(): number {\n    let n = 0;\n");
    for index in 0..200 {
        writeln!(source, "    n += this.t{index};").unwrap();
    }
    source.push_str("    return n;\n  }\n}\n");
    for index in 1..=200 {
        writeln!(source, "class K{index} extends K{} {{}}", index - 1).unwrap();
    }
    source.push_str("function main(): number {\n  let r = 0;\n");
    for index in 1..=200 {
        writeln!(source, "  K{index}.s = {index};\n  r += K{index}.s;").unwrap();
    }
    source.push_str("  return r + K0.sum();\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("K200"), "s#<own>#<get>")
    ));
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

#[test]
fn the_new_forms_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    for source in [
        "class C {\n  static m?(): number {\n    return 1;\n  }\n  static n?(): number;\n}\nfunction main(): number {\n  const s: string = C.m!();\n  return C.n?.() ?? 0;\n}\n",
        "const k = \"z\";\nclass C {\n  [k]: number = \"s\";\n}\nfunction main(): number { return new C().z; }\n",
        "class A {\n  get g(): number {\n    return 1;\n  }\n  set g(v: number) {}\n}\nclass R extends A {\n  get g(): number {\n    return \"s\";\n  }\n}\nfunction main(): number { return new R().g; }\n",
        "class A {}\nclass D extends A {\n  t(): number {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }\n",
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s + this.nope;\n  }\n}\nfunction main(): number { return B.m(); }\n",
        "class B {\n  static s: number = 1;\n}\nclass D extends B {}\nfunction main(): number {\n  D.s = \"x\";\n  return D.s;\n}\n",
        "class C {\n  static sm(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  C.sm = (): string => \"x\";\n  return C.sm();\n}\n",
        "class A {\n  v: number = 1;\n  m(): number {\n    if (this instanceof B) {\n      const { v, w } = this;\n      return v + w + this.nope;\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  w: number = 2;\n}\nfunction main(): number { return 0; }\n",
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  m(): number {\n    return 2;\n  }\n}\nclass C extends A {\n  m(): number {\n    return 3;\n  }\n}\nfunction f(u: B | C): string {\n  return u.m();\n}\nfunction main(): number { return 0; }\n",
    ] {
        assert_checker_errors_alone(source);
    }
}

#[test]
fn the_statics_the_lowering_writes_keep_apart_from_statics_named_so() {
    let typed_ast = lowered_writing_methods(
        "class C {\n  static \"sm#<held>\"(): number {\n    return 7;\n  }\n  static sm(): number {\n    return 1;\n  }\n}\nclass B {\n  static s: number = 1;\n  static \"s#<own>\"(): number {\n    return 3;\n  }\n}\nclass D extends B {\n  static \"s#<own>#<get>\"(): number {\n    return 4;\n  }\n  static \"s#<present>\"(): number {\n    return 5;\n  }\n}\nfunction main(): number {\n  C.sm = (): number => 2;\n  D.s = 6;\n  return C.sm() + C[\"sm#<held>\"]() + B[\"s#<own>\"]() + D[\"s#<own>#<get>\"]() + D[\"s#<present>\"]() + D.s;\n}\n",
        &["C.sm"],
    );
    // The held method's function past the static of its key.
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("C"), "sm#<held>#<held>")
    ));
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("C"), "sm#<held>")
    ));
    // `D`'s own property's getter past the static of its key; its present
    // global past the static of its name.
    let d = main_of("D");
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&d, "s#<own>#<get>#<own>#<get>")
    ));
    assert!(typed_ast
        .globals
        .iter()
        .any(|global| global.mangled_name == mangle::static_member(&d, "s#<present>#<present>")));
}

#[test]
fn a_static_written_through_this_of_a_subclasss_static_method_is_its_own_property() {
    let typed_ast = lowered(
        "class B {\n  static s: number = 1;\n  static v: number = 0;\n  static set p(x: number) {\n    B.v = x;\n  }\n  static get p(): number {\n    return B.v;\n  }\n  static m(): void {\n    this.p = 5;\n  }\n}\nclass D extends B {\n  static f(): void {\n    this.s = 9;\n  }\n}\nfunction main(): number {\n  D.f();\n  D.m();\n  return B.s + D.s + D.p;\n}\n",
    );
    // `this.s` of `D`'s static is `D`'s own; `this.p` of `B`'s, a setter
    // every class it runs on calls.
    assert!(
        calls_of(
            &typed_ast,
            &mangle::static_member(&main_of("D"), "s#<own>#<set>")
        ) >= 1
    );
    assert!(calls_of(&typed_ast, &mangle::static_member(&main_of("B"), "p#<set>")) >= 1);
}

/// The refusals at each guard's edge of INT-067's forms: a computed name
/// the checker does not bind (EXT-001, with the rejected CD-024, D-430),
/// and `super.toString()` of a static member (the class as a value,
/// EXT-001). (A member a union of classes declare apart with no class that
/// declares it for both lowers since INT-065, by `instanceof` of each:
/// `lowering_class_dispatch.rs`. A static method that calls through
/// `super` read as a value is the rule of row `static-method-value-this`'s
/// error: `class_rules`.)
#[test]
fn the_forms_past_each_guard_are_refused_with_their_owners() {
    for (source, at, construct) in [
        (
            "function key(): \"w\" {\n  return \"w\";\n}\nclass C {\n  [key()](): number {\n    return 4;\n  }\n}\nfunction main(): number { return 0; }",
            "[key()]",
            "the computed name `[key()]` of a member of the class `C`",
        ),
        (
            "class A {}\nclass B extends A {\n  static t(): string {\n    return super.toString();\n  }\n}\nfunction main(): number { return 0; }",
            "super.toString",
            "the call of `super.toString`, a method no class of the chain declares",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<(String, String)> = diagnostics
            .iter()
            .map(|diagnostic| {
                let start = usize::try_from(diagnostic.span.start).unwrap();
                let end = usize::try_from(diagnostic.span.end).unwrap();
                (source[start..end].to_string(), diagnostic.message.clone())
            })
            .collect();
        assert_eq!(
            found,
            [(
                at.to_string(),
                format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
            )],
            "{source}"
        );
    }
}

#[test]
fn a_long_static_method_read_as_a_value_many_times_is_walked_once() {
    // A static method of 800 statements read as a value 800 times: its
    // body is walked for `this` once (`static_method_reads_this`).
    let mut source = String::from("class C {\n  static m(): number {\n    let n = 0;\n");
    for index in 0..800 {
        writeln!(source, "    n += {index};").unwrap();
    }
    source.push_str("    return n;\n  }\n}\nfunction main(): number {\n  let r = 0;\n");
    for _ in 0..800 {
        source.push_str("  r += [C.m][0]();\n");
    }
    source.push_str("  return r;\n}\n");
    let started = std::time::Instant::now();
    lowered(&source);
    let elapsed = started.elapsed();
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

/// The first count of `program(count)` past the tree's height (the
/// lowering's limit diagnostic), with no internal failure and nothing but
/// the limit at any count, from 1,000 to 1,040.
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
fn a_narrowed_this_as_a_value_is_as_deep_as_a_narrowed_variable() {
    // The narrowing of `this` is a level of its own, as a variable's is.
    let nested = |count: usize, value: &str| {
        format!(
            "function take(b: B): number {{ return 1; }}\nconst c: boolean = true;\nclass A {{\n  m(): number {{\n    const a: A = this;\n    if ({value} instanceof B) {{\n      const v = {}take({value}){};\n      return v;\n    }}\n    return 0;\n  }}\n}}\nclass B extends A {{}}\nfunction main(): number {{ return new B().m(); }}\n",
            "c ? (".repeat(count),
            ") : 0".repeat(count)
        )
    };
    let this = height_threshold(&|count| nested(count, "this"));
    let variable = height_threshold(&|count| nested(count, "a"));
    assert_eq!(this, variable);
}

#[test]
fn a_computed_names_expression_is_as_deep_as_a_static_initializers() {
    // A computed name's statement where the class is defined is a level of
    // its own, as a static field's initializer's is.
    let chain = |count: usize, member: &str| {
        format!(
            "interface R {{\n  a: R;\n  k: \"z\";\n}}\nfunction mk(): R {{\n  const r = {{ k: \"z\" }} as R;\n  r.a = r;\n  return r;\n}}\nconst o: R = mk();\nclass C {{\n  {member}\n}}\nfunction main(): number {{ return 0; }}\n",
            member = member.replace("CHAIN", &format!("o{}.k", ".a".repeat(count)))
        )
    };
    let computed =
        height_threshold(&|count| chain(count, "[CHAIN](): number {\n    return 1;\n  }"));
    let initializer = height_threshold(&|count| chain(count, "static s: string = CHAIN;"));
    assert_eq!(computed, initializer);
}

#[test]
fn a_delete_of_a_static_through_this_of_a_static_method_with_a_subclass_is_refused() {
    // A static deleted through `this` is a static deleted (row
    // `static-field-init`, O-08 with O-77, PRF-008), in a static method and
    // its copies (`static_copies`) and in a static block alike, reported
    // once.
    for source in [
        "class B {\n  static s?: number = 1;\n  static m(): boolean {\n    return delete this.s;\n  }\n}\nclass D extends B {}\nfunction main(): number { return D.m() ? 1 : 0; }",
        "class B {\n  static s?: number = 1;\n  static {\n    delete this.s;\n  }\n}\nfunction main(): number { return 0; }",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "this compiler cannot lower the `delete` of the static field `B.s` to the runtime's typed AST yet"
            ],
            "{source}"
        );
    }
}

#[test]
fn every_statics_function_takes_a_key_no_other_does() {
    // (Rust review, round 1.) Static methods whose keys would meet past
    // instances' methods `static#<name>`, and two held methods of which one
    // is named as the other's key.
    for (source, writes) in [
        (
            "class C {\n  \"static#x\"(): number {\n    return 1;\n  }\n  \"static#x#<static>\"(): number {\n    return 2;\n  }\n  static x(): number {\n    return 3;\n  }\n  static \"x#<static>\"(): number {\n    return 4;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  return c[\"static#x\"]() + c[\"static#x#<static>\"]() + C.x() + C[\"x#<static>\"]();\n}\n",
            &[][..],
        ),
        (
            "class C {\n  static sm(): number {\n    return 1;\n  }\n  static \"sm#<held>\"(): number {\n    return 2;\n  }\n}\nfunction main(): number {\n  C.sm = (): number => 3;\n  C[\"sm#<held>\"] = (): number => 4;\n  return C.sm() + C[\"sm#<held>\"]();\n}\n",
            &["C.sm", "C[\"sm#<held>\"]"][..],
        ),
        // A written optional static method of a body: the field holds the
        // function, at the function's own type (behavior review, round 1).
        (
            "class C {\n  static n?(): number {\n    return 4;\n  }\n}\nclass D extends C {}\nfunction main(): number {\n  D.n = (): number => 9;\n  C.n = (): number => 7;\n  return C.n!() + D.n!();\n}\n",
            &["D.n", "C.n"][..],
        ),
    ] {
        let typed_ast = lowered_writing_methods(source, writes);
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
}

#[test]
fn a_this_narrowed_to_a_union_of_subclasses_is_a_value_of_their_union() {
    let typed_ast = lowered(
        "class A {\n  k = 1;\n  who(): number {\n    if (this instanceof B || this instanceof C) {\n      return h(this);\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  b = 2;\n}\nclass C extends A {\n  c = 3;\n}\nfunction h(x: B | C): number {\n  return x.k;\n}\nfunction main(): number { return new B().who(); }\n",
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::Narrowed { path, .. }
            if path.root == submilli_front_end::narrowing::BindingId::This)
        && matches!(e.ty, Type::Union(_))));
}

#[test]
fn the_round_two_forms_lower() {
    // (Both reviews, round 2.) A union whose nearest common declaring class
    // is above a class that not every part extends; a getter alone over a
    // getter alone over a pair; `this[k]` of a key of several names in a
    // static method; a static method written by a key of several names;
    // `super.s` of a static field and `super.sm()` of a held method; a
    // field and an accessor of the computed name `["constructor"]`; a
    // member of an intersection the class does not declare.
    let typed_ast = lowered(
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass A2 extends A {\n  m(): number {\n    return 2;\n  }\n}\nclass B extends A2 {\n  m(): number {\n    return 3;\n  }\n}\nclass C extends A {\n  m(): number {\n    return 4;\n  }\n}\nfunction f(u: B | C): number {\n  return u.m();\n}\nfunction main(): number { return f(new B()); }\n",
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { iface, .. } if *iface == main_of("A"))));
    // (`B`'s getter alone over `A`'s pair is row `readonly-member-view`'s
    // error, O-22, PRF-020, D-933: a program with errors, INT-026.)
    let typed_ast = lowered_beside(
        "class A {\n  get p(): number {\n    return 1;\n  }\n  set p(v: number) {}\n}\nclass B extends A {\n  get p(): number {\n    return 2;\n  }\n}\nclass C extends B {\n  get p(): number {\n    return 3;\n  }\n}\nfunction main(): number { return new C().p; }\n",
        &[("TS2415", "B", "readonly-member-view")],
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::String(text) if text == "Cannot set property p of #<C> which has only a getter")));
    lowered(
        "class A {\n  static s: number = 1;\n  static t: number = 2;\n  static r(k: \"s\" | \"t\"): number {\n    return this[k];\n  }\n}\nclass D extends A {}\nfunction main(): number { return A.r(\"s\") + D.r(\"t\"); }\n",
    );
    let typed_ast = lowered_writing_methods(
        "class C {\n  static sm(): number {\n    return 1;\n  }\n  static x: () => number = (): number => 5;\n}\nfunction w(k: \"sm\" | \"x\"): void {\n  C[k] = (): number => 2;\n}\nfunction main(): number {\n  w(\"sm\");\n  return C.sm() + C.x();\n}\n",
        &["C[k]"],
    );
    assert!(has_function(
        &typed_ast,
        &mangle::static_member(&main_of("C"), "sm#<held>")
    ));
    lowered_writing_methods(
        "class A {\n  static s: number = 1;\n  static sm(): number {\n    return 1;\n  }\n}\nclass D extends A {\n  static r(): number {\n    return super.s + super.sm();\n  }\n}\nfunction main(): number {\n  A.sm = (): number => 2;\n  D.s = 5;\n  return D.r();\n}\n",
        &["A.sm"],
    );
    let typed_ast = lowered(
        "class A {\n  [\"constructor\"]: number = 1;\n}\nclass B {\n  get [\"constructor\"](): number {\n    return 3;\n  }\n}\nfunction main(): number { return new A().constructor + new B().constructor; }\n",
    );
    assert!(
        class(&typed_ast, "A")
            .fields
            .iter()
            .any(|field| field.name.name == "constructor")
    );
    // (`D`'s `extra` is optional, as the intersection's: a required one
    // relates invariantly to it, row `writable-member-invariance`, O-21,
    // PRF-020.)
    lowered(
        "class C {\n  n: number = 1;\n}\nclass D extends C {\n  extra?: number = 7;\n}\nfunction f(x: C & { extra?: number }): number {\n  x.extra = 3;\n  return (x.extra ?? -1) + x.n;\n}\nfunction main(): number { return f(new D()); }\n",
    );
}
