//! The class members the contract's forms express (INT-066, D-424),
//! through the API: static accessors (functions of the tree, listed with
//! the class's static methods), static blocks (statements where the class
//! is declared), `this` of a static block or a static field's initializer
//! (the class), a static method read as a value (its `FunctionRef`),
//! optional methods, literal computed names, keys of several names and
//! keys that are no literal (of an instance and of a class), receivers
//! no one class's instance is (a union of subclasses' instances viewed as
//! their base's, an intersection, a narrowed `this`), `super.x` of a field
//! written, and a `super(…)` in a `for` loop's head. What INT-067 owns is
//! refused with that owner. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/604_*`
//! to `610_*`); these tests hold the tree's form and the refusals.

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

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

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
        .unwrap_or_else(|| panic!("no class {name}: {:#?}", typed_ast.types))
}

fn main_of(name: &str) -> MangledName {
    mangle::package_symbol("main", name)
}

/// The function of the tree `mangled`.
fn has_function(typed_ast: &TypedAst, mangled: &MangledName) -> bool {
    typed_ast
        .functions
        .iter()
        .any(|function| &function.mangled_name == mangled)
}

/// How many calls of `mangled` the tree has.
fn calls_of(typed_ast: &TypedAst, mangled: &MangledName) -> usize {
    exprs(typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::Call { mangled: m, .. } if m == mangled))
        .count()
}

const STATIC_ACCESSORS: &str = "class T {\n  static c: number = 20;\n  static get f(): number {\n    return T.c + 1;\n  }\n  static set f(v: number) {\n    T.c = v;\n  }\n  static \"f#<get>\"(): number {\n    return 2;\n  }\n}\nclass K extends T {}\nfunction main(): number {\n  T.f = 3;\n  T.f += 1;\n  const old = T.f++;\n  [T.f] = [5];\n  return T.f + old + K.f + T[\"f#<get>\"]();\n}\n";

#[test]
fn a_static_accessors_halves_are_functions_of_the_class_its_reads_and_writes_call() {
    let typed_ast = lowered(STATIC_ACCESSORS);
    let t = class(&typed_ast, "T");
    // Each half's name is no static's a source writes: the method named
    // `f#<get>` has its own (`mangle` escapes a name's `#`, SUB-2639).
    let getter = common::marked_static(&main_of("T"), "f#<get>");
    let written = mangle::static_member(&main_of("T"), "f#<get>");
    assert_ne!(written, getter);
    assert!(has_function(&typed_ast, &written));
    let setter = common::marked_static(&main_of("T"), "f#<set>");
    assert!(has_function(&typed_ast, &getter) && has_function(&typed_ast, &setter));
    // The class's static methods are those the source declares, by name.
    let methods: Vec<&String> = t.static_methods.keys().collect();
    assert_eq!(methods, ["f#<get>"]);
    // No accessor of the instance's, no field of the entry.
    assert!(t.accessors.is_empty() && t.fields.is_empty());
    // Reads: `T.f += 1`, `T.f++`, the final `T.f` and `K.f`; writes: `=`,
    // `+=`, `++` and the pattern's.
    assert_eq!(calls_of(&typed_ast, &getter), 4);
    assert_eq!(calls_of(&typed_ast, &setter), 4);
    // `K.f` reads `T`'s getter at `K`.
    let at_k: Vec<&MangledName> = typed_ast.inherited_static_receivers.values().collect();
    assert_eq!(at_k, [&main_of("K")]);
    // Each write is the setter's call statement.
    let setter_statements = stmts(&typed_ast)
        .iter()
        .filter(|kind| {
            matches!(kind, TypedStmtKind::Expr(call)
                if matches!(&typed_ast.try_expr(*call).unwrap().kind,
                    TypedExprKind::Call { mangled, args, .. } if *mangled == setter && args.len() == 1))
        })
        .count();
    assert_eq!(setter_statements, 4);
}

