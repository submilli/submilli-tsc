//! Generic classes (INT-064, D-437), through the API: a class's and a
//! method's type parameters in the declaration and its bodies, `new` at an
//! instantiation (`GenericCall` of the constructor), member calls at it
//! (`GenericMethodCall` with the method's own type arguments), a generic
//! base (`ClassExtends` with its type arguments, the base's constructor
//! taken at them), the class tables of an instance, a method's type
//! parameter that shadows its class's named apart, `instanceof` of a
//! generic class, a receiver of a union of instances viewed as one
//! instance, an element by a key of a type parameter (row
//! `class-generic-key`), a value of `this & { … }` (I-341), and the
//! refusals and bounds. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/635_*`
//! to `638_*`); these tests hold the tree's form, each guard, the refusals
//! and the bounds.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    Intrinsic, TypedClassDecl, TypedExpr, TypedExprKind, TypedStmtKind, TypedTypeDecl,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{ExprId, FileId, MangledName, Package, StmtId, Type, TypedAst, mangle};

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

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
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

/// The instance of the script's class `name` at `args`.
fn instance(name: &str, args: Vec<Type>) -> Type {
    Type::class_ref(
        Package("main".to_string()),
        name.to_string(),
        main_of(name),
        args,
    )
}

fn var(name: &str) -> Type {
    Type::TypeVar(name.to_string())
}

/// A generic class of a field, a constructor, a method of the class's
/// type parameter, a generic method and an accessor, used at two
/// instantiations, one inferred and one written.
const BOX: &str = "class B<T> {\n  v: T;\n  constructor(v: T) {\n    this.v = v;\n  }\n  get(): T {\n    return this.v;\n  }\n  size(): number {\n    return 1;\n  }\n  map<U>(f: (t: T) => U): B<U> {\n    return new B(f(this.v));\n  }\n  get w(): T {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const b = new B(1);\n  const s = new B<string>(\"a\");\n  return b.get() + s.map((x) => x.length).v + b.size() + b.w;\n}\n";

#[test]
fn a_generic_class_declares_its_type_parameters_and_its_members_name_them() {
    let typed_ast = lowered(BOX);
    let b = class(&typed_ast, "B");
    assert_eq!(b.generics.names, ["T"]);
    assert_eq!(b.fields[0].ty, var("T"));
    let constructor = b.constructor.as_ref().unwrap();
    assert_eq!(constructor.params[0].ty, var("T"));
    let get = b.methods.iter().find(|m| m.name.name == "get").unwrap();
    assert!(get.generics.names.is_empty());
    assert_eq!(get.return_type, var("T"));
    let map = b.methods.iter().find(|m| m.name.name == "map").unwrap();
    assert_eq!(map.generics.names, ["U"]);
    assert_eq!(map.return_type, instance("B", vec![var("U")]));
    // `this` in the bodies is the instance at the class's own parameter.
    let this_types: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::This))
        .map(|e| &e.ty)
        .collect();
    assert!(!this_types.is_empty());
    assert!(
        this_types
            .iter()
            .all(|ty| **ty == instance("B", vec![var("T")])),
        "{this_types:#?}"
    );
}

#[test]
fn new_of_a_generic_class_is_the_generic_call_of_its_constructor() {
    let typed_ast = lowered(BOX);
    let constructor = mangle::extend(&main_of("B"), "constructor");
    let calls: Vec<(Vec<Type>, Vec<bool>, &Type)> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                ..
            } if *mangled == constructor => {
                assert!(return_cast.is_none());
                Some((
                    type_args.clone(),
                    args.iter().map(|arg| arg.is_generic).collect(),
                    &e.ty,
                ))
            }
            _ => None,
        })
        .collect();
    // `new B(1)`, `new B<string>("a")` and the `new B(…)` of `map`'s body
    // (at `U`).
    assert!(calls.contains(&(
        vec![Type::Number],
        vec![true],
        &instance("B", vec![Type::Number])
    )));
    assert!(calls.contains(&(
        vec![Type::String],
        vec![true],
        &instance("B", vec![Type::String])
    )));
    assert!(calls.contains(&(vec![var("U")], vec![true], &instance("B", vec![var("U")]))));
    // A class of no type parameters is constructed by `Call`.
    let typed_ast =
        lowered("class P {\n  x = 1;\n}\nfunction main(): number {\n  return new P().x;\n}\n");
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Call { mangled, .. } if *mangled == mangle::extend(&main_of("P"), "constructor")
    )));
}

#[test]
fn a_member_call_at_an_instantiation_passes_the_method_s_own_type_arguments() {
    let typed_ast = lowered(BOX);
    let mut seen = Vec::new();
    for e in exprs(&typed_ast) {
        match &e.kind {
            TypedExprKind::GenericMethodCall {
                member,
                type_args,
                return_cast,
                iface,
                ..
            } => {
                assert_eq!(*iface, main_of("B"));
                let name = match member {
                    submilli_front_end::typed_ast::Member::Named(ident) => ident.name.clone(),
                    other => panic!("{other:?}"),
                };
                seen.push((name, type_args.clone(), return_cast.clone()));
            }
            TypedExprKind::MethodCall {
                member: submilli_front_end::typed_ast::Member::Named(ident),
                ..
            } => {
                seen.push((ident.name.clone(), Vec::new(), None));
            }
            _ => {}
        }
    }
    // `b.get()`: the result in the erased slot, cast to the call's type.
    assert!(seen.contains(&("get".to_string(), Vec::new(), Some(Type::Number))));
    // `s.map(…)`: the method's own type argument, not the class's.
    assert!(seen.contains(&("map".to_string(), vec![Type::Number], None)));
    // `b.size()` names no type parameter: a plain `MethodCall`.
    assert!(seen.contains(&("size".to_string(), Vec::new(), None)));
}

