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
use submilli_front_end::{ExprId, FileId, Severity, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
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

/// Row `any-ban`'s error (STC0065, PRF-015) at a read of `this` that
/// `instanceof` of a generic class narrows to `ty`, whose type arguments
/// TypeScript gives as `any` (I-035).
fn narrowed_any(ty: &str) -> String {
    format!(
        "TypeScript narrows 'this' here to '{ty}', whose 'any' is excluded from this language profile."
    )
}

/// The typed AST of `source`, whose one error is row `generic-update-write`'s
/// (O-188) at `update`, of a member that no value is of (`never`): the program
/// lowers beside it, a placeholder in place of the update.
fn updating_never(source: &str, update: &str) -> TypedAst {
    let operator = if update.contains("++") { "++" } else { "--" };
    let message = format!(
        "The result of '{operator}', of type 'number', is not assignable to the target's type 'never' in this language profile."
    );
    assert_eq!(located(source), [(update.to_string(), message)], "{source}");
    typecheck_to_typed_ast(source, FILE).0
}

/// The type [`generic`]'s `this` is narrowed to.
const GENERIC: &str = "this & Other<any>";

/// The typed AST of `source`, whose errors are row `any-ban`'s alone, one
/// at each of its `reads` of `this` narrowed to `ty` (none: a program that
/// lowers): the error covers the lowering's refusals of the reads' uses,
/// which add none.
fn banned(source: &str, ty: &str, reads: usize) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<(&str, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (&source[start..end], diagnostic.message.as_str())
        })
        .collect();
    let message = narrowed_any(ty);
    assert_eq!(
        found,
        vec![("this", message.as_str()); reads],
        "{source}\n{diagnostics:#?}"
    );
    typed_ast
}