const STATIC_BLOCKS: &str = "class C {\n  static a: number = 1;\n  static {\n    C.a += this.a;\n  }\n  static b: number = this.a + 1;\n  static {\n    const t = this.m();\n    this.a = t;\n  }\n  static m(): number {\n    return 7;\n  }\n}\nclass D extends C {\n  static d: number = this.b;\n}\nfunction main(): number {\n  return C.a + C.b + D.d;\n}\n";

#[test]
fn a_static_block_runs_where_the_class_is_declared_and_its_this_is_the_class() {
    let typed_ast = lowered(STATIC_BLOCKS);
    let a = mangle::static_member(&main_of("C"), "a");
    let b = mangle::static_member(&main_of("C"), "b");
    let d = mangle::static_member(&main_of("D"), "d");
    let defined = |class: &str| common::marked_static(&main_of(class), "#<defined>");
    // C's top-level statements in the order of the source: `a`'s
    // initializer, a block, `b`'s, a block, then its outer binding, which
    // `main` reads (I-425); then D's `d` and its outer binding.
    let kinds: Vec<String> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == a => "a".to_string(),
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == b => "b".to_string(),
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == d => "d".to_string(),
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == defined("C") => {
                "C defined".to_string()
            }
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == defined("D") => {
                "D defined".to_string()
            }
            TypedStmtKind::Block(_) => "block".to_string(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        ["a", "block", "b", "block", "C defined", "d", "D defined"]
    );
    // `this.a` reads `C.a`'s global and `this.m()` calls `C.m`; no `This`.
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::This))
    );
    assert_eq!(
        calls_of(&typed_ast, &mangle::static_member(&main_of("C"), "m")),
        1
    );
    // `this.b` of `D`'s initializer is `C.b` read at `D`.
    let at_d: Vec<&MangledName> = typed_ast.inherited_static_receivers.values().collect();
    assert_eq!(at_d, [&main_of("D")]);
}

#[test]
fn a_static_method_read_as_a_value_is_its_function() {
    let typed_ast = lowered(
        "class M {\n  static twice(x: number): number {\n    return x * 2;\n  }\n}\nclass N extends M {}\nfunction main(): number {\n  const f = M.twice;\n  const g = N.twice;\n  return [1].map(M[\"twice\"])[0] + f(1) + g(2);\n}\n",
    );
    let twice = mangle::static_member(&main_of("M"), "twice");
    let references: Vec<ExprId> = (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .filter(|id| {
            matches!(&typed_ast.try_expr(*id).unwrap().kind,
                TypedExprKind::FunctionRef { mangled, .. } if *mangled == twice)
        })
        .collect();
    assert_eq!(references.len(), 3);
    // `N.twice` is read at `N`.
    let at_n: Vec<(&ExprId, &MangledName)> = typed_ast.inherited_static_receivers.iter().collect();
    assert_eq!(at_n.len(), 1);
    assert!(references.contains(at_n[0].0) && at_n[0].1 == &main_of("N"));
}

#[test]
fn an_optional_method_is_called_and_a_bodyless_one_is_a_field_no_initializer_sets() {
    let typed_ast = lowered_writing_methods(
        "class S {\n  area?(): number {\n    return 4;\n  }\n  hook?(): string;\n  name: string = \"s\";\n}\nfunction main(): number {\n  const s = new S();\n  s.hook = (): string => \"h\";\n  return (s.area?.() ?? 0) + (s.area!() ?? 0) + (s.hook?.() ?? \"\").length;\n}\n",
        &["s.hook"],
    );
    let s = class(&typed_ast, "S");
    let hook = s.fields.iter().find(|f| f.name.name == "hook").unwrap();
    assert!(hook.method_signature && hook.optional && hook.initializer.is_none());
    assert_eq!(
        s.fields
            .iter()
            .map(|f| f.name.name.as_str())
            .collect::<Vec<_>>(),
        ["hook", "name"]
    );
    assert_eq!(
        s.methods
            .iter()
            .map(|m| m.name.name.as_str())
            .collect::<Vec<_>>(),
        ["area"]
    );
    // `s.area?.()` and `s.area!()` read the property's value, which a write
    // may have replaced (`own_calls`, I-387, INT-084), and call it with the
    // receiver: no call of the method by name.
    let area_calls = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::MethodCall { member: submilli_front_end::Member::Named(name), .. } if name.name == "area"))
        .count();
    let area_reads = exprs(&typed_ast)
        .iter()
        .filter(
            |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "area"),
        )
        .count();
    assert_eq!((area_calls, area_reads), (0, 2));
}