/// A generic base: at a type, at the subclass's own type parameter in a
/// form, and at a default; constructors taken from it.
const BASES: &str = "class Base<T> {\n  constructor(public v: T) {}\n  get(): T {\n    return this.v;\n  }\n}\nclass S extends Base<string> {}\nclass G<U> extends Base<U[]> {\n  first(): U {\n    return this.v[0];\n  }\n}\nclass Def<T = number> {\n  constructor(public d: T) {}\n}\nclass E extends Def {}\nclass L extends G<boolean> {}\nfunction main(): number {\n  const s = new S(\"x\");\n  const g = new G([1]);\n  const l = new L([true]);\n  return s.get().length + g.first() + new E(2).d + (l.first() ? 1 : 0);\n}\n";

#[test]
fn a_generic_base_is_extended_at_its_type_arguments_and_its_constructor_at_them() {
    let typed_ast = lowered(BASES);
    let s = class(&typed_ast, "S");
    let extends = s.extends.as_ref().unwrap();
    assert_eq!(extends.parent, main_of("Base"));
    assert_eq!(extends.args, [Type::String]);
    assert_eq!(s.inherited_ctor_params[0].ty, Type::String);
    let g = class(&typed_ast, "G");
    let extends = g.extends.as_ref().unwrap();
    assert_eq!(extends.args, [Type::Array(Box::new(var("U")))]);
    assert_eq!(
        g.inherited_ctor_params[0].ty,
        Type::Array(Box::new(var("U")))
    );
    // A default the clause leaves out is the checker's.
    let e = class(&typed_ast, "E");
    assert_eq!(e.extends.as_ref().unwrap().args, [Type::Number]);
    assert_eq!(e.inherited_ctor_params[0].ty, Type::Number);
    // Taken in turn: `L` takes `G`'s, which took `Base`'s.
    let l = class(&typed_ast, "L");
    assert_eq!(
        l.inherited_ctor_params[0].ty,
        Type::Array(Box::new(Type::Boolean))
    );
}

#[test]
fn an_instance_of_a_generic_class_has_its_class_tables() {
    let typed_ast = lowered(BASES);
    // `L`: an instance of each generic class of its chain, at the
    // arguments that reach it.
    let l = instance("L", Vec::new());
    let contexts: Vec<(MangledName, Vec<Type>)> = typed_ast.runtime_class_contexts[&l]
        .iter()
        .map(|context| (context.declaration.clone(), context.args.clone()))
        .collect();
    assert_eq!(
        contexts,
        [
            (main_of("G"), vec![Type::Boolean]),
            (main_of("Base"), vec![Type::Array(Box::new(Type::Boolean))]),
        ]
    );
    let Type::Object { fields, .. } = &typed_ast.runtime_class_fields[&l] else {
        panic!("{:#?}", typed_ast.runtime_class_fields);
    };
    assert_eq!(fields["v"].ty, Type::Array(Box::new(Type::Boolean)));
    // A class of no generic class in its chain has none.
    let typed_ast =
        lowered("class P {\n  x = 1;\n}\nfunction main(): number {\n  return new P().x;\n}\n");
    assert!(
        typed_ast.runtime_class_contexts[&instance("P", Vec::new())].is_empty(),
        "{:#?}",
        typed_ast.runtime_class_contexts
    );
}

#[test]
fn a_method_s_type_parameter_of_its_class_s_name_is_named_apart() {
    let source = "class B<T> {\n  constructor(public v: T) {}\n  conv<T>(t: T): T[] {\n    const out: T[] = [t];\n    return out;\n  }\n  both<U, T>(u: U, t: T): B<T> {\n    return new B(t);\n  }\n}\nfunction main(): number {\n  return new B(\"a\").conv(1)[0] + new B(true).both(\"u\", 2).v;\n}\n";
    let typed_ast = lowered(source);
    let b = class(&typed_ast, "B");
    let conv = b.methods.iter().find(|m| m.name.name == "conv").unwrap();
    assert_eq!(conv.generics.names, ["T%0"]);
    assert_eq!(conv.params[0].ty, var("T%0"));
    assert_eq!(conv.return_type, Type::Array(Box::new(var("T%0"))));
    let both = b.methods.iter().find(|m| m.name.name == "both").unwrap();
    assert_eq!(both.generics.names, ["U", "T%1"]);
    assert_eq!(both.return_type, instance("B", vec![var("T%1")]));
    // The class's own keeps its name.
    assert_eq!(b.fields[0].ty, var("T"));
    // A local of the method's type in its body.
    assert!(stmts(&typed_ast).into_iter().any(|kind| matches!(
        kind,
        TypedStmtKind::Const { ty, .. } if *ty == Type::Array(Box::new(var("T%0")))
    )));
}

#[test]
fn instanceof_of_a_generic_class_tests_it_at_unknown_type_arguments() {
    let source = "class B<T> {\n  constructor(public v: T) {}\n}\nfunction f(x: B<number> | string): number {\n  if (x instanceof B) {\n    return x.v;\n  }\n  return x.length;\n}\nfunction main(): number {\n  return f(new B(1)) + f(\"a\");\n}\n";
    let typed_ast = lowered(source);
    let classes: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstanceOf { class, .. } => Some(class),
            _ => None,
        })
        .collect();
    assert_eq!(classes, [&instance("B", vec![Type::Unknown])]);
}

