//! The narrowed `this` forms INT-075 left (INT-086, D-511), through the
//! API: a `delete` of a narrowed `this`'s member its class does not declare
//! (I-430), a `this` narrowed in a branch no value reaches, twice, in a
//! pattern or to a generic class (I-431, I-433), a member by a key of one
//! literal type that is no literal (I-434), and a write through the class's
//! type parameters as a subclass's `extends` gives them (I-435): the tree's
//! form, the refusals with their notes, programs with errors and the
//! bounds. The parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/763_*` to `766_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// Each diagnostic's text in `source`, its message and its first note.
fn located(source: &str) -> Vec<(String, String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let note = diagnostic
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default();
            (source[start..end].to_string(), diagnostic.message, note)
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

/// The typed AST of `source`, whose errors are row `any-ban`'s alone, one
/// at each of its `reads` of `this` narrowed to `ty`: the error covers the
/// lowering's refusals of the reads' uses, which add none.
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

fn stmt(typed_ast: &TypedAst, id: StmtId) -> &TypedStmtKind {
    &typed_ast.try_stmt(id).unwrap().kind
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The receivers' types of the tree's `DeleteField`s of `name`, each
/// peeled to a class's name or `object` for an object type.
fn deleted_on(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::DeleteField { receiver, name: n } if n.name == name => {
                Some(match &expr(typed_ast, *receiver).ty {
                    Type::ClassRef { name, .. } => name.clone(),
                    Type::Object { .. } => "object".to_string(),
                    other => format!("{other:?}"),
                })
            }
            _ => None,
        })
        .collect()
}