/// The source text of each placeholder of `typed_ast` (INT-026): what an
/// error covers.
fn placeholders(source: &str, typed_ast: &TypedAst) -> Vec<String> {
    common::placeholders(typed_ast)
        .into_iter()
        .map(|span| {
            let start = usize::try_from(span.start).unwrap();
            let end = usize::try_from(span.end).unwrap();
            source[start..end].to_string()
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
            TypedExprKind::FieldAccess {
                receiver, name: n, ..
            } if n.name == name => match &expr(typed_ast, *receiver).ty {
                Type::ClassRef { name, .. } => Some((name.clone(), e.ty.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The checked uses of an unreached `this` (INT-093, D-543): each cast of
/// a `Narrowed` of `This`, with the class it views `this` as, the cast's
/// type and whether it is checked.
fn checked_uses(typed_ast: &TypedAst) -> Vec<(String, Type, bool)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } => match &expr(typed_ast, *value).kind {
                TypedExprKind::Narrowed { source, .. }
                    if matches!(expr(typed_ast, *source).kind, TypedExprKind::This) =>
                {
                    Some((
                        class_name(&expr(typed_ast, *value).ty),
                        target_ty.clone(),
                        check.is_some(),
                    ))
                }
                _ => None,
            },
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
    // An operator's operand, which TypeScript relates to the other at
    // `never` (review round 2: `this.a < 3` of a `string` part would be
    // TS2365; INT-093, I-471): the view of `this` checked at `never`,
    // TypeScript's type of the read, no part's member read; `-`'s operand
    // too, and the right operand of `+`, which its parent does not read
    // first.
    for body in [
        "return this.a + 1;",
        "return this.a < 3;",
        "return this.a === 1;",
        "return -this.a;",
        "return 1 + this.a;",
        "switch (this.a) {\n          case 1:\n            return 1;\n        }\n        return 2;",
        "return [this.a];",
        "return { p: this.a };",
        "const v = this.a;\n        return v;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(
            checked_uses(&typed_ast),
            [("Other".to_string(), Type::Never, true)],
            "{body}"
        );
        assert!(field_reads(&typed_ast, "a").is_empty(), "{body}");
    }
    // A place neither part's type fits: the use checked at the place's
    // type.
    let typed_ast = lowered(&twice("const b: boolean = this.a;\n        return b;"));
    assert_eq!(
        checked_uses(&typed_ast),
        [("Other".to_string(), Type::Boolean, true)]
    );
    // A receiver, whose member TypeScript resolved at its own type, takes
    // no part's of another (`x: number | string` and `x: number |
    // boolean`, TypeScript's `number`): the whole call, read first off
    // `this`, checked at its place's type (the method's `unknown`).
    let source =
        twice("return this.x.toFixed();").replace("  x = 2;\n", "  x: number | boolean = 2;\n");
    let typed_ast = lowered(&source);
    assert_eq!(
        checked_uses(&typed_ast),
        [("Other".to_string(), Type::Unknown, true)]
    );
    assert!(field_reads(&typed_ast, "x").is_empty());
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
    // A place that takes TypeScript's `number` alone (I-471): the use
    // checked at it; so are an operand and an argument of the key's read.
    for body in [
        "const n: number = this[k];\n        return n;",
        "return this[k] * 2;",
        "return Math.max(this[k], 1);",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(
            checked_uses(&typed_ast),
            [("Other".to_string(), Type::Number, true)],
            "{body}"
        );
    }
    // A key whose names no one part has (`t` of `Third` alone, `a` gone):
    // the use checked at the place's type.
    let source = twice("return this[k];").replace("  a = \"x\";\n", "");
    assert_eq!(
        checked_uses(&lowered(&source)),
        [("Other".to_string(), Type::Unknown, true)]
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
    // `never`, I-471): that name the view of `this` checked at `never`,
    // the others read off their own.
    let source = once("const { j, k } = this;\n      return k;")
        .replace("  k = 1;\n", "  k = 1;\n  j = \"s\";\n");
    let typed_ast = lowered(&source);
    assert_eq!(
        checked_uses(&typed_ast),
        [("Other".to_string(), Type::Never, true)]
    );
    assert!(field_reads(&typed_ast, "j").is_empty());
    assert_eq!(
        field_reads(&typed_ast, "k"),
        [("Other".to_string(), Type::Number)]
    );
    // (In an assignment pattern, and with a default, too.)
    for body in [
        "let j: never;\n      let k = 0;\n      ({ j, k } = this);\n      return k;",
        "const { j = 4, k } = this;\n      return k;",
    ] {
        let source = once(body).replace("  k = 1;\n", "  k = 1;\n  j = \"s\";\n");
        assert_eq!(checked_uses(&lowered(&source)).len(), 1, "{body}");
    }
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
    // A cast to what no candidate is (the intersection of the parts, I-471):
    // the view at the place's type (no check: TypeScript assigns the
    // instance to it).
    let typed_ast = lowered(&twice(
        "const o = this as Other & Third;\n        return o.t;",
    ));
    // (`Other & Third`, of `a: never`, which the tree writes as the
    // object of its members.)
    let uses = checked_uses(&typed_ast);
    assert!(
        matches!(uses.as_slice(), [(viewed, Type::Object { .. }, false)] if viewed == "Other"),
        "{uses:?}"
    );
    // A value of TypeScript's `this & Other & Third` with no place, held in
    // a local (`satisfies` or not), or an array's element: checked at that
    // type, which the tree writes as the classes' intersection, whose
    // members a pattern reads through the part that declares each (refused
    // at the base, round 2; I-476, INT-097).
    for body in [
        "const u = this;\n        return u.t + u.c;",
        "const u = this satisfies Other;\n        return u;",
        "for (const { x } of [this]) {\n          return x;\n        }\n        return 1;",
    ] {
        let uses = checked_uses(&lowered(&twice(body)));
        assert!(
            matches!(uses.as_slice(), [(viewed, Type::Intersection(_), true)] if viewed == "Other"),
            "{body}: {uses:?}"
        );
    }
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
    // A place of a class's instance in a union (unchecked at INT-093, when
    // the back end tested no class from a cast): checked, the class by its
    // `instanceof` (D-662, INT-120).
    let source = once("return take(this);").replace(
        "class C {",
        "class Y {\n  w = 1;\n}\nfunction take(y: { k: number; j: number } | Y): number {\n  return 0;\n}\nclass C {",
    );
    let uses = checked_uses(&lowered(&source));
    assert_eq!(uses.len(), 1);
    assert!(uses[0].2, "{uses:?}");
    // `this` as an array's element whose place is only the array pattern's
    // implied element `{ k: any; j: any }`: at its own type, TypeScript's
    // `this & Other`, which the array holds (refused at the base, I-473).
    let uses = checked_uses(&lowered(&once(
        "const [{ k, j }] = [this];\n      return k + j;",
    )));
    assert!(
        matches!(uses.as_slice(), [(viewed, Type::Refined { .. }, false)] if viewed == "Other"),
        "{uses:?}"
    );
    // A place of a class's instance no candidate is (I-471): since PRF-019
    // a value of no class `Y` is not one in `submilli` mode (row
    // `nominal-classes`, O-30), the pin's error naming the row; until then
    // it was the cast to the class, checked by its `instanceof` (D-662).
    // Lowered with its error (D-235), the call is the error's
    // placeholder: no checked use (whether that view is reached now is
    // I-794's).
    let source = once("return take(this);").replace(
        "class C {",
        "class Y {\n  k = 1;\n  j = 2;\n}\nfunction take(y: Y): number {\n  return y.k;\n}\nclass C {",
    );
    let (typed_ast, _) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(checked_uses(&typed_ast), []);
    assert_eq!(placeholders(&source, &typed_ast), ["take(this)"]);
    assert_eq!(
        located(&source),
        [(
            "this".to_string(),
            "Argument of type 'this & Other' is not assignable to parameter of type 'Y'."
                .to_string()
        )]
    );
}

#[test]
fn a_delete_of_a_subclass_s_method_or_accessor_removes_an_own_property_alone() {
    let _trusted = common::trusting_guards();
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
    // Beside a required field's subclass it is row
    // `narrowed-this-member-write`'s error alone, which covers the
    // lowering's refusal (PRF-028).
    let required = source.replace(
        "function main",
        "class G extends C {\n  z = 4;\n}\nfunction main",
    );
    let found = located(&required);
    assert_eq!(
        found,
        [(
            "this.z".to_string(),
            "'delete this.z' removes a member of a narrowed 'this' that the class 'G', which 'this' may be an instance of, declares required.".to_string()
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
    let _trusted = common::trusting_guards();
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
    let _trusted = common::trusting_guards();
    // The checker's error alone (INT-026): the lowering adds none.
    for construct in [
        // (`both` reads its members: a writable one would relate this
        // `a`, `never` here, invariantly, row `writable-member-invariance`,
        // O-21, PRF-020.)
        twice(
            "return String(this.a) + String(this[k]) + this.f(3) + both(this) + String(\"a\" in this);",
        )
        .replace(
            "function both(o: { a: number; c: number })",
            "function both(o: { readonly a: number; readonly c: number })",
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
    let _trusted = common::trusting_guards();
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
    let _trusted = common::trusting_guards();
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
    let _trusted = common::trusting_guards();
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

/// A program whose class `C` has the member `body` (of a result of
/// `unknown`) under a narrowing of `this` to the generic class `Other`,
/// which TypeScript gives `any` type arguments (INT-093, I-449): each read
/// of the narrowed `this` is row `any-ban`'s error (STC0065, O-04,
/// PRF-015), and the forms below lower in a program with that error.
fn generic(body: &str) -> String {
    format!(
        "class Other<T extends string> {{\n  a!: T;\n  k: T[] = [];\n  n = 1;\n  get(): T | undefined {{\n    return this.k[0];\n  }}\n}}\nfunction size(n: number): number {{\n  return n;\n}}\nclass C {{\n  c = 3;\n  m(): unknown {{\n    if (this instanceof Other) {{\n      {body}\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    )
}

#[test]
fn a_use_no_candidate_types_is_the_view_checked_at_its_type() {
    let _fields = common::asserting_fields();
    // (INT-093, D-543.) A generic part's member read, called or written
    // where TypeScript's `any` goes, beside row `any-ban`'s error at the
    // read of `this` (PRF-015): the use read first off `this` (a
    // receiver's access, a callee's call, a write's target's write) is the
    // view of `this` as the part, checked at its place's type (the
    // method's `unknown`, a parameter's), else TypeScript's; a
    // statement's, the view alone.
    for (body, ty) in [
        ("return this.get();", Type::Unknown),
        ("return this.k.indexOf(5);", Type::Unknown),
        ("return size(this.a);", Type::Number),
        (
            "const s: string = this.k.join(\",\");\n      return s;",
            Type::String,
        ),
        // (`any`'s member, `this.a.length`: no read at the constraints,
        // whose `string`'s `length` TypeScript does not read.)
        ("return this.a.length;", Type::Unknown),
        // (An operand read first whose operator TypeScript types `any`:
        // the operator's use.)
        ("return this.get() ?? 0;", Type::Unknown),
    ] {
        assert_eq!(
            checked_uses(&banned(&generic(body), GENERIC, 1)),
            [("Other".to_string(), ty, true)],
            "{body}"
        );
    }
    // A place that takes any value (a condition, a template's
    // substitution, `typeof`'s and `!`'s operand, a `switch`'s value):
    // `unknown`.
    for body in [
        "if (this.a) {\n        return 1;\n      }\n      return 2;",
        "while (this.a) {\n        return 1;\n      }\n      return 2;",
        "return `${this.a}`;",
        "return typeof this.a;",
        "return !this.a;",
        "return this.a ? 1 : 2;",
        "switch (this.a) {\n        case \"x\":\n          return 1;\n      }\n      return 2;",
    ] {
        assert_eq!(
            checked_uses(&banned(&generic(body), GENERIC, 1)),
            [("Other".to_string(), Type::Unknown, true)],
            "{body}"
        );
    }
    // Writes (`=`, compound) and a call for its effect: the view as
    // the statement, nothing written.
    for body in [
        "this.a = 5;\n      return 1;",
        "this.a += \"s\";\n      return 1;",
        "this.k.push(\"q\");\n      return 1;",
    ] {
        let typed_ast = banned(&generic(body), GENERIC, 1);
        assert!(checked_uses(&typed_ast).is_empty(), "{body}");
        assert_eq!(this_narrowed_to(&typed_ast), ["Other"], "{body}");
    }
    let typed_ast = updating_never(&twice("this.a++;\n        return 1;"), "this.a++");
    assert!(checked_uses(&typed_ast).is_empty());
    // (The inner test's operand alone: the error covers the update.)
    assert_eq!(this_narrowed_to(&typed_ast), ["Other"]);
    // A member of no type parameter whose read a member's read takes (read
    // at the constraints, INT-086): the error covers each read of `this`,
    // the error's placeholder, no checked use.
    let source = generic("return this.k.length + this.n;");
    let typed_ast = banned(&source, GENERIC, 2);
    assert!(checked_uses(&typed_ast).is_empty());
    assert_eq!(placeholders(&source, &typed_ast), ["this", "this"]);
}

#[test]
fn a_comma_whose_value_is_an_unreached_this_is_its_view() {
    // `(f(), this).t` after a guard of no class (`"z" in this`): the
    // comma's value is the part's view, as `this` is (an internal failure
    // at the base); `f()` runs first.
    let source = once("return (size(1), this).k;").replace(
        "if (this instanceof Other) {",
        "if (this instanceof Other && \"z\" in this) {",
    ) + "function size(n: number): number {\n  return n;\n}\n";
    let typed_ast = lowered(&source);
    assert_eq!(this_narrowed_to(&typed_ast), ["Other"]);
    assert_eq!(
        field_reads(&typed_ast, "k"),
        [("Other".into(), Type::Number)]
    );
    // Of two parts, the comma's `this` the receiver of `t`, which `Third`
    // alone declares: viewed as `Third` through the comma (refused at the
    // base, I-474, I-476).
    let typed_ast = lowered(&twice("return (both({ a: 1, c: 2 }), this).t;"));
    assert_eq!(
        field_reads(&typed_ast, "t"),
        [("Third".into(), Type::Number)]
    );
}

#[test]
fn checked_uses_lower_in_a_program_with_errors() {
    let _fields = common::asserting_fields();
    // (INT-026, I-471.) The checker's error alone: a pattern of a name
    // TypeScript does not find (TS2339), a key's read into a place of
    // another type (TS2322), an operator TypeScript rejects at `this`
    // (TS2365), of two parts and of a generic one (beside row `any-ban`'s
    // error at the read of `this`, PRF-015).
    for source in [
        twice("const { c, zz } = this;\n        return c;"),
        twice("const n: string = this[k];\n        return n;"),
        twice("return this + 1;"),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            !diagnostics[0]
                .message
                .contains("this compiler cannot lower"),
            "{source}\n{diagnostics:#?}"
        );
    }
    for (body, error) in [
        (
            "const { n, zz } = this;\n      return n;",
            (
                "zz",
                "Property 'zz' does not exist on type 'C & Other<any>'.",
            ),
        ),
        (
            "return this.k + 1;",
            (
                "this.k + 1",
                "Operator '+' cannot be applied to types 'any[]' and 'number'.",
            ),
        ),
    ] {
        assert_eq!(
            located(&generic(body)),
            [
                (error.0.to_string(), error.1.to_string()),
                ("this".to_string(), narrowed_any(GENERIC)),
            ],
            "{body}"
        );
    }
}

#[test]
fn what_typescript_types_any_is_refused_by_its_construct() {
    let _fields = common::asserting_fields();
    // A generic part's value or member that TypeScript types `any` where
    // no place gives a type the tree has (a name of `any`), and a place of
    // a type the tree has none of (an array pattern's implied `{ k: any
    // }`): row `any-ban`'s error at the read of `this` (O-04, PRF-015),
    // which covers the lowering's refusals of them (the lowering refused
    // them by their construct before): the error's placeholders.
    for (body, covered) in [
        ("const v = this.a;\n      return v;", vec!["this.a"]),
        (
            "const { k } = this;\n      return k;",
            vec!["const { k } = this;", "return k;"],
        ),
        (
            "for (const x of this.k) {\n        return x;\n      }\n      return 1;",
            vec!["for (const x of this.k) {\n        return x;\n      }"],
        ),
    ] {
        let source = generic(body);
        let typed_ast = banned(&source, GENERIC, 1);
        assert_eq!(placeholders(&source, &typed_ast), covered, "{body}");
    }
}

#[test]
fn checked_uses_of_long_chains_lower_in_bounded_time() {
    // A sum of 2,000 reads of a member two parts declare at two types, and
    // of a generic part's: the leftmost `this` walks up the operators it
    // is read first by once.
    for (template, read) in [
        (twice("return SUM;"), "this.a"),
        (generic("return SUM;"), "this.a"),
    ] {
        let sum = vec![read; 2000].join(" + ");
        let source = template.replace("SUM", &sum);
        let started = std::time::Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "{:?}",
            started.elapsed()
        );
        // (Of `any` each operand's sum is `any`: the leftmost read checked
        // whole; or refused, but no failure.)
        assert!(
            diagnostics.iter().all(|d| !d.message.contains("internal")),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn a_logical_assignment_and_a_logical_operand_are_checked_whole() {
    let _fields = common::asserting_fields();
    // (Round 1.) A logical assignment of a member two parts declare at two
    // types, as a statement and as a value: the write's use, before any
    // step into its left operand (an internal failure in round 1).
    for body in [
        "this.a ??= this.a;\n        return 1;",
        "this.a ||= this.a;\n        return 1;",
        "this.a &&= this.a;\n        return 1;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert!(checked_uses(&typed_ast).is_empty(), "{body}");
        assert_eq!(this_narrowed_to(&typed_ast), ["Other", "Other"], "{body}");
    }
    // A directive before it hides nothing (row `suppression-directives`):
    // its warning alone, and the same tree.
    let source = twice("// @ts-ignore\n        this.a ??= this.a;\n        return 1;");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| (d.severity, d.message.as_str()))
            .collect::<Vec<_>>(),
        [(
            Severity::Warning,
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
        )],
        "{source}"
    );
    assert!(checked_uses(&typed_ast).is_empty(), "{source}");
    assert_eq!(this_narrowed_to(&typed_ast), ["Other", "Other"], "{source}");
    for body in [
        "const x: unknown = (this.a ||= this.a);\n        return x;",
        "if ((this.a ??= this.a)) {\n          return 1;\n        }\n        return 2;",
    ] {
        assert_eq!(checked_uses(&lowered(&twice(body))).len(), 1, "{body}");
    }
    // A generic part's operand of `&&`, `||` or `??` whose slot is the
    // operator's `any`: the operator's use, at its place's type (beside
    // row `any-ban`'s error at each read of `this`, PRF-015).
    for (body, reads) in [
        (
            "if (this.a && this.n) {\n        return 1;\n      }\n      return 2;",
            2,
        ),
        ("return !(this.a || this.n);", 2),
        ("return this.k ?? 0;", 1),
        ("const x: unknown = this.k || 0;\n      return x;", 1),
        // (`this == null` is row `eq-null`'s error too since PRF-003.)
        ("return this === null;", 1),
    ] {
        assert_eq!(
            checked_uses(&banned(&generic(body), GENERIC, reads)).len(),
            1,
            "{body}"
        );
    }
}

#[test]
fn a_member_target_of_a_pattern_or_a_loop_head_writes_its_part() {
    // (Round 1, I-475.) A member of an unreached `this` as a target of a
    // destructuring assignment or of a `for…of` head, which its write route
    // lowers part by part: written through the part that declares it at a
    // type TypeScript's type of the access, `never`, is assignable to
    // (refused at the base; INT-097).
    for body in [
        "[this.a] = [1 as never];\n        return 1;",
        "({ p: this.a } = { p: 1 as never });\n        return 1;",
        "for (this.a of [] as never[]) {\n          return 1;\n        }\n        return 2;",
    ] {
        let typed_ast = lowered(&twice(body));
        assert_eq!(this_narrowed_to(&typed_ast), ["Other", "Other"], "{body}");
    }
    // A pattern of a name only a part of no class has (`"q" in this`):
    // checked at TypeScript's `this & Other & Record<"q", unknown>`, each
    // name read through the part that declares it (refused at the base,
    // I-473).
    let source = once("const { q, k } = this;\n      return k;").replace(
        "if (this instanceof Other) {",
        "if (this instanceof Other && \"q\" in this) {",
    );
    assert_eq!(checked_uses(&lowered(&source)).len(), 1);
}

#[test]
fn a_spread_and_an_instanceof_operand_of_a_generic_part_lower() {
    let _fields = common::asserting_fields();
    // (Round 2.) A spread's operand is read at its own type, not at its
    // literal's place (`unknown`, of which the spread would be no object):
    // the operand's checked use at its own type (beside row `any-ban`'s
    // error at the read of `this`, PRF-015); two parts' arrays, spread
    // into a typed place, lower.
    let spread = generic("const v: unknown = { ...this.o };\n      return v;")
        .replace("  n = 1;\n", "  n = 1;\n  o = { p: 1 };\n");
    let uses = checked_uses(&banned(&spread, GENERIC, 1));
    assert!(
        matches!(uses.as_slice(), [(_, Type::Object { .. }, true)]),
        "{uses:?}"
    );
    let arrays =
        twice("const s: Array<number | string> = [...this.k, ...this.k];\n        return s;")
            .replace("  a = 1;\n", "  a = 1;\n  k: number[] = [];\n")
            .replace("  t = 2;\n", "  t = 2;\n  k: string[] = [];\n");
    lowered(&arrays);
    // `instanceof`'s operand of a place of no type the tree has (no
    // refusal, round 2): the read of `this`, row `any-ban`'s error, is the
    // error's placeholder.
    let source = generic("const [x] = [this instanceof Y];\n      return x;")
        .replace("class C {", "class Y {\n  y = 1;\n}\nclass C {");
    let typed_ast = banned(&source, GENERIC, 1);
    assert!(checked_uses(&typed_ast).is_empty());
    assert_eq!(placeholders(&source, &typed_ast), ["this"]);
}

#[test]
fn a_place_of_a_part_the_back_end_does_not_test_is_unchecked() {
    let _fields = common::asserting_fields();
    // (Round 3.) A place whose type holds a part a cast's check does not
    // test (a primitive's intersection with a class or a function type, a
    // string mapping): the checked use unchecked, of two parts and of a
    // generic part (an internal failure in round 3; beside row `any-ban`'s
    // error at the generic part's read of `this`, PRF-015).
    let places = "class Y {\n  y = 1;\n}\nclass C {";
    for (template, body, reads) in [
        (
            twice("BODY"),
            "const s: number & Y = this.a;\n        return s;",
            0,
        ),
        (
            twice("BODY"),
            "const s: Uppercase<string> = this.a;\n        return s;",
            0,
        ),
        (
            twice("BODY"),
            "const s: string & { f(): void } = this.a;\n        return s;",
            0,
        ),
        (
            generic("BODY"),
            "const s: number & Y = this.a;\n      return s;",
            1,
        ),
    ] {
        let source = template
            .replace("BODY", body)
            .replacen("class C {", places, 1);
        let uses = checked_uses(&banned(&source, GENERIC, reads));
        assert!(
            matches!(uses.as_slice(), [(_, _, false)]),
            "{body}: {uses:?}"
        );
    }
}

#[test]
fn a_target_of_its_class_s_own_member_keeps_the_instance() {
    // (Round 3.) A member its class declares as a destructuring
    // assignment's or a loop head's target, of `this` narrowed to an
    // unrelated class: the instance as it is, as at the base.
    let source = "class Other {\n  a = \"x\";\n}\nclass C {\n  a = 1;\n  m(): unknown {\n    if (this instanceof Other) {\n      [this.a] = [1 as never];\n      ({ p: this.a } = { p: 1 as never });\n      for (this.a of [] as never[]) {\n      }\n      return 1;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    lowered(source);
}

#[test]
fn each_arm_of_a_use_s_walk_lowers_its_form() {
    let _fields = common::asserting_fields();
    // (Round 4.) Each form `unreached_use` reads through or stops at, of
    // two parts (`o` and `tag` of two types) and of a generic part: a
    // `delete`, a prefix and a postfix update, a tagged template's tag,
    // `!` and `<T>` around the use, a `for`'s and a `do`'s condition,
    // `void`'s operand. (A generic part's read of `this` is row `any-ban`'s
    // error, PRF-015, beside which the forms lower.)
    let two = |body: &str| {
        twice(body)
            .replace(
                "  x: number | string = 1;\n",
                "  x: number | string = 1;\n  o?: { p: number };\n  tag(s: readonly string[]): number {\n    return s.length;\n  }\n",
            )
            .replace(
                "  x = 2;\n",
                "  x = 2;\n  o?: { p: string };\n  tag(s: readonly string[]): string {\n    return s[0] ?? \"\";\n  }\n",
            )
            + "function size(n: number): number {\n  return n;\n}\n"
    };
    let generic_part = |body: &str| {
        generic(body).replace(
            "  n = 1;\n",
            "  n = 1;\n  o?: { p: T };\n  tag(s: readonly string[]): T {\n    return this.a;\n  }\n",
        )
    };
    // Values: one checked use each.
    for (source, reads) in [
        (two("return delete this.o;"), 0),
        (generic_part("return delete this.o;"), 1),
        (two("const t: number = this.tag`x`;\n        return t;"), 0),
        (two("return this.tag`x`;"), 0),
        (generic_part("return this.tag`x`;"), 1),
        (generic_part("return size(this.a!);"), 1),
        (two("return size(<never>this.a);"), 0),
        (generic_part("return void this.a;"), 1),
    ] {
        let uses = checked_uses(&banned(&source, GENERIC, reads));
        assert_eq!(uses.len(), 1, "{source}\n{uses:?}");
    }
    let typed_ast = updating_never(&two("return this.a--;"), "this.a--");
    assert!(checked_uses(&typed_ast).is_empty());
    // Statements and conditions: the view alone, or a condition's
    // `unknown`.
    for (source, reads) in [
        (two("delete this.o;\n        return 1;"), 0),
        (generic_part("delete this.o;\n      return 1;"), 1),
    ] {
        let typed_ast = banned(&source, GENERIC, reads);
        assert!(checked_uses(&typed_ast).is_empty(), "{source}");
        assert!(
            this_narrowed_to(&typed_ast).contains(&"Other".to_string()),
            "{source}"
        );
    }
    let typed_ast = updating_never(&two("--this.a;\n        return 1;"), "--this.a");
    assert!(checked_uses(&typed_ast).is_empty());
    assert!(this_narrowed_to(&typed_ast).contains(&"Other".to_string()));
    for source in [
        generic_part("for (; this.a; ) {\n        break;\n      }\n      return 1;"),
        generic_part("do {\n      } while (this.a);\n      return 1;"),
    ] {
        assert_eq!(
            checked_uses(&banned(&source, GENERIC, 1)),
            [("Other".to_string(), Type::Unknown, true)],
            "{source}"
        );
    }
}

#[test]
fn an_error_inside_or_at_a_use_covers_its_refusals() {
    // (Round 5.) An error inside a checked use under a placeholder (a hole
    // the search would refuse, TS2304 and TS2554 at the call): the search
    // skips the use, whose syntax the tree has none of. An error at the
    // operator of a use of TypeScript's `this & Other & Third` (TS2365),
    // which no checked use takes: covered (`use_top`). The checker's
    // errors alone, none of the lowering's.
    for source in [
        generic("return size(this.k.indexOf([1, , 2] as never, zz2), 1);"),
        generic("return size(this.k.indexOf([1, , 2] as never, zz2) + \"s\");"),
        twice("const v = 1 + this;\n        return v;"),
        twice("const v = this + 1;\n        return v;"),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics
                .iter()
                .all(|d| !d.message.contains("this compiler cannot lower")
                    && !d.message.contains("internal")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn a_use_the_checker_reports_at_is_a_placeholder() {
    let _fields = common::asserting_fields();
    // (Round 6.) A checked use typed by the checker's error recovery
    // (`this.f` of no `f`, TS2339): INT-026's placeholder, no checked
    // cast; the checker's error, and row `any-ban`'s at the read of `this`
    // (PRF-015), none of the lowering's.
    let source = generic("return takes(this.f);").replace(
        "class C {",
        "function takes(f: (x: number) => number): number {\n  return f(1);\n}\nclass C {",
    );
    assert_eq!(
        located(&source),
        [
            (
                "f".to_string(),
                "Property 'f' does not exist on type 'this & Other<any>'.".to_string()
            ),
            ("this".to_string(), narrowed_any(GENERIC)),
        ]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(&source, FILE);
    assert!(checked_uses(&typed_ast).is_empty());
    assert_eq!(placeholders(&source, &typed_ast), ["this.f"]);
}

#[test]
fn a_use_under_a_directive_is_the_pins_error() {
    // (Round 6's fix check.) `@ts-ignore` hides no error (row
    // `suppression-directives`): the use is the pin's TS2339, which covers
    // it, with the directive's warning; no internal failure, no refusal.
    // (Of a generic part, row `any-ban`'s error at the read of `this`
    // beside it, PRF-015.)
    const WARNING: &str =
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";
    let _fields = common::asserting_fields();
    for (source, error, banned) in [
        (
            generic("// @ts-ignore\n      const n: number = this.zz;\n      return n;"),
            "Property 'zz' does not exist on type 'this & Other<any>'.",
            true,
        ),
        (
            generic("// @ts-ignore\n      this.zz ||= 1;\n      return 1;"),
            "Property 'zz' does not exist on type 'this & Other<any>'.",
            true,
        ),
        (
            twice("// @ts-ignore\n        const n: number = this.zz;\n        return n;"),
            "Property 'zz' does not exist on type 'this & Other & Third'.",
            false,
        ),
        (
            twice("// @ts-ignore\n        this.zz ||= 1;\n        return 1;"),
            "Property 'zz' does not exist on type 'this & Other & Third'.",
            false,
        ),
    ] {
        let mut expected = vec![("zz".to_string(), error.to_string())];
        if banned {
            expected.push(("this".to_string(), narrowed_any(GENERIC)));
        }
        expected.push(("// @ts-ignore".to_string(), WARNING.to_string()));
        assert_eq!(located(&source), expected, "{source}");
    }
}

#[test]
fn a_comma_that_receives_its_class_s_own_member_is_the_instance() {
    // (Round 7.) A comma whose value is a viewed `this` and which receives
    // a member its class declares: no view of the comma, the instance's
    // member read as at the base; with an error beside it, the checker's
    // alone. (Of the part's member, the comma's view: the comma test
    // above.)
    let source = |body: &str| {
        format!(
            "class Other {{\n  a = 1;\n  o = {{ p: 1 }};\n}}\nfunction f(): number {{\n  return 1;\n}}\nclass C {{\n  c = 3;\n  o?: {{ p: number }};\n  m2(): number {{\n    return 2;\n  }}\n  m(): unknown {{\n    if (this instanceof Other) {{\n      {body}\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    for body in [
        "const n = (f(), this).o;\n      return n;",
        "return (f(), this).m2();",
        "return (f(), this)[\"c\"];",
    ] {
        lowered(&source(body));
    }
    // (Beside a guard of no class, `"z" in this`: the base's internal
    // failure, the instance's member too.)
    lowered(&source("return (f(), this).c;").replace(
        "if (this instanceof Other) {",
        "if (this instanceof Other && \"z\" in this) {",
    ));
    let (_, diagnostics) = typecheck_to_typed_ast(
        &source("const zz: string = 1;\n      return (f(), this).m2();"),
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        !diagnostics[0]
            .message
            .contains("this compiler cannot lower")
    );
}