#[test]
fn a_union_of_instances_of_one_generic_class_is_viewed_as_one_instance() {
    // Of the class itself at two arguments: the instance of their union.
    let source = "class B<T> {\n  constructor(public v: T) {}\n  get(): T {\n    return this.v;\n  }\n}\nfunction f(b: B<number> | B<string>): string {\n  return \"\" + b.v + b.get();\n}\nfunction main(): number {\n  return f(new B(1)).length;\n}\n";
    let typed_ast = lowered(source);
    let union = Type::union(vec![Type::Number, Type::String]);
    let views: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty,
                check: None,
                ..
            } if matches!(target_ty, Type::ClassRef { .. }) => Some(target_ty),
            _ => None,
        })
        .collect();
    assert_eq!(views.len(), 2, "{views:#?}");
    assert!(
        views
            .iter()
            .all(|ty| **ty == instance("B", vec![union.clone()]))
    );
    // Of subclasses at one argument: that instance of the base.
    let source = "class Base<T> {\n  constructor(public v: T) {}\n}\nclass S1 extends Base<number> {}\nclass S2 extends Base<number> {\n  w = 1;\n}\nfunction f(b: S1 | S2): number {\n  return b.v;\n}\nfunction main(): number {\n  return f(new S1(1));\n}\n";
    let typed_ast = lowered(source);
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty, check: None, .. }
            if *target_ty == instance("Base", vec![Type::Number])
    )));
    // A union no one instance holds by assignability (the parameter is
    // read in a contravariant place: the checker proves no part assignable
    // to the union's instance) is one class's group of a dispatch by class
    // (INT-065, I-362), viewed as the instance at the union of the
    // arguments, against which TypeScript has checked each use part by
    // part.
    let source = "class C<T> {\n  constructor(public v: T, public f: (t: T) => number) {}\n}\nfunction u(c: C<number> | C<string>): number {\n  return c.v === 1 ? 1 : 2;\n}\nfunction main(): number {\n  return u(new C<number>(1, (x) => x));\n}\n";
    let typed_ast = lowered(source);
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty, check: None, .. }
            if *target_ty == instance("C", vec![Type::union(vec![Type::Number, Type::String])])
    )));
}

#[test]
fn an_element_of_a_class_s_instance_by_a_key_of_a_type_parameter_is_read_by_name() {
    let source = "class P {\n  a: number = 1;\n  b: string = \"x\";\n}\nfunction get<K extends keyof P>(p: P, k: K): P[K] {\n  return p[k];\n}\nfunction set<K extends \"a\">(p: P, k: K, v: P[K]): void {\n  p[k] = v;\n}\nfunction main(): number {\n  const p = new P();\n  set(p, \"a\", 2);\n  return get(p, \"a\");\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<&TypedExpr> = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))
        .collect();
    assert_eq!(reads.len(), 1);
    let TypedExprKind::IndexAccess { receiver, index } = &reads[0].kind else {
        unreachable!();
    };
    assert_eq!(
        typed_ast.try_expr(*receiver).unwrap().ty,
        instance("P", Vec::new())
    );
    // The key by its name (a string).
    let key = typed_ast.try_expr(*index).unwrap();
    assert_eq!(key.ty, Type::String);
    assert!(matches!(
        key.kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            ..
        }
    ));
    assert!(
        matches!(reads[0].ty, Type::IndexedAccess { .. }),
        "{:?}",
        reads[0].ty
    );
    // The write by the key's name, of the target's type.
    assert!(stmts(&typed_ast).into_iter().any(|kind| matches!(
        kind,
        TypedStmtKind::AssignIndex {
            elem_ty: Type::IndexedAccess { .. },
            ..
        }
    )));
    // Of the class itself, a key of a bound of literals is read by name as
    // a key of several names is (`class_keys`): no element.
    let source = "class C {\n  static x = 1;\n  static y = 2;\n}\nfunction put<K extends \"x\" | \"y\">(k: K, v: number): void {\n  C[k] = v;\n}\nfunction main(): number {\n  put(\"y\", 7);\n  return C.y;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        !stmts(&typed_ast)
            .into_iter()
            .any(|kind| matches!(kind, TypedStmtKind::AssignIndex { .. }))
    );
}

#[test]
fn a_static_member_of_a_generic_class_has_its_own_type_parameters_alone() {
    // A static method of a type parameter of the class's name is no
    // method of the class's instance: its own, named as written, and a
    // closure in it lists no parameter of the class.
    let source = "class B<T> {\n  static n = 0;\n  static of<T>(t: T): B<T> {\n    const ts = [t].map((x) => x);\n    return new B(ts[0]);\n  }\n  constructor(public v: T) {}\n  twice(): T[] {\n    return [this.v].map((x) => x);\n  }\n}\nfunction main(): number {\n  return B.of(1).v + B.of<number>(2).twice()[0];\n}\n";
    let typed_ast = lowered(source);
    let of = typed_ast
        .functions
        .iter()
        .find(|function| function.mangled_name == mangle::static_member(&main_of("B"), "of"))
        .unwrap();
    assert_eq!(of.generics.names, ["T"]);
    let runtime_generics: Vec<&Vec<String>> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Closure {
                runtime_generics, ..
            } => Some(runtime_generics),
            _ => None,
        })
        .collect();
    // The static's closure lists its function's `T`, the instance
    // method's the class's.
    assert_eq!(
        runtime_generics,
        [&vec!["T".to_string()], &vec!["T".to_string()]]
    );
    // A static call of the generic static passes its type arguments.
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::GenericCall { mangled, type_args, .. }
            if *mangled == mangle::static_member(&main_of("B"), "of") && *type_args == [Type::Number]
    )));
}

