//! The unreached and narrowed `this` forms INT-086 left (INT-090, D-539),
//! through the API: a member, a key or a pattern of a `this` in a branch no
//! value reaches that no one class reads, its values tested as any object,
//! cast or passed where only the intersection fits, and a `delete` of a
//! member a subclass declares as a method or an accessor (I-448); a pattern
//! or `satisfies` of a `this` narrowed to parts of no class (I-450); a
//! field typed by its class's `this` read through `?.` (I-451): the tree's
//! form, the refusals left, programs with errors and the bounds. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/785_*` to `788_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic's text in `source` and its message.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message)
        })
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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn class_name(ty: &Type) -> String {
    match ty {
        Type::ClassRef { name, .. } => name.clone(),
        other => format!("{other:?}"),
    }
}

/// The classes the tree narrows a `this` to (`Narrowed` of `This`).
fn this_narrowed_to(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed {
                source, cast_info, ..
            } if matches!(expr(typed_ast, *source).kind, TypedExprKind::This) => {
                Some(class_name(&cast_info.to_ty))
            }
            _ => None,
        })
        .collect()
}

/// Each field read of `name` off a class's instance: the class's name and
/// the read's type.
fn field_reads(typed_ast: &TypedAst, name: &str) -> Vec<(String, Type)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { receiver, name: n } if n.name == name => {
                match &expr(typed_ast, *receiver).ty {
                    Type::ClassRef { name, .. } => Some((name.clone(), e.ty.clone())),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// A program whose class `C` has the member `body` (of a result of
/// `unknown`) under two narrowings of `this` to the unrelated classes
/// `Other` and `Third`, which declare `a` at two types, `x` at two types
/// one of which holds the other, and `f` of two signatures.
fn twice(body: &str) -> String {
    format!(
        "class Other {{\n  a = 1;\n  x: number | string = 1;\n  f(a: number): number {{\n    return a;\n  }}\n}}\nclass Third {{\n  a = \"x\";\n  t = 2;\n  x = 2;\n  f(a: string): number {{\n    return a.length;\n  }}\n}}\nclass X {{}}\nfunction both(o: {{ a: number; c: number }}): number {{\n  return o.a + o.c;\n}}\nclass C {{\n  c = 3;\n  m(k: \"a\" | \"t\"): unknown {{\n    if (this instanceof Other) {{\n      if (this instanceof Third) {{\n        {body}\n      }}\n    }}\n    return \"no\";\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    )
}

#[test]
fn a_member_several_parts_declare_reads_the_part_its_place_or_call_takes() {
    // `a: number` and `a: string`, `never` to TypeScript: the first part
    // whose member's type the place takes, the read of that type.
    let typed_ast = lowered(&twice("return this.a;"));
    assert_eq!(
        field_reads(&typed_ast, "a"),
        [("Other".into(), Type::Number)]
    );
    let typed_ast = lowered(&twice("const s: string = this.a;\n        return s;"));
    assert_eq!(
        field_reads(&typed_ast, "a"),
        [("Third".into(), Type::String)]
    );
    // A statement's value, a template's substitution, `typeof`'s operand:
    // any type, the first part's.
    for body in [
        "this.a;\n        return 1;",
        "return `${this.a}`;",
        "return typeof this.a;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(
            field_reads(&typed_ast, "a"),
            [("Other".into(), Type::Number)],
            "{body}"
        );
    }
    // (`void`'s and `!`'s operands too; `-`'s, an arithmetic operand, not.)
    for body in ["void this.a;\n        return 1;", "return !this.a ? 1 : 2;"] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(
            field_reads(&typed_ast, "a"),
            [("Other".into(), Type::Number)],
            "{body}"
        );
    }
    assert_eq!(located(&twice("return -this.a;")).len(), 1);
    // An operator's operand, which TypeScript relates to the other at
    // `never` (review round 2: `this.a < 3` of a `string` part would be
    // TS2365): refused (I-471).
    for body in [
        "return this.a + 1;",
        "return this.a < 3;",
        "return this.a === 1;",
    ] {
        let found = located(&twice(body));
        assert_eq!(found.len(), 1, "{body}: {found:#?}");
        assert_eq!(found[0].0, "this.a", "{body}");
    }
    // A place neither part's type fits: refused.
    let source = twice("const b: boolean = this.a;\n        return b;");
    assert_eq!(
        located(&source),
        [(
            "this.a".to_string(),
            not_lowered(
                "the member `this.a` of `this` narrowed in a branch no value reaches, which neither its class nor one class it is narrowed to has at the access's type"
            )
        )]
    );
    // A receiver, whose member TypeScript resolved at its own type, takes
    // no part's of another (`x: number | string` and `x: number |
    // boolean`, TypeScript's `number`): refused where TypeScript accepts.
    let source =
        twice("return this.x.toFixed();").replace("  x = 2;\n", "  x: number | boolean = 2;\n");
    assert_eq!(
        located(&source),
        [(
            "this.x".to_string(),
            not_lowered(
                "the member `this.x` of `this` narrowed in a branch no value reaches, which neither its class nor one class it is narrowed to has at the access's type"
            )
        )]
    );
    // `x: number | string` and `x: number`: the part that holds the
    // access's type, its member read.
    let typed_ast = lowered(&twice("const n: number = this.x;\n        return n;"));
    assert_eq!(
        field_reads(&typed_ast, "x"),
        [("Third".into(), Type::Number)]
    );
    // Two signatures: the part that declares the one the call resolved to.
    let typed_ast = lowered(&twice("return this.f(3);"));
    let called: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { receiver, .. } => {
                Some(class_name(&expr(&typed_ast, *receiver).ty))
            }
            _ => None,
        })
        .collect();
    assert_eq!(called, ["Other"]);
    let typed_ast = lowered(&twice("return this.f(\"s\");"));
    let called: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { receiver, .. } => {
                Some(class_name(&expr(&typed_ast, *receiver).ty))
            }
            _ => None,
        })
        .collect();
    assert_eq!(called, ["Third"]);
}