#[test]
fn a_members_computed_name_of_a_literal_is_its_name() {
    let typed_ast = lowered(
        "class C {\n  [\"comp\"]: number = 1;\n  [1](): number {\n    return 2;\n  }\n  [-1]: number = 3;\n  [`t`]: number = 4;\n  static [\"s\"]: number = 5;\n}\nfunction main(): number {\n  const c = new C();\n  return c.comp + c[1]() + c[-1] + c.t + C.s;\n}\n",
    );
    let c = class(&typed_ast, "C");
    let fields: Vec<&str> = c.fields.iter().map(|f| f.name.name.as_str()).collect();
    assert_eq!(fields, ["comp", "-1", "t"]);
    assert_eq!(c.methods[0].name.name, "1");
    assert!(c.static_fields.contains_key("s"));
}

#[test]
fn an_element_by_a_key_of_several_names_tests_the_keys_name() {
    let typed_ast = lowered(
        "class P {\n  x: number = 1;\n  y: number = 2;\n  static s: number = 3;\n  static t: number = 4;\n}\nfunction f(p: P, k: \"x\" | \"y\", sk: \"s\" | \"t\"): number {\n  p[k] = 5;\n  P[sk] += 1;\n  return p[k] + P[sk];\n}\nfunction main(): number {\n  return f(new P(), \"x\", \"s\");\n}\n",
    );
    // The reads: a chain of one test each, `x` then `y` untested.
    let tests = exprs(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Ternary { then_, .. }
                if matches!(&typed_ast.try_expr(*then_).unwrap().kind,
                    TypedExprKind::FieldAccess { name, .. } if name.name == "x"))
        })
        .count();
    assert_eq!(tests, 1);
    // The writes: an `if` of the key's name, a store in each block.
    let ifs = stmts(&typed_ast)
        .iter()
        .filter(|kind| {
            matches!(
                kind,
                TypedStmtKind::If {
                    else_block: Some(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!(ifs, 2);
    let s = mangle::static_member(&main_of("P"), "s");
    let t = mangle::static_member(&main_of("P"), "t");
    let written: Vec<&MangledName> = stmts(&typed_ast)
        .iter()
        .filter_map(|kind| match kind {
            TypedStmtKind::AssignGlobal { mangled, .. } if *mangled == s || *mangled == t => {
                Some(mangled)
            }
            _ => None,
        })
        .collect();
    // (Each static's initializer, then the write's two stores.)
    assert_eq!(written.len(), 4);
}

#[test]
fn a_method_by_a_key_of_one_name_and_a_static_by_a_key_that_is_no_literal_run_the_key() {
    let typed_ast = lowered(
        "class P {\n  m(): number {\n    return 1;\n  }\n  1(): number {\n    return 2;\n  }\n  static s: number = 3;\n  static sm(): number {\n    return 4;\n  }\n}\nfunction key<K>(k: K): K {\n  return k;\n}\nfunction main(): number {\n  const p = new P();\n  const mk: \"m\" = \"m\";\n  P[key<\"s\">(\"s\")] = 6;\n  return p[mk]() + p[1]() + P[key<\"s\">(\"s\")] + P[key<\"sm\">(\"sm\")]();\n}\n",
    );
    let methods: Vec<&str> = exprs(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall {
                member: submilli_front_end::Member::Named(name),
                ..
            } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(methods, ["m", "1"]);
    // The key runs before the static's read and call (`EffectThen`), and
    // before its write (held).
    let effects = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(e.kind, TypedExprKind::EffectThen { .. }))
        .count();
    assert_eq!(effects, 2);
    assert_eq!(
        calls_of(&typed_ast, &mangle::static_member(&main_of("P"), "sm")),
        1
    );
    let key = mangle::package_symbol("main", "key");
    assert!(calls_of(&typed_ast, &key) == 0, "key is generic");
}

#[test]
fn a_member_a_union_of_subclasses_inherits_is_read_through_their_bases_view() {
    // (PRF-021, D-935: `u.v = 2` writes through the union, row
    // `union-member-write`'s STC0075.)
    let typed_ast = lowered_writing(
        "class A {\n  v: number = 1;\n  m(): number {\n    return this.v;\n  }\n}\nclass B extends A {}\nclass C extends A {\n  m(): number {\n    return 3;\n  }\n}\nfunction main(): number {\n  const u = Math.random() < 2 ? new B() : new C();\n  u.v = 2;\n  return u.m() + u.v;\n}\n",
        &["u.v"],
    );
    // Each of the three uses views the union as `A`'s instance.
    let views = exprs(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::ClassRef { name, .. }, check: None, .. } if name == "A")
        })
        .count();
    assert_eq!(views, 3);
    // The call is `A`'s method, which the back end dispatches by the value.
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { iface, .. } if *iface == main_of("A"))));
}