#[test]
fn an_element_of_this_by_a_key_of_a_type_parameter_is_written_by_name() {
    // `this[k] = v` and `this[k]` of a `K extends "x" | "y"` (the key
    // of a type parameter has no literal of its own, which the scan of
    // the statics' writes reads no name of).
    let source = "class S {\n  x = 1;\n  y = 2;\n  pick<K extends \"x\" | \"y\">(k: K): number {\n    return this[k];\n  }\n  put<K extends \"x\" | \"y\">(k: K, v: number): void {\n    this[k] = v;\n  }\n}\nfunction main(): number {\n  const s = new S();\n  s.put(\"y\", 7);\n  return s.pick(\"y\");\n}\n";
    let typed_ast = lowered(source);
    assert!(
        stmts(&typed_ast)
            .into_iter()
            .any(|kind| matches!(kind, TypedStmtKind::AssignIndex { .. }))
    );
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))
    );
}

#[test]
fn a_value_of_this_and_an_object_type_reads_the_class_s_members() {
    // I-341: a member of `this & { … }`, called and read, in a class and
    // a generic one, and `in` over a union with it.
    // (Each class declares the optional `extra` its `this` is held at, row
    // `optional-member-width`, O-33, PRF-020.)
    let source = "class P {\n  v = 1;\n  extra?: number;\n  m(): number {\n    return 2;\n  }\n  c(): number {\n    const u: this & { extra?: number } = this;\n    return u.m() + u.v + (u.extra ?? 0);\n  }\n  d(): number {\n    const u: (this & { extra?: number }) | { w: string } = this;\n    return \"m\" in u ? u.m() : 0;\n  }\n}\nclass B<T> {\n  extra?: number;\n  constructor(public v: T) {}\n  c(): T {\n    const u: this & { extra?: number } = this;\n    return u.v;\n  }\n}\nfunction main(): number {\n  return new P().c() + new P().d() + new B(1).c();\n}\n";
    lowered(source);
}

#[test]
fn what_generic_classes_do_not_lower_is_refused_with_its_owner() {
    // A base of other type arguments than its parameters is the pin's
    // TS2314 or TS2315, under a suppression directive too (which hides
    // nothing): it covers the class.
    for (source, error) in [
        (
            "class Base2<T> {\n  constructor(public v: T) {}\n}\n// @ts-ignore\nclass S4 extends Base2<number, string> {}\nfunction main(): number { return 0; }",
            "Generic type 'Base2<T>' requires 1 type argument(s).",
        ),
        (
            "class N {}\n// @ts-ignore\nclass S3 extends N<number> {}\nfunction main(): number { return 0; }",
            "Type 'N' is not generic.",
        ),
        (
            "class Base2<T> {\n  constructor(public v: T) {}\n}\n// @ts-ignore\nclass S2 extends Base2 {}\nfunction main(): number { return 0; }",
            "Generic type 'Base2<T>' requires 1 type argument(s).",
        ),
    ] {
        assert_eq!(messages(source), [error, IGNORED], "{source}");
    }
    // The class itself by a key of a type parameter whose bound is no
    // union of its statics' names (`keyof typeof C` holds `prototype`):
    // the read's type is the class's value's (row `class-values`,
    // EXT-001).
    let source = "class C {\n  static x = 1;\n}\nfunction all<K extends keyof typeof C>(k: K): unknown {\n  return C[k];\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        [not_lowered("the type `(typeof C)[K]`")],
        "{source}"
    );
}

#[test]
fn a_generic_class_lowers_in_a_program_with_errors_with_the_checker_s_alone() {
    // INT-026: the checker's error, none of the lowering's own.
    let source = "class B<T> {\n  constructor(public v: T) {}\n  bad(): number {\n    const n: number = this.v;\n    return n;\n  }\n  get(): T {\n    return this.v;\n  }\n}\nfunction main(): number {\n  const b = new B<number>(\"x\");\n  return b.get();\n}\n";
    let found = messages(source);
    assert_eq!(
        found,
        [
            "Type 'T' is not assignable to type 'number'.".to_string(),
            "Argument of type 'string' is not assignable to parameter of type 'number'."
                .to_string(),
        ]
    );
}

#[test]
fn a_union_of_the_ends_of_a_long_chain_of_generic_bases_is_viewed_in_bounded_time() {
    // A union of the chain's last two classes reads a member of its
    // first: the view follows each part's chain of bases once
    // (`instance_of_class`). (A chain's classes cost the lowering more
    // than linear time of their own, the class tables and the static
    // copies' subclasses: I-361, HRD-002; the chain is short enough for
    // that.)
    let count = 300;
    let mut source = String::from("class C0<T> {\n  constructor(public v: T) {}\n}\n");
    for index in 1..count {
        let previous = index - 1;
        writeln!(source, "class C{index}<T> extends C{previous}<T> {{}}").unwrap();
    }
    let last = count - 1;
    let before = count - 2;
    write!(
        source,
        "class X extends C{last}<number> {{}}\nclass Y extends C{before}<number> {{}}\nfunction f(u: X | Y): number {{\n  return u.v;\n}}\nfunction main(): number {{\n  return f(new X(1));\n}}\n"
    )
    .unwrap();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty, check: None, .. }
            if *target_ty == instance("C0", vec![Type::Number])
    )));
}