#[test]
fn a_key_of_several_names_reads_the_part_that_has_each() {
    // `k: "a" | "t"`: `Third` has both, the read of `string | number` (its
    // members' types), which TypeScript types `number`, where the place
    // takes it.
    let typed_ast = lowered(&twice("return this[k];"));
    let reads: Vec<String> = ["a", "t"]
        .iter()
        .flat_map(|name| field_reads(&typed_ast, name))
        .map(|(receiver, _)| receiver)
        .collect();
    assert_eq!(reads, ["Third", "Third"]);
    // A place that takes TypeScript's `number` alone: refused.
    let source = twice("const n: number = this[k];\n        return n;");
    assert_eq!(
        located(&source),
        [(
            "this[k]".to_string(),
            not_lowered(
                "the member `this[k]` of `this` narrowed in a branch no value reaches, by a key that names no one member"
            )
        )]
    );
    // A key whose names no one part has: refused so too.
    let source = twice("return this[k];").replace("  a = \"x\";\n", "");
    assert_eq!(
        located(&source),
        [(
            "this[k]".to_string(),
            not_lowered(
                "the member `this[k]` of `this` narrowed in a branch no value reaches, by a key that names no one member"
            )
        )]
    );
}

/// A program whose class `C` (of `j`) has the member `body` (of a result
/// of `number`) under a narrowing of `this` to the unrelated `Other` (of
/// `k` and `z`).
fn once(body: &str) -> String {
    format!(
        "class Other {{\n  k = 1;\n  z = 3;\n}}\nclass C {{\n  j = 2;\n  m(): number {{\n    if (this instanceof Other) {{\n      {body}\n    }}\n    return 5;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    )
}

#[test]
fn a_pattern_of_names_of_several_candidates_reads_each_off_its_own() {
    // The class's `j` off the instance, `Other`'s `k` off `this` viewed as
    // `Other`; a default, a rest (whose member is read at the class's
    // instance, `Omit<C & Other, …>`), an assignment's pattern.
    for body in [
        "const { j, k } = this;\n      return j + k;",
        "const { j, k = 7, ...rest } = this;\n      return j + k + rest.z;",
        "let j = 0;\n      let k = 0;\n      ({ j, k } = this);\n      return j + k;",
    ] {
        let typed_ast = lowered(&once(body));
        // (The pattern's value is the instance; the view is of the held
        // value, no `Narrowed` of `this`.)
        assert!(this_narrowed_to(&typed_ast).is_empty(), "{body}");
        let reads: Vec<(String, Type)> = ["j", "k"]
            .iter()
            .flat_map(|name| field_reads(&typed_ast, name))
            .collect();
        assert!(
            reads.contains(&("C".to_string(), Type::Number))
                && reads.contains(&("Other".to_string(), Type::Number)),
            "{body}: {reads:?}"
        );
    }
    // A name the class and the part declare at two types (TypeScript's
    // `never`): refused.
    let source = once("const { j, k } = this;\n      return k;")
        .replace("  k = 1;\n", "  k = 1;\n  j = \"s\";\n");
    assert_eq!(
        located(&source),
        [(
            "this".to_string(),
            not_lowered(
                "a pattern of `this` narrowed in a branch no value reaches, whose names no one class has"
            )
        )]
    );
}

#[test]
fn a_value_of_several_parts_is_the_instance_where_any_object_or_the_cast_takes_it() {
    // `in`'s right operand and `typeof`'s operand: the instance as it is
    // (no view of `this`; the inner test's operand and nothing else).
    for body in [
        "return \"a\" in this;",
        "return typeof this === \"object\";",
        "return (this as object) instanceof X;",
        "const o = { k: this as C };\n        return o.k.c;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(this_narrowed_to(&typed_ast), ["Other"], "{body}");
    }
    // A cast to a part's class, and `satisfies`, view it as that part.
    for body in [
        "return (this satisfies Other).a;",
        "return (this as Third).t;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(this_narrowed_to(&typed_ast).len(), 2, "{body}");
    }
    // A cast to what no candidate is (the intersection of the parts):
    // refused.
    assert_eq!(
        located(&twice(
            "const o = this as Other & Third;\n        return o.t;"
        )),
        [(
            "this".to_string(),
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
    );
}

#[test]
fn a_place_only_the_intersection_fits_is_the_part_checked_as_the_place() {
    // `both(o: { a: number; c: number })` of `this & Other` (`c` the
    // class's, `a` `Other`'s): `this` viewed as `Other`, then checked as
    // the place's type.
    let source = once("return both(this);").replace(
        "class C {",
        "function both(o: { k: number; j: number }): number {\n  return o.k + o.j;\n}\nclass C {",
    );
    let typed_ast = lowered(&source);
    let casts: Vec<(String, bool)> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast { value, check, .. }
                if matches!(
                    expr(&typed_ast, *value).kind,
                    TypedExprKind::Narrowed { .. }
                ) =>
            {
                Some((class_name(&expr(&typed_ast, *value).ty), check.is_some()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(casts, [("Other".to_string(), true)]);
    // A place whose type the back end does not test (a class's instance
    // in a union): refused.
    let source = once("return take(this);").replace(
        "class C {",
        "class Y {\n  w = 1;\n}\nfunction take(y: { k: number; j: number } | Y): number {\n  return 0;\n}\nclass C {",
    );
    assert_eq!(
        located(&source),
        [(
            "this".to_string(),
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
    );
    // A place the tree has no type of (an array pattern's implied element
    // `{ k: any; j: any }`): refused by the value's construct.
    assert_eq!(
        located(&once("const [{ k, j }] = [this];\n      return k + j;")),
        [(
            "this".to_string(),
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
    );
    // A place of a class's instance no candidate is: refused.
    let source = once("return take(this);").replace(
        "class C {",
        "class Y {\n  k = 1;\n  j = 2;\n}\nfunction take(y: Y): number {\n  return y.k;\n}\nclass C {",
    );
    let found = located(&source);
    assert_eq!(
        found,
        [(
            "this".to_string(),
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
    );
}

#[test]
fn a_delete_of_a_subclass_s_method_or_accessor_removes_an_own_property_alone() {
    // The method's and the getter's subclasses read as the rest: one group
    // of the own property's view; a field's subclass keeps its group.
    let source = "class C {\n  isZ(): this is { z?: number } {\n    return true;\n  }\n  t(): boolean {\n    if (this.isZ()) {\n      return delete this.z;\n    }\n    return false;\n  }\n}\nclass D extends C {\n  z(): number {\n    return 1;\n  }\n}\nclass E extends C {\n  get z(): number {\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let deletes: Vec<Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::DeleteField { receiver, .. } => {
                Some(expr(&typed_ast, *receiver).ty.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(deletes.len(), 1, "{deletes:?}");
    assert!(matches!(deletes[0], Type::Object { .. }), "{deletes:?}");
    let with_field = source.replace(
        "function main",
        "class F extends C {\n  z?: number = 4;\n}\nfunction main",
    );
    let typed_ast = lowered(&with_field);
    let deletes = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::DeleteField { .. }))
        .count();
    assert_eq!(deletes, 2);
    // A required field's subclass stays refused (row
    // `narrowed-this-member-write`).
    let required = source.replace(
        "function main",
        "class G extends C {\n  z = 4;\n}\nfunction main",
    );
    let found = located(&required);
    assert_eq!(
        found,
        [(
            "delete this.z".to_string(),
            not_lowered(
                "the `delete` of `this.z` of `this` narrowed, which the class `G` declares required"
            )
        )]
    );
}

/// A program whose class `C` (of `a` and `j`) has the member `body` (of a
/// result of `string`) under two `in` guards of `this`, and a guard of an
/// interface.
fn guarded(body: &str) -> String {
    format!(
        "interface I {{\n  i: number;\n}}\nfunction isI(x: object): x is I {{\n  return \"i\" in x;\n}}\nclass C {{\n  a = 1;\n  j = 2;\n  m(): string {{\n    {body}\n    return \"3\";\n  }}\n}}\nclass D extends C {{\n  y = 5;\n  q = 6;\n  i = 9;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    )
}

#[test]
fn a_pattern_of_a_this_narrowed_to_parts_of_no_class_reads_the_class_s_fields() {
    // I-450: the class's `a` read by name off the value held at
    // TypeScript's type; the parts' names off it too. An internal failure
    // at the base.
    for body in [
        "if (\"y\" in this && \"q\" in this) {\n      let a = 0;\n      ({ a } = this);\n      return String(a);\n    }",
        "if (\"y\" in this) {\n      let a = 0;\n      ({ a } = this);\n      return String(a);\n    }",
        "if (\"y\" in this && \"q\" in this) {\n      const { a, y } = this;\n      return String(a) + String(y);\n    }",
        "if (\"y\" in this && isI(this)) {\n      const { a, i } = this;\n      return String(a) + i;\n    }",
        "if (\"y\" in this && \"q\" in this) {\n      return String((this satisfies C).a) + String((this satisfies C).y);\n    }",
        "if (\"y\" in this) {\n      const { a, ...rest } = this;\n      return String(a + rest.j);\n    }",
    ] {
        let typed_ast = lowered(&guarded(body));
        assert!(
            field_reads(&typed_ast, "a")
                .iter()
                .all(|(_, ty)| *ty == Type::Number),
            "{body}"
        );
    }
}

#[test]
fn a_reached_intersection_of_two_classes_keeps_its_pattern_route() {
    // Two class parts are no class refined by parts of no class
    // (`refined_class`): the pattern's route of the base.
    lowered(
        "class Other {\n  k = 1;\n}\nclass C {\n  j = 2;\n}\nfunction f(v: C & Other): number {\n  const { j, k } = v;\n  return j + k;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
}

#[test]
fn a_field_typed_by_its_class_s_this_reads_through_an_optional_chain() {
    // I-451: lowered at the base; kept.
    lowered(
        "class C {\n  v = 1;\n  p: this | undefined = undefined;\n  m(): number {\n    return (this.p?.v ?? 3) + (this.p?.p?.v ?? 3);\n  }\n}\nfunction main(): number {\n  return new C().m();\n}\n",
    );
}

#[test]
fn the_constructs_lower_in_a_program_with_errors() {
    // The checker's error alone (INT-026): the lowering adds none.
    for construct in [
        twice(
            "return String(this.a) + String(this[k]) + this.f(3) + both(this) + String(\"a\" in this);",
        ),
        once("const { j, k, ...rest } = this;\n      return j + k + rest.z;"),
        guarded(
            "if (\"y\" in this && \"q\" in this) {\n      let a = 0;\n      ({ a } = this);\n      return String(a);\n    }",
        ),
    ] {
        let source = format!("const bad: number = \"x\";\n{construct}");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
        assert_eq!(
            messages,
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
}

#[test]
fn per_name_patterns_and_keys_of_many_names_lower_in_bounded_time() {
    // A class of 1,000 fields and a part of 1,000 others; a pattern of all
    // 2,000 names of an unreached `this`, and a key of 1,000 names: each
    // name looked up in each candidate once.
    let mut source = String::from("class Other {\n");
    for index in 0..1000 {
        writeln!(source, "  o{index} = {index};").unwrap();
    }
    source.push_str("}\ntype K =");
    for index in 0..1000 {
        write!(source, " | \"o{index}\"").unwrap();
    }
    source.push_str(";\nclass C {\n");
    for index in 0..1000 {
        writeln!(source, "  c{index} = {index};").unwrap();
    }
    source.push_str("  m(k: K): unknown {\n    if (this instanceof Other) {\n      const {");
    for index in 0..1000 {
        write!(source, " c{index}, o{index},").unwrap();
    }
    source.push_str(" } = this;\n      return [c0, o0, this[k]];\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn a_satisfies_around_this_is_the_value_of_its_place() {
    // (Review round 1.) The `satisfies`'s place decides the view, not the
    // asserted type: a `Third` place takes the `Third` part.
    let typed_ast = lowered(&twice(
        "const t: Third = this satisfies Other;\n        return t.t;",
    ));
    assert_eq!(this_narrowed_to(&typed_ast), ["Other", "Third"]);
    let source = twice("return take(this satisfies object);").replace(
        "class C {",
        "function take(t: Third): number {\n  return t.t;\n}\nclass C {",
    );
    let typed_ast = lowered(&source);
    assert_eq!(this_narrowed_to(&typed_ast), ["Other", "Third"]);
    // A pattern's value under `satisfies` or `!`: one candidate, per name,
    // a rest, an assignment; and a reached `this` narrowed to parts of no
    // class (I-450).
    for body in [
        "const { k } = this satisfies Other;\n      return k;",
        "const { j, k } = this satisfies Other;\n      return j + k;",
        "const { j, k } = (this satisfies C)!;\n      return j + k;",
        "const { j, k, ...rest } = this satisfies C;\n      return j + k + rest.z;",
        "let j = 0;\n      let k = 0;\n      ({ j, k } = this satisfies C);\n      return j + k;",
    ] {
        lowered(&once(body));
    }
    lowered(&guarded(
        "if (\"y\" in this && \"q\" in this) {\n      let b = 0;\n      const { a, y } = this satisfies C;\n      ({ a: b } = this satisfies object);\n      return String(a) + String(y) + b;\n    }",
    ));
}

#[test]
fn a_call_reads_the_part_of_the_signature_it_resolved_to() {
    // (Review round 1.) `f(a: number)` is assignable to the intersection
    // of it and `f(a: number | string)` (parameters are bivariant); the
    // call of a string resolved to the second's.
    let source = twice("return this.f(\"sss\");").replace(
        "  f(a: string): number {\n    return a.length;\n  }",
        "  f(a: number | string): number {\n    return 1;\n  }",
    );
    let typed_ast = lowered(&source);
    let called: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { receiver, .. }
            | TypedExprKind::GenericMethodCall { receiver, .. } => {
                Some(class_name(&expr(&typed_ast, *receiver).ty))
            }
            _ => None,
        })
        .collect();
    assert_eq!(called, ["Third"]);
}

#[test]
fn a_pattern_name_of_an_object_or_function_type_reads_its_part() {
    // (Review round 1.) The member's type instantiated by the part's
    // `this` is identical to TypeScript's, not the same type.
    for (member, body) in [
        ("o = { q: 1 };", "const { o } = this;\n      return o.q;"),
        (
            "fn = (n: number) => n;",
            "const { fn } = this;\n      return fn(1);",
        ),
        (
            "o = { q: 1 };",
            "const { j, o: { q } } = this;\n      return j + q;",
        ),
    ] {
        let source = once(body).replace("  z = 3;\n", &format!("  z = 3;\n  {member}\n"));
        lowered(&source);
    }
}

#[test]
fn a_cast_typescript_rejects_adds_no_error_of_the_lowering() {
    // (Review round 1.) TS2352 alone (INT-026): no candidate the cast's
    // type takes, the one part's view.
    let (_, diagnostics) = typecheck_to_typed_ast(
        &once("return (this as X).x;").replace("class C {", "class X {\n  x = 1;\n}\nclass C {"),
        FILE,
    );
    let codes: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(codes.len(), 1, "{codes:?}");
    assert!(codes[0].starts_with("Conversion of type"), "{codes:?}");
}

#[test]
fn a_checked_value_views_the_part_of_an_unrelated_class() {
    // (Review round 1.) A subclass's part is no view whose class test stops
    // any value: the unrelated `Other`'s, in either order of the guards.
    for guards in [
        "this instanceof Sub && this instanceof Other",
        "this instanceof Other && this instanceof Sub",
    ] {
        let source = format!(
            "class Other {{\n  k = 1;\n}}\nfunction need(o: {{ k: number; s: number; j: number }}): number {{\n  return o.k;\n}}\nclass C {{\n  j = 2;\n  m(): number {{\n    if ({guards}) {{\n      return need(this);\n    }}\n    return 5;\n  }}\n}}\nclass Sub extends C {{\n  s = 4;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let checked: Vec<String> = exprs(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::Cast {
                    value,
                    check: Some(_),
                    ..
                } => Some(class_name(&expr(&typed_ast, *value).ty)),
                _ => None,
            })
            .collect();
        assert_eq!(checked, ["Other"], "{guards}");
    }
}

#[test]
fn a_parameter_s_default_pattern_of_a_narrowed_this_reads_as_a_declaration_s() {
    // (Reviews, rounds 1 and 2; I-472.) After two `in` guards, of a
    // subclass's instance, and of an unreached `this` of one candidate's or
    // several's names: lowered (internal failures at the base).
    lowered(&guarded(
        "if (\"y\" in this && \"q\" in this) {\n      const g = ({ a, y } = this) => String(a) + String(y);\n      return g();\n    }",
    ));
    lowered(&once(
        "const g = ({ j, k } = this) => j + k;\n      return g();",
    ));
    lowered(&once("const g = ({ k } = this) => k;\n      return g();"));
    lowered(
        "class C {\n  j = 2;\n  m(): number {\n    if (this instanceof Sub) {\n      const g = ({ s } = this) => s;\n      return g();\n    }\n    return 5;\n  }\n}\nclass Sub extends C {\n  s = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // An annotated parameter takes its annotation's values: no view of the
    // parameter as the default's instance (review round 3).
    let typed_ast = lowered(
        "class C {\n  j = 2;\n  m(): number {\n    if (this instanceof Sub) {\n      const g = ({ s }: { s: number } = this) => s;\n      return g({ s: 40 }) + g();\n    }\n    return 5;\n  }\n}\nclass Sub extends C {\n  s = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // (The parameter is narrowed once its default ran, less `undefined`,
    // never to the class.)
    let as_class = exprs(&typed_ast)
        .into_iter()
        .filter(|e| match &e.kind {
            TypedExprKind::Narrowed { source, .. } => {
                matches!(
                    expr(&typed_ast, *source).kind,
                    TypedExprKind::LocalRef { .. }
                ) && matches!(e.ty, Type::ClassRef { .. })
            }
            _ => false,
        })
        .count();
    assert_eq!(as_class, 0);
}

#[test]
fn a_member_its_class_and_a_part_declare_reads_what_typescript_resolved() {
    // (Review round 2.) A call resolved to the part's signature calls the
    // part's method; a read the class's type does not hold (`never`) reads
    // the part whose type the place takes.
    let typed_ast = lowered(
        "class Other {\n  a = \"x\";\n  f(a: string): number {\n    return a.length;\n  }\n}\nclass C {\n  a = 1;\n  f(a: number): number {\n    return a;\n  }\n  m(): unknown {\n    if (this instanceof Other) {\n      const s: string = this.a;\n      return this.f(\"s\") + s + this.f(1);\n    }\n    return \"no\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let calls: Vec<String> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall { receiver, .. } => {
                Some(class_name(&expr(&typed_ast, *receiver).ty))
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["Other", "C"]);
    assert_eq!(
        field_reads(&typed_ast, "a"),
        [("Other".into(), Type::String)]
    );
}

#[test]
fn an_assignment_pattern_of_this_under_a_non_null_or_after_commas_holds_its_view() {
    // (Review round 2.) An unreached `this!`, a subclass's `this!`, a comma's
    // right operand after one `in` guard, a subclass's and an unreached
    // part's: internal failures at the base.
    lowered(&once("let k = 0;\n      ({ k } = this!);\n      return k;"));
    let comma = |source: String| source.replace("class C {", "function f(): void {}\nclass C {");
    lowered(&comma(once("const { k } = (f(), this);\n      return k;")));
    lowered(
        "function f(): void {}\nclass C {\n  j = 2;\n  n(): number {\n    if (this instanceof Sub) {\n      let s = 0;\n      ({ s } = this!);\n      const { s: t } = (f(), this);\n      return s + t;\n    }\n    return 7;\n  }\n}\nclass Sub extends C {\n  s = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    lowered(&comma(guarded(
        "if (\"y\" in this) {\n      let a = 0;\n      let y: unknown = 0;\n      ({ a, y } = (f(), this));\n      return String((this satisfies C)!.y) + a + String(y);\n    }",
    )));
}