#[test]
fn a_narrowed_this_and_an_intersection_with_an_instance_read_their_members() {
    // (`N` declares the optional `extra` its instance is held at, row
    // `optional-member-width`, O-33, PRF-020.)
    let typed_ast = lowered(
        "class A {\n  kind(): number {\n    if (this instanceof B) {\n      return this.b + this.only();\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  b: number = 2;\n  only(): number {\n    return 1;\n  }\n}\nclass N {\n  n: number = 4;\n  extra?: number;\n}\nfunction main(): number {\n  const x: N & { extra?: number } = new N();\n  x.n = 5;\n  return new B().kind() + x.n;\n}\n",
    );
    // The narrowed `this` is held and its read narrowed.
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Narrowed { .. }))
    );
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::MethodCall { iface, member: submilli_front_end::Member::Named(name), .. }
            if *iface == main_of("B") && name.name == "only")));
}

#[test]
fn super_written_of_a_field_is_the_pins_error_and_super_in_a_loops_head_runs() {
    let typed_ast = lowered(
        "class A {\n  x: number = 1;\n}\nclass B extends A {\n  constructor() {\n    for (super(); false; ) {}\n  }\n  f(): number {\n    return this.x;\n  }\n}\nfunction main(): number {\n  return new B().f();\n}\n",
    );
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::SuperCtorCall { .. }))
    );
    // A field written through `super`, by assignment or as a pattern's
    // target, is the pin's TS2855, which a suppression directive does not
    // hide (row `suppression-directives`): its errors and each directive's
    // warning, no refusal.
    let source = "class A {\n  x: number = 1;\n}\nclass B extends A {\n  f(): number {\n    // @ts-ignore\n    super.x = 2;\n    // @ts-ignore\n    [super.x] = [3];\n    return this.x;\n  }\n}\nfunction main(): number {\n  return new B().f();\n}\n";
    let error = (
        "x".to_string(),
        "Class field 'x' defined by the parent class is not accessible in the child class via super."
            .to_string(),
    );
    let warning = ("// @ts-ignore".to_string(), WARNING.to_string());
    assert_eq!(
        located(source),
        [error.clone(), error, warning.clone(), warning]
    );
}