#[test]
fn a_pattern_of_a_union_of_class_instances_reads_through_the_declaring_class() {
    // A field taken apart from a union of instances is read through the
    // view of the class that declares it, as its read by name is: in a
    // declaration, an assignment pattern and a loop's.
    let source = "class A<T> {\n  constructor(public v: T) {}\n}\nclass B extends A<number> {}\nclass C extends A<number> {\n  w = 1;\n}\nfunction f(x: B | C): number {\n  const { v } = x;\n  let w = 0;\n  ({ v: w } = x);\n  let s = 0;\n  for (const { v: u } of [x]) {\n    s += u;\n  }\n  return v + w + s;\n}\nfunction main(): number {\n  return f(new C(1));\n}\n";
    let typed_ast = lowered(source);
    let views = exprs(&typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(
                &e.kind,
                TypedExprKind::Cast { target_ty, check: None, .. }
                    if *target_ty == instance("A", vec![Type::Number])
            )
        })
        .count();
    assert_eq!(views, 3);
    // A union no one instance holds by assignability is read as by name
    // (I-362, INT-065): viewed as the instance at the union of the
    // arguments.
    let source = "class C<T> {\n  constructor(public v: T, public f: (t: T) => number) {}\n}\nfunction u(c: C<number> | C<string>): number {\n  const { v } = c;\n  return v === 1 ? 1 : 2;\n}\nfunction main(): number {\n  return u(new C<number>(1, (x) => x));\n}\n";
    let typed_ast = lowered(source);
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty, check: None, .. }
            if *target_ty == instance("C", vec![Type::union(vec![Type::Number, Type::String])])
    )));
}

#[test]
fn a_method_a_generic_key_may_name_is_called_tested_or_written_but_not_kept() {
    // Called at once (with its receiver) and tested: lowered.
    let source = "class C {\n  x = 1;\n  m(): number {\n    return this.x + 10;\n  }\n  n(): number {\n    return this.x + 20;\n  }\n}\nfunction call<K extends \"m\" | \"n\">(c: C, k: K): number {\n  return c[k]();\n}\nfunction test<K extends keyof C>(c: C, k: K): boolean {\n  return typeof c[k] === \"function\";\n}\nfunction main(): number {\n  return call(new C(), \"m\") + (test(new C(), \"x\") ? 1 : 0);\n}\n";
    lowered(source);
    // Kept as a value (JavaScript's unbound method, D-433): refused as by
    // name. Written, the instance's own property over the method, as by
    // name (CD-022 (2)): the element's write by the key.
    let source = "class C {\n  x = 1;\n  m(): number {\n    return this.x;\n  }\n}\nfunction get<K extends keyof C>(c: C, k: K): C[K] {\n  return c[k];\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the method `m` of the class `C` read as a value"
        )]
    );
    let source = "class C {\n  x = 1;\n  m(): number {\n    return this.x;\n  }\n}\nfunction put<K extends keyof C>(c: C, k: K, v: C[K]): void {\n  c[k] = v;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = lowered_writing_methods(source, &["c[k]"]);
    assert!(
        stmts(&typed_ast)
            .iter()
            .any(|kind| matches!(kind, TypedStmtKind::AssignIndex { .. }))
    );
    // A bound of fields alone reads and writes by name.
    let source = "class C {\n  x = 1;\n  y = 2;\n  m(): number {\n    return 0;\n  }\n}\nfunction swap<K extends \"x\" | \"y\">(c: C, k: K, v: number): number {\n  const old = c[k];\n  c[k] = v;\n  return old;\n}\nfunction main(): number {\n  return swap(new C(), \"y\", 5);\n}\n";
    lowered(source);
}