/// The types the tree narrows a `this` to (`Narrowed` of `this`): a class's
/// name with its arguments.
fn this_narrowed_to(typed_ast: &TypedAst) -> Vec<(String, Vec<Type>)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed {
                source, cast_info, ..
            } if matches!(expr(typed_ast, *source).kind, TypedExprKind::This) => {
                match &cast_info.to_ty {
                    Type::ClassRef { name, args, .. } => Some((name.clone(), args.clone())),
                    _ => None,
                }
            }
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
                    let viewed = match &expr(typed_ast, *value).ty {
                        Type::ClassRef { name, .. } => name.clone(),
                        other => format!("{other:?}"),
                    };
                    Some((viewed, target_ty.clone(), check.is_some()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether, in some sequence of the tree, the statement that runs the key
/// (an expression statement of a call of `key`) comes right after the
/// declaration of a held `this` (`#member_<n>` of `This`).
fn key_runs_after_this(typed_ast: &TypedAst) -> bool {
    exprs(typed_ast).into_iter().any(|e| {
        let TypedExprKind::Sequence { stmts, .. } = &e.kind else {
            return false;
        };
        stmts.windows(2).any(|pair| {
            let held = matches!(
                stmt(typed_ast, pair[0]),
                TypedStmtKind::Const { name, value, .. }
                    if name.name.starts_with("#member_")
                        && matches!(expr(typed_ast, *value).kind, TypedExprKind::This)
            );
            let key = matches!(stmt(typed_ast, pair[1]), TypedStmtKind::Expr(value)
            if matches!(
                &expr(typed_ast, *value).kind,
                TypedExprKind::Call { .. } | TypedExprKind::GenericCall { .. }
            ));
            held && key
        })
    })
}

const DELETE: &str = "let log = \"\";\nfunction key<T extends string>(k: T): T {\n  log += \"k\";\n  return k;\n}\nclass C {\n  isZ(): this is { z?: number } {\n    return true;\n  }\n  t(): string {\n    if (this.isZ()) {\n      delete this.z;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n  k(): boolean {\n    if (this.isZ()) {\n      return delete this[key(\"z\")];\n    }\n    return false;\n  }\n}\nclass D extends C {\n  z?: number = 4;\n}\nfunction main(): number {\n  return 0;\n}\n";

#[test]
fn a_delete_of_a_narrowed_this_s_member_removes_it_by_the_value_s_class() {
    let _trusted = common::trusting_guards();
    // I-430: each subclass that declares it optional on its view, the
    // rest's own property on the object view of it alone; by a key of one
    // literal type, the key run after `this`.
    let typed_ast = lowered(DELETE);
    assert_eq!(deleted_on(&typed_ast, "z"), ["D", "object", "D", "object"]);
    assert!(key_runs_after_this(&typed_ast));
    // A generic subclass that declares it, viewed at its type parameters'
    // constraints (no value's type to hold, D-499 (1); the read of a `z?:
    // T` as a `number` is I-374's refusal, so the `delete` alone).
    let generic = DELETE
        .replace(
            "class D extends C {\n  z?: number = 4;",
            "class D<T> extends C {\n  z?: T;",
        )
        .replace("return String(this.z);", "return \"gone\";");
    let typed_ast = lowered(&generic);
    assert_eq!(deleted_on(&typed_ast, "z"), ["D", "object", "D", "object"]);
}

#[test]
fn a_delete_of_a_member_a_subclass_declares_otherwise_is_decided_by_its_kind() {
    let _trusted = common::trusting_guards();
    // A required field: JavaScript would remove the property a `D`'s type
    // claims it holds, a write of what its declaration does not hold (row
    // `narrowed-this-member-write`, STC0081, which covers the lowering's
    // refusal; O-173, PRF-028).
    let source = DELETE.replace("z?: number = 4;", "z: number = 4;");
    let found = located(&source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].0, "this.z");
    for (error, at) in found.iter().zip(["this.z", "this[key(\"z\")]"]) {
        assert_eq!(
            error.1,
            format!(
                "'delete {at}' removes a member of a narrowed 'this' that the class 'D', which 'this' may be an instance of, declares required."
            )
        );
    }
    // A method or an accessor, whose prototype's member JavaScript keeps,
    // removes the own property alone, as the rest do (INT-090,
    // `lowering_unreached_this_forms`).
    for member in [
        "z(): number {\n    return 1;\n  }",
        "get z(): number {\n    return 1;\n  }",
    ] {
        // (A method's read as a value is EXT-001's.)
        let source = DELETE
            .replace("z?: number = 4;", member)
            .replace("return String(this.z);", "return \"gone\";");
        let typed_ast = lowered(&source);
        assert_eq!(
            deleted_on(&typed_ast, "z"),
            ["object", "object"],
            "{source}"
        );
    }
}

#[test]
fn a_delete_that_names_no_optional_member_keeps_its_routes() {
    // The guard's member required: the `delete`'s own error (row
    // `delete`'s rule, PRF-013), not the narrowed `this`'s refusal.
    let required = DELETE.replace(
        "this is { z?: number }",
        "this is { z: number | undefined }",
    );
    let found = located(&required);
    assert_eq!(
        found[0].1,
        "'delete' of anything but an optional property is excluded from this language profile."
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&required, FILE);
    assert!(
        diagnostics[0].help[0].contains("is a required property"),
        "{diagnostics:#?}"
    );
    // A member the class declares itself: one `DeleteField` of the
    // instance, no dispatch.
    let typed_ast = lowered(
        "class C {\n  z?: number = 1;\n  t(): boolean {\n    if (\"z\" in this) {\n      return delete this.z;\n    }\n    return false;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(deleted_on(&typed_ast, "z"), ["C"]);
}

const TWICE: &str = "class Other {\n  a = 1;\n}\nclass Third {\n  t = 2;\n}\nclass C {\n  c = 3;\n  m(): unknown {\n    if (this instanceof Other) {\n      if (this instanceof Third) {\n        return this.a + this.t + this.c + this[\"t\"];\n      }\n      return this.a;\n    }\n    return \"no\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";

#[test]
fn members_of_a_this_narrowed_twice_read_the_class_that_has_each() {
    // I-431: a branch no value reaches; each member read off `this`
    // narrowed to the class that has it, its class's own member off the
    // instance.
    // (By a key of one literal type too.)
    lowered(
        &TWICE
            .replace("this[\"t\"]", "this[T]")
            .replace("class C {", "const T = \"t\";\nclass C {"),
    );
    let typed_ast = lowered(TWICE);
    let names: Vec<String> = this_narrowed_to(&typed_ast)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    // (The inner test's `this`, a value of the one class, `Other`.)
    assert_eq!(names, ["Other", "Other", "Third", "Third", "Other"]);
    // A subclass's and an unrelated class's.
    let typed_ast = lowered(
        "class Other {\n  a = 1;\n}\nclass C {\n  c = 3;\n  m(): unknown {\n    if (this instanceof D) {\n      if (this instanceof Other) {\n        return this.a + this.d + this.c;\n      }\n      return this.d;\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  d = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let names: Vec<String> = this_narrowed_to(&typed_ast)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    // (The inner test's `this`, a value of the subclass, `D`.)
    assert_eq!(names, ["D", "Other", "D"]);
}

#[test]
fn an_unreached_this_no_one_class_reads_is_refused_by_its_construct() {
    // Since INT-090 (D-539) a member two classes declare at types whose
    // intersection neither holds, a key of several names, a pattern of
    // names of two classes (with a rest) and `satisfies` lower
    // (`lowering_unreached_this_forms`); a place no candidate's type fits
    // since INT-093 (I-471, D-543): the view checked at the place's type.
    let both = TWICE.replace("t = 2;", "t = 2;\n  a = \"x\";");
    lowered(&both.replace(
        "return this.a + this.t + this.c + this[\"t\"];",
        "return String(this.a) + this.t + this.c + this[\"t\"];",
    ));
    let checked = lowered(&both.replace(
        "return this.a + this.t + this.c + this[\"t\"];",
        "const b: boolean = this.a;\n        return b;",
    ));
    assert_eq!(
        checked_uses(&checked),
        [("Other".to_string(), Type::Boolean, true)]
    );
    // A value of several classes: where its place takes one class's
    // instance (the checker's contextual type), that class's view; where it
    // takes another type, the first candidate assignable to it (the
    // instance for `object`); under `satisfies`, the asserted type's;
    // `instanceof`'s operand tests any object: lowered.
    let take = "function take(o: Other): number {\n  return o.a;\n}\nfunction any(o: object): number {\n  return 0;\n}\n";
    let typed_ast =
        lowered(&(TWICE.replace("this.a + this.t + this.c + this[\"t\"]", "take(this)") + take));
    assert_eq!(
        this_narrowed_to(&typed_ast)
            .last()
            .map(|(name, _)| name.as_str()),
        Some("Other")
    );
    let typed_ast =
        lowered(&(TWICE.replace("this.a + this.t + this.c + this[\"t\"]", "any(this)") + take));
    // (`object` takes the instance as it is: no view of either part; the
    // inner test's operand and the outer `this.a`, `Other`.)
    assert_eq!(this_narrowed_to(&typed_ast).len(), 2);
    lowered(
        &(TWICE.replace(
            "this.a + this.t + this.c + this[\"t\"]",
            "(this satisfies Other).a",
        ) + take),
    );
    lowered(&TWICE.replace(
        "this.a + this.t + this.c + this[\"t\"]",
        "this instanceof Error ? 1 : 0",
    ));
    // A computed name of a pattern: the value checked at TypeScript's `this
    // & Other`, its name read through the part (refused at the base, I-473,
    // INT-097).
    let pattern = "class Other {\n  k = 1;\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { [\"k\"]: k } = this;\n      return k;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found = located(pattern);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_pattern_of_an_unreached_this_reads_the_class_its_names_belong_to() {
    // I-433: the class's own names off the instance as it is (no
    // narrowing); the other class's off `this` narrowed to it; an
    // assignment's pattern and a parenthesized value too.
    for (pattern, narrowed) in [
        ("const { j } = this;\n      return j;", 0),
        ("const { k } = this;\n      return k;", 1),
        (
            "const { k: renamed } = this as Other;\n      return renamed;",
            1,
        ),
        ("let j = 0;\n      ({ j } = (this));\n      return j;", 0),
        ("let k = 0;\n      ({ k } = this);\n      return k;", 1),
        (
            "let x = 0;\n      ({ \"k\": x } = this);\n      return x;",
            1,
        ),
    ] {
        let source = format!(
            "class Other {{\n  k = 1;\n}}\nclass C {{\n  j = 5;\n  t(): number {{\n    if (this instanceof Other) {{\n      {pattern}\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(this_narrowed_to(&typed_ast).len(), narrowed, "{source}");
    }
}

#[test]
fn a_this_narrowed_to_a_generic_class_is_viewed_at_its_constraints() {
    let _fields = common::asserting_fields();
    // I-433: `instanceof` of a generic class gives `any` arguments, which
    // the tree has none of. Each read of the narrowed `this` is row
    // `any-ban`'s error (STC0065, O-04, PRF-015), which covers the read:
    // a read the lowering viewed as the class's instance at each type
    // parameter's base constraint (a member's read, a pattern's value) is
    // the error's placeholder, no view and no refusal.
    let source = "class Other<T extends string, U> {\n  k: T[] = [];\n  u?: U;\n  n = 2;\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { n } = this;\n      return this.k.length + this.j + n;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = banned(source, "this & Other<any, any>", 3);
    assert!(this_narrowed_to(&typed_ast).is_empty());
    assert_eq!(placeholders(source, &typed_ast), ["this", "this", "this"]);
    // A constraint that names a type parameter, and one that names none:
    // the same.
    for constraint in ["T[]", "string[]"] {
        let source = format!(
            "class Other<T extends string, U extends {constraint}> {{\n  u!: U;\n  n = 1;\n}}\nclass C {{\n  t(): number {{\n    if (this instanceof Other) {{\n      return this.n;\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = banned(&source, "this & Other<any, any>", 1);
        assert!(this_narrowed_to(&typed_ast).is_empty(), "{constraint}");
        assert_eq!(placeholders(&source, &typed_ast), ["this"], "{constraint}");
    }
    // A member whose value goes anywhere else, read or written, has
    // TypeScript's `any` (I-449, INT-093): beside the ban's error, the use
    // still lowers as the view of `this` checked at its place's type; a
    // write, a statement's value, the view itself (nothing past its test
    // runs).
    let generic = |body: &str| {
        banned(
            &format!(
                "class Other<T extends string> {{\n  a!: T;\n}}\nclass C {{\n  t(): number {{\n    if (this instanceof Other) {{\n      {body}\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            ),
            "this & Other<any>",
            1,
        )
    };
    let typed_ast = generic("const n: number = this.a;\n      return n;");
    assert_eq!(
        checked_uses(&typed_ast),
        [("Other".to_string(), Type::Number, true)]
    );
    let typed_ast = generic("return String(this.a).length;");
    assert_eq!(checked_uses(&typed_ast).len(), 1);
    for body in [
        "this.a = \"s\";\n      return 1;",
        "this.a = 5;\n      return 1;",
    ] {
        let typed_ast = generic(body);
        assert!(checked_uses(&typed_ast).is_empty(), "{body}");
        assert_eq!(
            this_narrowed_to(&typed_ast),
            [("Other".to_string(), vec![Type::String])],
            "{body}"
        );
    }
}

#[test]
fn a_this_narrowed_twice_along_one_chain_keeps_its_route_and_parts_of_no_class_are_no_views() {
    let _trusted = common::trusting_guards();
    // No unrelated class: a subclass then its subclass (the most derived,
    // D-428), no branch the unreached view takes.
    lowered(
        "class C {\n  c = 1;\n  m(): number {\n    if (this instanceof D) {\n      if (this instanceof E) {\n        return this.e + this.d;\n      }\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  d = 2;\n}\nclass E extends D {\n  e = 3;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // An unrelated class beside an object type (`"z" in this`) or an
    // interface (a predicate's): the class's and the other class's members
    // read, in a pattern too; the object type's or the interface's member,
    // of no class, the view checked at its use's type (INT-093).
    lowered(
        "interface I {\n  q: number;\n}\nfunction isI(x: object): x is I {\n  return \"q\" in x;\n}\nclass Other {\n  b = 1;\n}\nclass C {\n  j = 5;\n  r(): number {\n    if (this instanceof Other && isI(this)) {\n      const { b } = this;\n      const { j } = this;\n      return b + j + this.b + this.j;\n    }\n    if (this instanceof Other && \"z\" in this) {\n      return this.b + this.j;\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let typed_ast = lowered(
        "class Other {\n  a = 1;\n}\nclass C {\n  m(): unknown {\n    if (this instanceof Other && \"z\" in this) {\n      return this.z;\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        checked_uses(&typed_ast),
        [("Other".to_string(), Type::Unknown, true)]
    );
}

#[test]
fn an_unreached_this_s_value_is_the_class_its_place_takes() {
    // One part (review round 2 and its fix check): a place of the class's
    // own instance (`takeC(this)`, `return this` of a method of `C`) takes
    // the instance as it is, and so does any place the instance is
    // assignable to (a union holding `C`, an object type or an interface
    // of its members, `Readonly<C>`, `object`); one of the other class's,
    // the part; with no place, the part (the base's, I-378).
    let source = "class Other {\n  a = 1;\n}\ninterface HasC {\n  c: number;\n}\nfunction takeC(c: C): number {\n  return c.c;\n}\nfunction take(o: Other): number {\n  return o.a;\n}\nfunction any(o: object): number {\n  return 0;\n}\nfunction union(o: C | undefined): number {\n  return 0;\n}\nfunction shape(o: { c: number }): number {\n  return o.c;\n}\nfunction has(o: HasC): number {\n  return o.c;\n}\nfunction ro(o: Readonly<C>): number {\n  return o.c;\n}\nclass C {\n  c = 3;\n  m(): number {\n    if (this instanceof Other) {\n      const x: C | null = this;\n      const y = this;\n      return takeC(this) + take(this) + any(this) + union(this) + shape(this) + has(this) + ro(this) + (x === null ? 0 : 1) + y.a;\n    }\n    return 0;\n  }\n  me(): C {\n    if (this instanceof Other) {\n      return this;\n    }\n    return this;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let names: Vec<String> = this_narrowed_to(&typed_ast)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    // (`take(this)` and `const y = this`, the part.)
    assert_eq!(names, ["Other", "Other"]);
    // A place the intersection fits and no one class does (`{ a; c }`):
    // the part checked as the place's type (INT-090, D-539,
    // `lowering_unreached_this_forms`).
    lowered(
        "class Other {\n  a = 1;\n}\nfunction both(o: { a: number; c: number }): number {\n  return o.a + o.c;\n}\nclass C {\n  c = 3;\n  m(): number {\n    if (this instanceof Other) {\n      return both(this);\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
}

#[test]
fn an_unreached_this_s_member_typed_by_its_class_s_this_reads_that_class() {
    // A member of the other class typed by its `this` (the checker's copy
    // at `this & Other`, review round 2): read off the part, as at the
    // base.
    let typed_ast = lowered(
        "class Other {\n  a = 1;\n  self(): this {\n    return this;\n  }\n  get me(): this {\n    return this;\n  }\n}\nclass C {\n  c = 3;\n  m(): number {\n    if (this instanceof Other) {\n      return this.self().a + this.me.a + this[\"self\"]().self().a + this.c;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(this_narrowed_to(&typed_ast).len(), 3);
}

#[test]
fn a_generic_part_s_value_pattern_and_called_member_are_checked_at_their_place() {
    // A part viewed at its constraints (review round 2; INT-093, I-449),
    // each read of `this` row `any-ban`'s error (STC0065, O-04, PRF-015):
    // a call on a member read at its constraints (whose arguments
    // TypeScript types `any`) still lowers as the view of `this` checked
    // at the place's type, and a write of the read member as the view
    // itself.
    const BOX: &str = "this & Box<any>";
    let source = |body: &str| {
        format!(
            "class Box<T extends string> {{\n  k: T[] = [];\n  n = 1;\n}}\nfunction take(b: {{ k: number[] }}): number {{\n  return b.k.length;\n}}\nclass C {{\n  m(): number {{\n    if (this instanceof Box) {{\n      {body}\n    }}\n    return 8;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    assert_eq!(
        checked_uses(&banned(&source("return this.k.indexOf(5);"), BOX, 1)),
        [("Box".to_string(), Type::Number, true)]
    );
    let typed_ast = banned(&source("this.k.length = 0;\n      return 0;"), BOX, 1);
    assert!(checked_uses(&typed_ast).is_empty());
    assert_eq!(
        this_narrowed_to(&typed_ast),
        [("Box".to_string(), vec![Type::String])]
    );
    // The value as an argument or a pattern's value at another type than
    // TypeScript's, a pattern of a member of no type parameter and a
    // read's member, a pattern of a name TypeScript types `any`: the error
    // covers them, each the error's placeholder (no checked use, no
    // refusal; the pattern's names are its).
    for (body, reads, covered) in [
        ("return take(this);", 1, vec!["take(this)"]),
        (
            "const { k }: { k: number[] } = this;\n      return k.length;",
            1,
            vec!["this"],
        ),
        (
            "const { n } = this;\n      return n + this.k.length;",
            2,
            vec!["this", "this"],
        ),
        (
            "const { k } = this;\n      return k.length;",
            1,
            vec!["const { k } = this;", "return k.length;"],
        ),
    ] {
        let source = source(body);
        let typed_ast = banned(&source, BOX, reads);
        assert!(checked_uses(&typed_ast).is_empty(), "{body}");
        assert_eq!(placeholders(&source, &typed_ast), covered, "{body}");
    }
    // A name TypeScript types `any` by its value of no place (`const v =
    // this`): the error at the read covers the name's type too, as it does
    // a name's narrowed to a generic class (`const v = x` of `x instanceof
    // Box`), no refusal of the type `this & Box<any>`.
    banned(&source("const v = this;\n      return v.n;"), BOX, 1);
}

#[test]
fn a_class_s_own_member_of_a_narrowed_this_reads_the_instance() {
    // In a branch no value reaches, a member the class declares at a type
    // TypeScript's intersection narrows (`(number | string) & number`):
    // the instance as it is, in each form (rust review, round 1). Of a
    // `this` narrowed by two `in` guards (`this & Record<"a", unknown> &
    // Record<"t", unknown>`), the instance's member (an internal failure
    // at the base).
    lowered(
        "class Other {\n  a: number = 1;\n}\nclass C {\n  a: number | string = \"s\";\n  r(): number {\n    if (this instanceof Other) {\n      const x: number = this.a;\n      this.a += 1;\n      this.a++;\n      return this.a + this[\"a\"] + x + (() => this.a)() + (this.a)!;\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    lowered(
        "class C {\n  v = 1;\n  n(): number {\n    return this.v;\n  }\n  m(): number {\n    if (\"a\" in this && \"t\" in this) {\n      return this.n() + this.v;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
}

#[test]
fn a_narrowed_this_s_member_by_a_key_of_one_literal_type_runs_the_key_after_this() {
    let _trusted = common::trusting_guards();
    // I-434: a read, a write, a call, and through `!` and `?.`, each by
    // the value's class, the key run once after `this` is held.
    let typed_ast = lowered(
        "let log = \"\";\nfunction key<T extends string>(k: T): T {\n  log += \"k\";\n  return k;\n}\nclass C {\n  r(): string {\n    if (\"z\" in this) {\n      return String(this[key(\"z\")]);\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  z = 3;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(key_runs_after_this(&typed_ast));
    let typed_ast = lowered(
        "let log = \"\";\nfunction key<T extends string>(k: T): T {\n  log += \"k\";\n  return k;\n}\nclass C {\n  isG(): this is { go(): number } {\n    return \"go\" in this;\n  }\n  c(): number {\n    if (this.isG()) {\n      return this[key(\"go\")]();\n    }\n    return -1;\n  }\n}\nclass G extends C {\n  go(): number {\n    return 6;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(key_runs_after_this(&typed_ast));
    for source in [
        "const K = \"z\";\nclass C {\n  w(): string {\n    if (\"z\" in this) {\n      this[K] = 5;\n      return String(this[K]);\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  z: unknown = 3;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "const K = \"go\";\nclass C {\n  isG(): this is { go?(): number } {\n    return true;\n  }\n  a(): number {\n    if (this.isG()) {\n      return this[K]!() + (this[K]?.() ?? 0);\n    }\n    return -1;\n  }\n}\nclass G extends C {\n  go(): number {\n    return 6;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_write_through_the_class_s_type_parameters_is_held_to_the_subclass_s_member() {
    let _fields = common::asserting_fields();
    // I-435: each type parameter of the class as the subclass's `extends`
    // gives it, one named twice or a type of no type parameter.
    for source in [
        "class C<T, U> {\n  w(v: U): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass E<V> extends C<V, V> {\n  z: V;\n  constructor(v: V) {\n    super();\n    this.z = v;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C<T> {\n  w(v: T): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass F extends C<number> {\n  z = 1;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C<T> {\n  w<W extends T>(v: W): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass E<V> extends C<V> {\n  z!: V;\n}\nclass F extends C<number> {\n  z = 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
    ] {
        lowered(source);
    }
    // (A method's type parameter `W extends T`: at the class's parameters,
    // as at the base, D-500, and its constraint at `F extends C<number>`'s.)
    // A value of another type parameter than the one the subclass's member
    // is of is row `narrowed-this-member-write`'s error.
    let found = located(
        "class C<T, U> {\n  w(v: U): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass G<V> extends C<V, string> {\n  z: V;\n  constructor(v: V) {\n    super();\n    this.z = v;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        "'this.z' writes a value of the type 'U' to a member of a narrowed 'this' that the class 'G', which 'this' may be an instance of, declares as 'V'."
    );
}

#[test]
fn the_constructs_lower_in_a_program_with_errors() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // The checker's error alone (INT-026): the lowering adds none. (Of a
    // `this` narrowed to a generic class, row `any-ban`'s error at each
    // read beside it, PRF-015.)
    let generic = "class Other<T> {\n  k: T[] = [];\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      return this.k.length + this.j;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let source = format!("const bad: number = \"x\";\n{generic}");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(
        messages,
        [
            "Type 'string' is not assignable to type 'number'.".to_string(),
            narrowed_any("this & Other<any>"),
            narrowed_any("this & Other<any>"),
        ],
        "{source}"
    );
    for construct in [
        DELETE,
        TWICE,
        "class Other {\n  k = 1;\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { j } = this;\n      return j;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        "const K = \"z\";\nclass C {\n  t(): string {\n    if (\"z\" in this) {\n      return String(this[K]);\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  z = 3;\n}\nfunction main(): number {\n  return 0;\n}\n",
        "class C<T, U> {\n  w(v: U): void {\n    if (\"z\" in this) {\n      this.z = v;\n    }\n  }\n}\nclass E<V> extends C<V, V> {\n  z!: V;\n}\nfunction main(): number {\n  return 0;\n}\n",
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
fn unreached_this_views_of_a_long_member_lower_in_bounded_time() {
    // One member of 2,000 reads of `this` narrowed twice in a branch no
    // value reaches (in one expression, below the checker's limit of flow
    // nodes), and 200 such members: the walk that notes each view visits
    // each node once.
    let mut source = String::from(
        "class Other {\n  a = 1;\n}\nclass Third {\n  t = 2;\n}\nclass C {\n  c = 3;\n  m(): number[] {\n    if (this instanceof Other && this instanceof Third) {\n      return [\n",
    );
    for _ in 0..1000 {
        source.push_str("        this.a, this.t,\n");
    }
    source.push_str("      ];\n    }\n    return [];\n  }\n");
    for index in 0..200 {
        writeln!(
            source,
            "  m{index}(): number {{\n    if (this instanceof Other) {{\n      return this.a;\n    }}\n    return {index};\n  }}"
        )
        .unwrap();
    }
    source.push_str("}\nfunction main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    // Lowered, or a limit of the tree's height: never an internal failure.
    assert!(
        diagnostics
            .iter()
            .all(|d| !d.message.contains("internal") && d.message.contains("limit")),
        "{diagnostics:?}"
    );
}