/// What INT-067 leaves to the owners D-427 names, each a program, the text
/// its refusal is at and the construct it names: a rule's form (PRF-008),
/// the overloads (EXT-001), a class as a value (EXT-001: a held static
/// method's `this`, which its field's function runs on the class it is
/// read through, D-435), a method every object has that no class of the
/// chain declares called through `super` but `toString` (CD-021 (c),
/// EXT-001). (A `this` narrowed to no subclass, as a value and for a
/// member its class does not declare, lowers since INT-065:
/// `lowering_class_dispatch.rs`; `super`'s accessor, an own property over
/// the prototype's member and an abstract property since INT-070:
/// `lowering_class_overrides.rs`.) And the writes of a method among them
/// (row `method-slot-write`'s errors, O-192, PRF-024).
const REFUSED: [(&str, &str, &str, &[&str]); 7] = [
    (
        "class C {\n  m?(): void;\n  m?(): void {}\n}\nfunction main(): number { return 0; }",
        "m?(): void;",
        "the overloads of `m` of the class `C`",
        &[],
    ),
    (
        "class C {\n  static set w(v: number) {}\n}\nfunction main(): number {\n  const r = C.w;\n  return 0;\n}",
        "C.w",
        "the static accessor `C.w` of no getter, read",
        &[],
    ),
    (
        "class C {\n  static {\n    const k = this;\n  }\n}\nfunction main(): number { return 0; }",
        "this",
        "the class `C` read as a value",
        &[],
    ),
    (
        "class P {\n  x: number = 1;\n  m(): number {\n    return 2;\n  }\n}\nfunction f(p: P, k: \"x\" | \"m\"): unknown {\n  return p[k];\n}\nfunction main(): number { return 0; }",
        "p[k]",
        "the method `m` of the class `P` read as a value",
        &[],
    ),
    (
        "class B {\n  static s: number = 1;\n  static m(): number {\n    return this.s;\n  }\n}\nclass D extends B {\n  static s: number = 2;\n}\nfunction main(): number {\n  B.m = (): number => 7;\n  return D.m();\n}",
        "this",
        "`this` in a static member of the class `B`",
        &["B.m"],
    ),
    (
        "class A {\n  set w(v: number) {}\n}\nclass B extends A {\n  f(): number {\n    return super.w;\n  }\n}\nfunction main(): number { return 0; }",
        "super.w",
        "the accessor `super.w` of no getter, read",
        &[],
    ),
    (
        "class A {\n  n = 1;\n}\nclass B extends A {\n  f(): string {\n    return super.toJson();\n  }\n}\nfunction main(): number { return 0; }",
        "super.toJson",
        "the call of `super.toJson`, a method no class of the chain declares",
        &[],
    ),
];