#[test]
fn super_of_a_generic_method_passes_its_type_arguments() {
    // `SuperMethodCall.type_args` (CD-026, SUB-2501): the call's type
    // arguments, written or inferred, one per type parameter of the
    // method's own; in a generic method, its own type parameter.
    let type_args = |source: &str| -> Vec<Vec<Type>> {
        let typed_ast = lowered(source);
        exprs(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::SuperMethodCall { type_args, .. } => Some(type_args.clone()),
                _ => None,
            })
            .collect()
    };
    for (call, result, expected) in [
        ("super.id<number>(5)", "number", vec![Type::Number]),
        // (TypeScript infers the literal's type for a type parameter that
        // is the result's own type, `id<5>(5)`.)
        (
            "super.id(5)",
            "number",
            vec![Type::NumberLiteral(LiteralF64(5.0))],
        ),
        ("super.id<string>(\"s\")", "string", vec![Type::String]),
        (
            "super[\"id\"](true)",
            "boolean",
            vec![Type::BooleanLiteral(true)],
        ),
    ] {
        let source = format!(
            "class A {{\n  id<U>(u: U): U {{\n    return u;\n  }}\n}}\nclass B extends A {{\n  w(): {result} {{\n    return {call};\n  }}\n}}\nfunction main(): number {{\n  new B().w();\n  return 0;\n}}\n"
        );
        assert_eq!(type_args(&source), [expected], "{source}");
    }
    // Two type parameters, and the caller's own type parameter passed on.
    let source = "class A {\n  pair<T, U>(a: T, b: U): [T, U] {\n    return [a, b];\n  }\n}\nclass B extends A {\n  w<V>(v: V): [V, string] {\n    return super.pair(v, \"s\");\n  }\n}\nfunction main(): number {\n  return new B().w(1)[0];\n}\n";
    assert_eq!(
        type_args(source),
        [vec![Type::TypeVar("V".to_string()), Type::String]]
    );
    // A method of no type parameter of its own passes none, and a written
    // type argument there is the checker's error (TS2558), which the
    // lowering adds nothing to.
    let source = "class A {\n  one(): number {\n    return 1;\n  }\n}\nclass B extends A {\n  w(): number {\n    return super.one();\n  }\n}\nfunction main(): number {\n  return new B().w();\n}\n";
    assert_eq!(type_args(source), [Vec::<Type>::new()]);
    assert_eq!(
        messages(&source.replace("super.one()", "super.one<number>()")),
        ["Expected 0 type arguments, but got 1."]
    );
    // (Under a suppression directive, which hides nothing, the same
    // error covers the call, as every call's.)
    assert_eq!(
        messages(&source.replace(
            "return super.one();",
            "// @ts-ignore\n    return super.one<number>();"
        )),
        ["Expected 0 type arguments, but got 1.", IGNORED]
    );
    // In a field's initializer, a constructor, a getter and an arrow of a
    // method, and of a type parameter with a default: the default where
    // the call writes none (parity `888_super_generic_method_calls.ts`
    // runs them).
    let source = "class A {\n  same<T>(x: T): T {\n    return x;\n  }\n  dflt<T = string>(x?: T): number {\n    return x === undefined ? 1 : 2;\n  }\n}\nclass B extends A {\n  f = super.same<number>(3);\n  n: number;\n  constructor() {\n    super();\n    this.n = super.same<number>(4);\n  }\n  get g(): string {\n    return super.same<string>(\"g\");\n  }\n  arrow(): number {\n    const run = (): number => super.same<number>(5);\n    return run();\n  }\n  d(): number {\n    return super.dflt() * 10 + super.dflt<number>(1);\n  }\n}\nfunction main(): number {\n  return new B().d();\n}\n";
    assert_eq!(
        type_args(source),
        [
            vec![Type::Number],
            vec![Type::Number],
            vec![Type::String],
            vec![Type::Number],
            vec![Type::String],
            vec![Type::Number],
        ]
    );
    // A method of the class's type parameters alone is called through
    // `super` (the instance passes them).
    let source = "class A<T> {\n  constructor(public v: T) {}\n  get(): T {\n    return this.v;\n  }\n}\nclass B extends A<number> {\n  w(): number {\n    return super.get();\n  }\n}\nfunction main(): number {\n  return new B(1).w();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::SuperMethodCall { .. }))
    );
}

#[test]
fn a_static_read_by_a_key_of_a_type_parameter_is_of_its_bound_s_statics_types() {
    let source = "class C {\n  static x = 1;\n  static y = 2;\n}\nfunction r<K extends \"x\" | \"y\">(k: K): number {\n  return C[k] + 1;\n}\nfunction inc<K extends \"x\" | \"y\">(k: K): void {\n  C[k] += 1;\n}\nfunction main(): number {\n  inc(\"y\");\n  return r(\"y\");\n}\n";
    let typed_ast = lowered(source);
    // The read is the chain of the statics' globals by the key's name, at
    // the bound's constraint, `number`.
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::Sequence { .. }) && e.ty == Type::Number)
    );
}

#[test]
fn an_element_by_a_generic_key_in_an_optional_chain_lowers() {
    let source = "class D {\n  a = 5;\n}\nclass C {\n  a = 1;\n  b = 2;\n  d: D = new D();\n  next: C | null = null;\n  pick<K extends \"a\" | \"b\">(k: K): number {\n    return this.next?.[k] ?? -1;\n  }\n}\nfunction g<K extends \"a\" | \"b\">(c: C | undefined, k: K): number {\n  const v = c?.[k];\n  return v === undefined ? 0 : v;\n}\nfunction h<K extends \"a\">(c: C | undefined, k: K): number {\n  return c?.d[k] ?? -1;\n}\nfunction main(): number {\n  return g(new C(), \"b\") + h(undefined, \"a\") + new C().pick(\"a\");\n}\n";
    let typed_ast = lowered(source);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::IndexAccess { .. })
                && matches!(&e.ty, Type::Union(members) if members.contains(&Type::Undefined)))
    );
}

#[test]
fn a_union_of_a_class_and_its_this_reads_the_class_s_members() {
    // Of a class and of a generic class: the instance itself, no view.
    let source = "class B {\n  v = 2;\n  pick(o: B | this): number {\n    return o.v;\n  }\n}\nclass G<T> {\n  constructor(public v: T) {}\n  pick(o: G<T> | this): T {\n    return o.v;\n  }\n}\nfunction main(): number {\n  return new B().pick(new B()) + new G(1).pick(new G(1));\n}\n";
    lowered(source);
}

#[test]
fn a_base_s_constructor_past_the_type_limits_is_the_limit_s_failure() {
    // Each class doubles its base's parameter (`[T, T]`): the constructor
    // a class takes from its base is past the type limits at a depth, a
    // limit, not an internal failure.
    let mut source = String::from("class C0<T> {\n  constructor(public v: T) {}\n}\n");
    for index in 1..40 {
        let previous = index - 1;
        writeln!(source, "class C{index}<T> extends C{previous}<[T, T]> {{}}").unwrap();
    }
    source.push_str("function main(): number {\n  return 0;\n}\n");
    let found = messages(&source);
    assert!(!found.is_empty());
    assert!(
        found
            .iter()
            .all(|message| !message.contains("internal") && message.contains("compiler limit")),
        "{found:?}"
    );
}

#[test]
fn a_pattern_of_a_union_the_read_by_name_views_not_is_read_as_before() {
    // Classes that do not all extend the declaring class (unrelated,
    // siblings each declaring the field), a class and another's `this`,
    // and a field a class of the global scope declares: as the read by
    // name, through the declaring class's view where every part reads the
    // field from one declaration, and by class otherwise (`instanceof` of
    // each, INT-065, D-444; the base read those by name of the union,
    // which upstream's codegen failed on until `a9c910fb`: row
    // `class-union-pattern`).
    let source = "class A {\n  s = 1;\n  a = 0;\n}\nclass B {\n  s = 2;\n  b = 0;\n}\nclass Base0 {\n  v = 0;\n}\nclass S1 extends Base0 {\n  s = 1;\n}\nclass S2 extends Base0 {\n  s = 2;\n}\nclass E1 extends Error {\n  a = 1;\n}\nclass E2 extends Error {\n  b = 2;\n}\nclass Q {\n  v = 2;\n  q = 0;\n}\nclass P {\n  v = 1;\n  pick(o: Q | this): number {\n    const { v } = o;\n    return v;\n  }\n}\nfunction g(xs: (A | B)[]): number {\n  let t = 0;\n  for (const { s } of xs) {\n    t += s;\n  }\n  return t;\n}\nfunction h(x: S1 | S2): number {\n  const { s, v } = x;\n  return s + v;\n}\nfunction e(x: E1 | E2): number {\n  const { message } = x;\n  return message.length;\n}\nfunction main(): number {\n  return g([new A(), new B()]) + h(new S1()) + e(new E1(\"m\")) + new P().pick(new Q());\n}\n";
    let typed_ast = lowered(source);
    // `v` of `S1 | S2` and `message` of `E1 | E2` through their declaring
    // classes' views; `s` of the siblings and of `A | B`, and `v` of `Q |
    // this`, by class: an `instanceof` of each class but the last (`this`,
    // `P`'s instance, is the checker's first part of `Q | this`).
    let tests: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstanceOf { class, .. } => Some(class),
            _ => None,
        })
        .collect();
    for class in ["A", "S1", "P"] {
        assert!(
            tests
                .iter()
                .any(|ty| matches!(ty, Type::ClassRef { name, .. } if name == class)),
            "{class}: {tests:#?}"
        );
    }
    let views: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty,
                check: None,
                ..
            } if matches!(target_ty, Type::ClassRef { .. }) => Some(target_ty),
            _ => None,
        })
        .collect();
    assert!(
        views.contains(&&instance("Base0", Vec::new())),
        "{views:#?}"
    );
    assert!(
        views
            .iter()
            .any(|ty| matches!(ty, Type::ClassRef { name, .. } if name == "Error")),
        "{views:#?}"
    );
    // (No read by name of a union of classes' instances is left.)
    assert!(!exprs(&typed_ast).into_iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::FieldAccess { receiver, .. }
            if matches!(&typed_ast.try_expr(*receiver).unwrap().ty, Type::Union(members)
                if members.iter().all(|member| matches!(member, Type::ClassRef { .. })))
    )));
}