#[test]
fn what_waits_for_its_owner_is_refused() {
    for (source, at, construct, writes) in REFUSED {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let diagnostics = common::without_method_writes(source, diagnostics, writes);
        let found = at_texts(source, &diagnostics);
        assert_eq!(
            found,
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
}

/// What INT-067 refused where only a suppression directive let the
/// TypeScript error run, each a program, the text the pin's error is at and
/// its message: a directive hides no error (row `suppression-directives`).
const UNDER_A_DIRECTIVE: [(&str, &str, &str); 8] = [
    (
        "class C {}\nfunction main(): number {\n  // @ts-ignore\n  C[\"nope\"] = 1;\n  return 0;\n}",
        "C[\"nope\"]",
        "Element implicitly has an 'any' type because expression of type '\"nope\"' can't be used to index type 'typeof C'.",
    ),
    (
        "class C {}\nfunction main(): number {\n  // @ts-ignore\n  C.nope = 1;\n  return 0;\n}",
        "nope",
        "Property 'nope' does not exist on type 'typeof C'.",
    ),
    (
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  // @ts-ignore\n  m?(): number;\n}\nfunction main(): number { return 0; }",
        "m",
        "Property 'm' in type 'B' is not assignable to the same property in base type 'A'.",
    ),
    (
        "class P {\n  x: number = 1;\n}\nfunction f(p: P, k: string): number {\n  // @ts-ignore\n  return p[k];\n}\nfunction main(): number { return 0; }",
        "p[k]",
        "Element implicitly has an 'any' type because expression of type 'string' can't be used to index type 'P'.",
    ),
    (
        "class A {\n  x: number = 1;\n}\nclass B extends A {\n  static g(): void {\n    // @ts-ignore\n    super.x = 3;\n  }\n}\nfunction main(): number { return 0; }",
        "x",
        "Property 'x' does not exist on type 'typeof A'.",
    ),
    (
        "class C {\n  static get r(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  // @ts-ignore\n  C.r = 2;\n  return 0;\n}",
        "r",
        "Cannot assign to 'r' because it is a read-only property.",
    ),
    (
        "abstract class C {\n  // @ts-ignore\n  static abstract x: number;\n}\nfunction main(): number { return 0; }",
        "abstract",
        "'static' modifier cannot be used with 'abstract' modifier.",
    ),
    (
        "abstract class C {\n  // @ts-ignore\n  abstract x: number = 1;\n}\nfunction main(): number { return 0; }",
        "x",
        "Property 'x' cannot have an initializer because it is marked abstract.",
    ),
];

#[test]
fn what_only_a_directive_let_run_is_the_pins_error() {
    // The pin's error covers the construct (no refusal beside it), and the
    // directive gets its warning.
    for (source, at, error) in UNDER_A_DIRECTIVE {
        assert_eq!(
            located(source),
            [
                (at.to_string(), error.to_string()),
                ("// @ts-ignore".to_string(), WARNING.to_string()),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_key_of_many_names_and_a_long_chain_of_static_accessors_lower_in_bounded_time() {
    // A key of 400 names of a class's instance, read and written; 300
    // static accessors read through a subclass each.
    let mut source = String::from("class P {\n");
    let mut names = Vec::new();
    for index in 0..400 {
        writeln!(source, "  f{index}: number = {index};").unwrap();
        names.push(format!("\"f{index}\""));
    }
    for index in 0..300 {
        writeln!(
            source,
            "  static get a{index}(): number {{\n    return {index};\n  }}"
        )
        .unwrap();
    }
    source.push_str("}\nclass Q extends P {}\n");
    writeln!(
        source,
        "function f(p: P, k: {}): number {{\n  p[k] = 1;\n  return p[k];\n}}",
        names.join(" | ")
    )
    .unwrap();
    source.push_str("function main(): number {\n  let s = f(new P(), \"f3\");\n");
    for index in 0..300 {
        writeln!(source, "  s += Q.a{index};").unwrap();
    }
    source.push_str("  return s;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert_eq!(typed_ast.inherited_static_receivers.len(), 300);
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn a_patterns_key_of_several_names_reads_a_class_instances_member_by_its_name() {
    let typed_ast = lowered(
        "class P {\n  x: number = 1;\n  y: number = 2;\n}\nfunction f(p: P, k: \"x\" | \"y\"): number {\n  const { [k]: v } = p;\n  let w = 0;\n  ({ [k]: w } = p);\n  return v + w;\n}\nfunction main(): number { return f(new P(), \"y\"); }\n",
    );
    let reads = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "x" || name.name == "y"))
        .count();
    assert_eq!(reads, 4);
}

#[test]
fn the_new_forms_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    for source in [
        "class B {\n  static get ro(): number {\n    return 5;\n  }\n}\nfunction main(): number {\n  B.ro = 1;\n  return 0;\n}\n",
        "class B {\n  static s: number = 1;\n  static t: number = 2;\n}\nfunction main(): number {\n  const k: \"s\" | \"t\" = \"s\";\n  return B[k].nope;\n}\n",
        "class B {\n  static sf: number = 2;\n  static z: number = this.nope;\n  static {\n    this.sm(\"x\");\n  }\n  static sm(x: number): number {\n    return x;\n  }\n}\nfunction main(): number { return B.z; }\n",
        "class P {\n  x: number = 1;\n  y: number = 2;\n}\nfunction f(p: P, k: \"x\" | \"y\"): number {\n  p[k] = \"s\";\n  return p[k].nope;\n}\nfunction main(): number { return 0; }\n",
        "class A {\n  v: number = 1;\n}\nclass B extends A {}\nclass C extends A {}\nfunction main(): number {\n  const u: B | C = new B();\n  u.v = \"s\";\n  return u.nope;\n}\n",
        "class A {\n  x = 1;\n}\nclass B extends A {\n  f(): void {\n    super.x = \"s\";\n  }\n}\nfunction main(): number { return 0; }\n",
        "class C {\n  static {\n    this.nope = 1;\n  }\n  static t: number = (this.nope = 1);\n}\nfunction main(): number {\n  C.nope = 2;\n  return 0;\n}\n",
    ] {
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
}

const UNION_KEYS: &str = "class A {\n  x: number = 1;\n  y: number = 2;\n  m(): number {\n    return this.x;\n  }\n}\nclass B extends A {}\nclass C extends A {\n  y: number = 20;\n}\nclass N {\n  [0]: number = 5;\n  [1]: number = 6;\n  z: number = 7;\n}\nfunction f(u: B | C, k: \"x\" | \"y\", n: N, j: 0 | 1 | \"z\"): number {\n  u[k] = 3;\n  u[k] += 1;\n  const one: \"x\" = \"x\";\n  u[one] = 4;\n  n[j] = 8;\n  return u[k] + u[one] + n[j];\n}\nfunction main(): number {\n  return f(new C(), \"y\", new N(), 0);\n}\n";

#[test]
fn a_union_of_subclasses_and_a_key_of_numbers_read_and_write_by_the_keys_name() {
    // (PRF-021, D-935: the writes through `u` are row
    // `union-member-write`'s STC0075; `n[j]` writes no union.)
    let typed_ast = lowered_writing(UNION_KEYS, &["u[k]", "u[k]", "u[one]"]);
    // Each branch of each chain views the held union as `A`'s instance.
    let views = exprs(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Cast { target_ty: Type::ClassRef { name, .. }, check: None, .. } if name == "A")
        })
        .count();
    assert!(views >= 7, "{views}");
    // A key of numbers is held by its name: ToString.
    assert!(exprs(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::IntrinsicCall {
            kind: submilli_front_end::typed_ast::Intrinsic::ToString,
            ..
        }
    )));
    let tested: Vec<&str> = exprs(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::String(name) if name == "0" || name == "1" => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert!(!tested.is_empty(), "{tested:?}");
}

#[test]
fn a_static_read_in_an_optional_chain_is_of_its_own_type() {
    let typed_ast = lowered(
        "class C {\n  static v: number = 1;\n  static get p(): number {\n    return C.v;\n  }\n  static m(): number {\n    return 7;\n  }\n}\nclass D extends C {}\nfunction main(): number {\n  const f = C?.[\"m\"];\n  return (C?.[\"p\"] ?? 0) + (D?.[\"p\"] ?? 0) + f();\n}\n",
    );
    let getter = common::marked_static(&main_of("C"), "p#<get>");
    for e in exprs(&typed_ast) {
        match &e.kind {
            TypedExprKind::Call { mangled, .. } if *mangled == getter => {
                assert_eq!(e.ty, Type::Number);
            }
            TypedExprKind::FunctionRef { .. } => {
                assert!(matches!(e.ty, Type::Function { .. }), "{:?}", e.ty);
            }
            _ => {}
        }
    }
}

#[test]
fn a_call_through_a_mapped_type_of_a_class_tests_its_method_and_a_static_blocks_this_may_be_asserted()
 {
    // `Partial<C>`'s `m` may be absent: its `?.` tests it, and `!` asserts
    // it, as of any value's member (the base's forms). (Read-only: a
    // writable `v?` relates `C`'s `v` invariantly, row
    // `writable-member-invariance`, O-21, PRF-020.)
    let typed_ast = lowered(
        "class C {\n  v: number = 1;\n  m(): number {\n    return 5;\n  }\n}\nfunction main(): number {\n  const p: Readonly<Partial<C>> = Math.random() < 2 ? {} : new C();\n  const q: Readonly<Partial<C>> = new C();\n  return (p.m?.() ?? 0) + q.m!();\n}\n",
    );
    assert!(!exprs(&typed_ast).iter().any(
        |e| matches!(&e.kind, TypedExprKind::MethodCall { iface, .. } if *iface == main_of("C"))
    ));
    // `this!` of a static block names the class.
    let typed_ast = lowered(
        "class A {\n  static s: number = 1;\n  static {\n    this!.s = this!.s + 1;\n  }\n}\nfunction main(): number { return A.s; }\n",
    );
    let s = mangle::static_member(&main_of("A"), "s");
    assert!(exprs(&typed_ast).iter().any(|e| matches!(&e.kind,
        TypedExprKind::GlobalRef { mangled, .. } if *mangled == s)));
}

#[test]
fn a_narrowed_read_through_a_static_this_a_narrowed_this_and_a_union_of_global_classes_lower() {
    for source in [
        // Through the `this` of a static block and of a static field's
        // initializer: the read held and narrowed, as `A.s`'s.
        "class A {\n  static s?: number = 1;\n  static t: number | string = 1;\n  static u: number = typeof this.t === \"number\" ? this.t : 0;\n  static {\n    if (this.s !== undefined) {\n      console.log(this.s + 1);\n    }\n    this.s = 4;\n    console.log(this.s + 1);\n  }\n}\nfunction main(): void { console.log(A.s, A.u); }\n",
        // A member of a `this` narrowed to a subclass, narrowed in turn.
        "class A {\n  kind(): number {\n    if (this instanceof B) {\n      if (this.b) {\n        return this.b + 1;\n      }\n      this.b = 3;\n      return this.b;\n    }\n    return 0;\n  }\n}\nclass B extends A {\n  b: number | undefined = 2;\n}\nfunction main(): void { console.log(new B().kind()); }\n",
    ] {
        lowered(source);
    }
    // A static getter's read, narrowed (row `getter-narrowing` rejects the
    // second one; lowered all the same).
    common::lowered_reading_unnarrowed(
        "class A {\n  static v?: number = 1;\n  static get p(): number | undefined {\n    return A.v;\n  }\n  static set p(n: number | undefined) {\n    A.v = n;\n  }\n  static {\n    this.p ??= 3;\n    if (this.p) {\n      console.log(this.p + 1);\n    }\n  }\n}\nfunction main(): void { console.log(A.v); }\n",
        FILE,
        &["this.p"],
    );
    // A member of a union of classes of the global scope. (PRF-021, D-935:
    // `e.message = "y"` writes through the union, row
    // `union-member-write`'s STC0075.)
    lowered_writing(
        "function main(): void {\n  const e: RangeError | TypeError = Math.random() > 2 ? new TypeError(\"t\") : new RangeError(\"x\");\n  e.message = \"y\";\n  console.log(e.message);\n  for (const w of [e]) {\n    console.log(w.message);\n  }\n}\n",
        &["e.message"],
    );
}

#[test]
fn an_optional_method_a_union_of_subclasses_inherits_is_read_as_its_property() {
    // Through `?.` or `!`, its property's value off the receiver's object
    // view (`own_calls`, I-387, INT-084), not the method of the class's
    // view.
    let typed_ast = lowered(
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends C {}\nclass E extends C {}\nfunction main(): void {\n  const u: D | E = Math.random() < 2 ? new D() : new E();\n  console.log(u.m?.(), u.m!());\n}\n",
    );
    let calls = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::MethodCall { iface, .. } if *iface == main_of("C")))
        .count();
    let reads = exprs(&typed_ast)
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "m"))
        .count();
    assert_eq!((calls, reads), (0, 2));
}