#[test]
fn a_method_by_a_generic_key_is_refused_on_every_route_of_an_element() {
    // Read through an intersection with the instance and an optional
    // chain.
    for (source, construct) in [
        (
            "class C {\n  a = 1;\n  m(): number {\n    return this.a;\n  }\n}\nfunction get<K extends keyof C>(c: C & { z?: number }, k: K) {\n  return c[k];\n}\nfunction main(): number { return 0; }",
            "the method `m` of the class `C` read as a value",
        ),
        (
            "class C {\n  a = 1;\n  m(): number {\n    return this.a;\n  }\n}\nfunction get<K extends keyof C>(c: C | undefined, k: K) {\n  return c?.[k];\n}\nfunction main(): number { return 0; }",
            "the method `m` of the class `C` read as a value",
        ),
    ] {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
    // An assignment pattern's target writes it, as `=` does (CD-022 (2)).
    lowered_writing_methods(
        "class C {\n  a = 1;\n  m(): number {\n    return this.a;\n  }\n}\nfunction f<K extends keyof C>(c: C, k: K, v: C[K]) {\n  [c[k]] = [v];\n}\nfunction main(): number { return 0; }",
        &["c[k]"],
    );
}

#[test]
fn a_static_by_a_key_of_a_bound_of_one_name_is_read_and_written() {
    let source = "class S {\n  static x = 1;\n  static y = \"a\";\n}\nfunction get<K extends \"x\">(k: K): number {\n  return S[k];\n}\nfunction put<K extends \"x\">(k: K, v: number): void {\n  S[k] = v;\n}\nfunction main(): number {\n  put(\"x\", 5);\n  return get(\"x\");\n}\n";
    lowered(source);
}

#[test]
fn a_key_of_a_bound_of_one_field_s_name_reads_by_name_beside_a_method() {
    // The bound names the field alone: no method of the class is the
    // key's, so the read and the write are by name.
    let source = "class C {\n  x = 1;\n  m(): number {\n    return 2;\n  }\n}\nfunction g<K extends \"x\">(c: C, k: K): number {\n  c[k] = 5;\n  return c[k];\n}\nfunction main(): number {\n  return g(new C(), \"x\");\n}\n";
    lowered(source);
}

#[test]
fn a_key_of_a_circular_bound_is_no_internal_failure() {
    // `K extends K` (the pin's TS2313) has no base constraint: the key may
    // name any member, the method among them, read and written, and the
    // pin rejects the access (TS2536), which covers it; a directive hides
    // neither (row `suppression-directives`). So a key of no constraint at
    // all: its write is what the error covers, no element of the instance
    // by name (found by PRF-002: the validator rejected the tree of the
    // write, an internal failure).
    let circular = "Type parameter 'K' has a circular constraint.";
    let unindexed = "Type 'K' cannot be used to index type 'C'.";
    for body in [
        "// @ts-ignore\n  c[k] = 1;",
        "// @ts-ignore\n  const v = c[k];",
    ] {
        let source = format!(
            "class C {{\n  x = 1;\n  m(): number {{\n    return 2;\n  }}\n}}\n// @ts-ignore\nfunction f<K extends K>(c: C, k: K): void {{\n  {body}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [circular, unindexed, IGNORED, IGNORED],
            "{source}"
        );
    }
    for body in ["c[k] = 1;", "const v = c[k];"] {
        let source = format!(
            "class C {{\n  x = 1;\n  m(): number {{\n    return 2;\n  }}\n}}\nfunction f<K>(c: C, k: K): void {{\n  {body}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        assert_eq!(messages(&source), [unindexed], "{source}");
    }
}

#[test]
fn a_static_by_a_key_of_a_circular_bound_is_no_internal_failure() {
    // The class itself and a static's `this` by a key of `K extends K`
    // (the pin's TS2313, under a suppression directive): no names of the
    // bound, refused, read and written, with no internal failure.
    for body in [
        "// @ts-ignore\n    C[k] = 1;",
        "// @ts-ignore\n    const v = C[k];",
        "// @ts-ignore\n    this[k] = 1;",
        "// @ts-ignore\n    const v = this[k];",
    ] {
        let source = format!(
            "class C {{\n  static x = 1;\n  static y = 2;\n  // @ts-ignore\n  static f<K extends K>(k: K): void {{\n    {body}\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let found = messages(&source);
        assert!(
            found
                .iter()
                .all(|message| !message.contains("internal") && !message.contains("panicked")),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn a_pattern_of_this_and_an_object_type_reads_the_class_s_fields_by_name() {
    // I-341's value taken apart: an own and an inherited field, the
    // refinement's, and in a loop.
    // (Each class declares the optional `extra` its `this` is held at, row
    // `optional-member-width`, O-33, PRF-020.)
    let source = "class A {\n  a = 3;\n}\nclass P extends A {\n  v = 1;\n  extra?: number;\n  c(): number {\n    const u: this & { extra?: number } = this;\n    const { v, a, extra } = u;\n    let s = 0;\n    for (const { v: w } of [u, u]) {\n      s += w;\n    }\n    return v + a + (extra ?? 0) + s;\n  }\n}\nfunction main(): number {\n  return new P().c();\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<&str> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { name, .. } => Some(name.name.as_str()),
            _ => None,
        })
        .collect();
    assert!(reads.contains(&"v") && reads.contains(&"a"), "{reads:?}");
}

#[test]
fn a_field_of_a_global_base_read_through_a_refined_instance_lowers() {
    // `u.message` of a `this & { … }` of a class extending `Error`, of a
    // class and of a generic one: the global class's field, by name.
    // (Each class declares the optional `extra` its `this` is held at, row
    // `optional-member-width`, O-33, PRF-020.)
    let source = "class E extends Error {\n  extra?: number;\n  c(): number {\n    const u: this & { extra?: number } = this;\n    return u.message.length;\n  }\n}\nclass G<T> extends Error {\n  extra?: number;\n  constructor(public v: T) {\n    super(\"g\");\n  }\n  c(): number {\n    const u: this & { extra?: number } = this;\n    return u.message.length;\n  }\n}\nfunction main(): number {\n  return new E(\"abc\").c() + new G(1).c();\n}\n";
    lowered(source);
}

#[test]
fn a_method_a_key_of_a_bound_of_no_literal_may_name_is_refused() {
    // A bound with a part of no literal (`keyof (C & Record<string,
    // number>)` is `string | number`) may name any member: the class's
    // method among them, refused read (written, the instance's own
    // property, CD-022 (2)).
    let source = "class C {\n  a = 1;\n  m(): number {\n    return 2;\n  }\n}\ntype R = C & Record<string, number>;\nfunction f<K extends keyof R>(c: R, k: K): boolean {\n  const v = c[k];\n  return v !== undefined;\n}\nfunction g<K extends keyof R>(c: R, k: K, v: R[K]): void {\n  c[k] = v;\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the method `m` of the class `C` read as a value"
        ),]
    );
}

#[test]
fn a_field_of_a_global_base_written_through_a_refined_instance_lowers() {
    // The write and the compound write of `u.message`, the only uses of
    // the field through the class: each notes the field of the class.
    // (Each class declares the optional `extra` its `this` is held at, row
    // `optional-member-width`, O-33, PRF-020.)
    for write in ["u.message = \"zz\";", "u.message += \"!\";"] {
        let source = format!(
            "class P extends Error {{\n  extra?: number;\n  c(): number {{\n    const u: this & {{ extra?: number }} = this;\n    {write}\n    return 0;\n  }}\n}}\nfunction show(e: Error): string {{\n  return e.message;\n}}\nfunction main(): number {{\n  const p = new P(\"abc\");\n  p.c();\n  return show(p).length;\n}}\n"
        );
        lowered(&source);
    }
}
