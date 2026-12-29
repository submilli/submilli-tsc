//! The unreached `this` forms the full lowering left (INT-097, D-552),
//! through the API: a `this` narrowed in a branch no value reaches
//! (`this instanceof Other` of a class its class neither is nor extends)
//! taken apart by a pattern of a computed name, of an array pattern's
//! element or of a name of a part of no class (I-473); as a comma's value
//! (I-474); a member of it as a destructuring assignment's or a loop
//! head's target (I-475); and a value of TypeScript's `this & Other & …`
//! held in a local, an element or a call's result and taken apart by a
//! pattern (I-476): the tree's form, the refusals left, programs with
//! errors and the bounds. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/803_*`).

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

/// Row `any-ban`'s error (STC0065, PRF-015) at a read of `this` that
/// `instanceof` of a generic class narrows to `ty`, whose type arguments
/// TypeScript gives as `any` (I-035).
fn narrowed_any(ty: &str) -> String {
    format!(
        "TypeScript narrows 'this' here to '{ty}', whose 'any' is excluded from this language profile."
    )
}

/// The type [`GENERIC`] narrows `this` to.
const BOX_ANY: &str = "this & Box<any>";

/// The typed AST of `source`, whose one error is row `any-ban`'s at its
/// one read of `this`, narrowed by [`GENERIC`]: the error covers the
/// lowering's refusals of the read's uses, which add none.
fn banned(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<(&str, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (&source[start..end], diagnostic.message.as_str())
        })
        .collect();
    assert_eq!(
        found,
        [("this", narrowed_any(BOX_ANY).as_str())],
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

/// The class a view or a receiver type is of: a class's instance, or the
/// part a refinement of an intersection views (`Refined { Intersection,
/// part }`), or `"object"` of an object part.
fn viewed_class(ty: &Type) -> String {
    match ty {
        Type::ClassRef { name, .. } | Type::InterfaceRef { name, .. } => name.clone(),
        Type::Refined { ty, .. } => viewed_class(ty),
        Type::Object { .. } => "object".into(),
        other => format!("{other:?}"),
    }
}

/// How a field read's receiver is typed ([`field_reads`]).
#[derive(Debug, PartialEq, Eq)]
enum Receiver {
    /// The view of a held intersection of the classes (and parts) as the
    /// part that declares the member (`Refined { Intersection, part }`).
    Part,
    /// The class's instance refined by its one part (TypeScript's `this &
    /// Other`, `Refined { C, Other }`), held.
    Refined,
    /// A class's instance as it is, `this` viewed as it (`Narrowed`).
    Plain,
    /// The held intersection itself, of a member of its object part.
    Whole,
}

/// Each field read of `name`: the class (or part) its receiver is viewed
/// as (`"whole"` of the intersection itself), and how the receiver is
/// typed.
fn field_reads(typed_ast: &TypedAst, name: &str) -> Vec<(String, Receiver)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess {
                receiver, name: n, ..
            } if n.name == name => {
                let ty = &expr(typed_ast, *receiver).ty;
                Some(match ty {
                    Type::Refined { original, .. }
                        if matches!(**original, Type::Intersection(_)) =>
                    {
                        (viewed_class(ty), Receiver::Part)
                    }
                    Type::Refined { .. } => (viewed_class(ty), Receiver::Refined),
                    Type::Intersection(_) => ("whole".to_string(), Receiver::Whole),
                    _ => (viewed_class(ty), Receiver::Plain),
                })
            }
            _ => None,
        })
        .collect()
}

/// The class each field write of `name` (`AssignField`) views its
/// receiver as.
fn field_writes(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            let stmt = typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap();
            match &stmt.kind {
                TypedStmtKind::AssignField {
                    receiver, name: n, ..
                } if n.name == name => Some(viewed_class(&expr(typed_ast, *receiver).ty)),
                _ => None,
            }
        })
        .collect()
}

/// The class each `Narrowed` of `This` views it as, in the tree's order.
fn this_viewed(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { source, .. }
                if matches!(expr(typed_ast, *source).kind, TypedExprKind::This) =>
            {
                Some(viewed_class(&e.ty))
            }
            _ => None,
        })
        .collect()
}

/// The checked uses of an unreached `this` (D-543): each cast of a
/// `Narrowed` of `This`, with the class it views `this` as and the cast's
/// type.
fn checked_uses(typed_ast: &TypedAst) -> Vec<(String, Type)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                value, target_ty, ..
            } => match &expr(typed_ast, *value).kind {
                TypedExprKind::Narrowed { source, .. }
                    if matches!(expr(typed_ast, *source).kind, TypedExprKind::This) =>
                {
                    Some((viewed_class(&expr(typed_ast, *value).ty), target_ty.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Each `EffectThen` whose effect is a call: the callee's name and what
/// its result is (`"cast"` of a checked use, `"view"` of a `Narrowed` of
/// `This`, `"then"` of another `EffectThen`, else the kind's name).
fn calls_then(typed_ast: &TypedAst) -> Vec<(String, String)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::EffectThen { effect, result } => {
                let TypedExprKind::Call { mangled, .. } = &expr(typed_ast, *effect).kind else {
                    return None;
                };
                let callee = mangled.to_string().rsplit('#').next().unwrap().to_string();
                let then = match &expr(typed_ast, *result).kind {
                    TypedExprKind::Cast { .. } => "cast",
                    TypedExprKind::Narrowed { .. } => "view",
                    TypedExprKind::EffectThen { .. } => "then",
                    TypedExprKind::FieldAccess { .. } => "field",
                    _ => "other",
                };
                Some((callee, then.to_string()))
            }
            _ => None,
        })
        .collect()
}

/// The classes and functions every program here declares: `Other` and
/// `Third` (of `a` at two types, `t` at one, `r` readonly in `Other`
/// alone, `m` a method of `Other` and a field of `Third`, `g` a getter of
/// `Other` and a field of `Third`), the generic `Box` (each read of a
/// `this` narrowed to it row `any-ban`'s error, [`banned`]), the interface
/// `I` and its guard.
const HEADER: &str = "class Other {\n  k = 1;\n  a = 1;\n  t = 5;\n  readonly r: number = 1;\n  m(): number {\n    return 2;\n  }\n  get g(): number {\n    return 1;\n  }\n  only(): number {\n    return 6;\n  }\n}\nclass Third {\n  a = \"x\";\n  t = 2;\n  r = 3;\n  m = (): number => 3;\n  g = 7;\n  only(): number {\n    return 8;\n  }\n}\nclass Box<T extends string> {\n  a!: T;\n  t = 2;\n}\ninterface I {\n  q: number;\n}\nfunction isI(x: unknown): x is I {\n  return x !== null;\n}\nfunction size(n: number): number {\n  return n;\n}\nfunction id<U>(u: U): U {\n  return u;\n}\n";

/// A program whose class `C` (of `members`) has a method whose branch,
/// taken where `guard` holds, runs `body` (then returns 7; the method
/// returns 1 otherwise).
fn program(members: &str, guard: &str, body: &str) -> String {
    format!(
        "{HEADER}class C {{\n  {members}\n  run(): number {{\n    if ({guard}) {{\n      {body}\n      return 7;\n    }}\n    return 1;\n  }}\n}}\nfunction main(): number {{\n  return new C().run() === 1 ? 0 : 9;\n}}\n"
    )
}

const ONE: &str = "this instanceof Other";
const TWO: &str = "this instanceof Other && this instanceof Third";
const BESIDE_IN: &str = "this instanceof Other && \"z\" in this";
const BESIDE_GUARD: &str = "this instanceof Other && isI(this)";
const GENERIC: &str = "this instanceof Box";

#[test]
fn a_held_value_of_two_parts_reads_each_member_through_its_part() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-476.) A value of TypeScript's `this & Other & Third` held in a
    // local, an array's element (a `for…of` head, a callback's parameter),
    // a call's result, a comma's value or a literal's property: the tree's
    // intersection of the classes, each name a pattern reads read by name
    // through the part that declares it (`t`: `Other`, the first).
    for body in [
        "const u = this;\n      const { t } = u;\n      size(t);",
        "for (const { t } of [this]) {\n        size(t);\n      }",
        "[this].forEach(({ t }) => {\n        size(t);\n      });",
        "const { t } = id(this);\n      size(t);",
        "const { p: { t } } = { p: this };\n      size(t);",
        "const [u] = [this];\n      const { t } = u;\n      size(t);",
        "const u = this;\n      let t = 0;\n      ({ t } = u);\n      size(t);",
    ] {
        let typed_ast = lowered(&program("c = 3;", TWO, body));
        assert_eq!(
            field_reads(&typed_ast, "t"),
            [("Other".to_string(), Receiver::Part)],
            "{body}"
        );
    }
    // A pattern of the comma's value itself is a pattern of `this`: the
    // first candidate that has every name, `Other` (INT-090's view), its
    // left operand run first.
    let typed_ast = lowered(&program(
        "c = 3;",
        TWO,
        "const { t } = (size(1), this);\n      size(t);",
    ));
    assert_eq!(
        field_reads(&typed_ast, "t"),
        [("Other".to_string(), Receiver::Plain)]
    );
    // The class's own member, through the class's instance; a member of the
    // second part, through it; a getter of the first part (a field of the
    // second), through the first, as the class's route reads an accessor's
    // property; a field of the second part beside a method of the first,
    // through the second; a readonly field of the first.
    for (name, part) in [
        ("c", "C"),
        ("k", "Other"),
        ("g", "Other"),
        ("m", "Third"),
        ("r", "Other"),
    ] {
        let body = format!("const u = this;\n      const {{ {name} }} = u;\n      size(1);");
        let typed_ast = lowered(&program("c = 3;", TWO, &body));
        assert_eq!(
            field_reads(&typed_ast, name),
            [(part.to_string(), Receiver::Part)],
            "{name}"
        );
    }
    // A rest beside a name, and a read that is no pattern's, lower.
    lowered(&program(
        "c = 3;",
        TWO,
        "const u = this;\n      const { t, ...r } = u;\n      size(t + r.c + r.k);",
    ));
    lowered(&program(
        "c = 3;",
        TWO,
        "const u = this;\n      size(u.t + u.c);",
    ));
    // The value held is the checked use of `this` at TypeScript's type of
    // it, the classes' intersection, unchecked (the back end tests no
    // class).
    let uses = checked_uses(&lowered(&program(
        "c = 3;",
        TWO,
        "const u = this;\n      size(u.t);",
    )));
    assert!(
        matches!(uses.as_slice(), [(viewed, Type::Intersection(parts))] if viewed == "Other" && parts.len() == 3),
        "{uses:?}"
    );
}

#[test]
fn a_held_value_beside_a_part_of_no_class_reads_through_its_part() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-476.) Of one class beside an `in` guard's part (`this & Other &
    // Record<"z", unknown>`, refused with owner INT-097 at the base) or an
    // interface's guard (`this & Other & I`): each name through the part
    // that declares it, the guard's own part too.
    for (guard, body, name, part, receiver) in [
        (
            BESIDE_IN,
            "const u = this;\n      const { t } = u;\n      size(t);",
            "t",
            "Other",
            Receiver::Part,
        ),
        (
            BESIDE_IN,
            "for (const { t } of [this]) {\n        size(t);\n      }",
            "t",
            "Other",
            Receiver::Part,
        ),
        (
            BESIDE_IN,
            "const u = this;\n      const { c } = u;\n      size(c);",
            "c",
            "C",
            Receiver::Part,
        ),
        // (The guard's own part, the object type of `z`: off the held
        // intersection itself, which holds it, as at the base.)
        (
            BESIDE_IN,
            "const u = this;\n      const { z } = u;\n      const v: unknown = z;\n      size(v === 1 ? 1 : 0);",
            "z",
            "whole",
            Receiver::Whole,
        ),
        (
            BESIDE_GUARD,
            "const u = this;\n      const { q, k } = u;\n      size(q + k);",
            "k",
            "Other",
            Receiver::Part,
        ),
    ] {
        let typed_ast = lowered(&program("c = 3;", guard, body));
        assert_eq!(
            field_reads(&typed_ast, name),
            [(part.to_string(), receiver)],
            "{body}"
        );
    }
    // The interface's member, through the interface's part.
    let typed_ast = lowered(&program(
        "c = 3;",
        BESIDE_GUARD,
        "const u = this;\n      const { q } = u;\n      size(q);",
    ));
    assert_eq!(
        field_reads(&typed_ast, "q"),
        [("I".to_string(), Receiver::Part)]
    );
}

#[test]
fn a_method_of_a_held_value_read_as_a_value_is_refused_as_a_kept_method() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-476.) A name every part declares as a method (`only`), or the
    // class's own method, read off a held value by a pattern: JavaScript's
    // unbound method, refused as a plain read of it is (D-353, owner
    // EXT-001), no internal failure (the candidate's before the fix).
    for (members, guard, name) in [
        ("c = 3;", TWO, "only"),
        ("c = 3;", BESIDE_IN, "m"),
        ("c = 3;", ONE, "m"),
        ("c = 3;\n  own(): number {\n    return 1;\n  }", TWO, "own"),
    ] {
        let body = format!("const u = this;\n      const {{ {name} }} = u;\n      size(1);");
        let found = located(&program(members, guard, &body));
        assert_eq!(found.len(), 1, "{name}: {found:#?}");
        assert!(
            found[0]
                .1
                .contains(&format!("the method `{name}` of a value of the type")),
            "{name}: {found:#?}"
        );
    }
    // A call of the method off the held value is no read of it: lowered.
    lowered(&program(
        "c = 3;",
        TWO,
        "const u = this;\n      size(u.only());",
    ));
}

#[test]
fn a_computed_name_and_an_array_element_pattern_of_an_unreached_this_lower() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-473.) A pattern of a computed name (of one literal type, of a
    // constant, of a union of names) and an array pattern's element, of one
    // part and of two: the value checked at TypeScript's type of `this`,
    // each name read through the part that declares it.
    // (Of one part, the tree's `this & Other` is the class's instance
    // refined by the part; of two, or beside an `in` guard, their
    // intersection, read through the part.)
    for (guard, body, name, receiver) in [
        (
            ONE,
            "const { [\"k\"]: v } = this;\n      size(v);",
            "k",
            Receiver::Refined,
        ),
        (
            TWO,
            "const { [\"t\"]: v } = this;\n      size(v);",
            "t",
            Receiver::Part,
        ),
        (
            ONE,
            "const key = \"t\" as const;\n      const { [key]: v } = this;\n      size(v);",
            "t",
            Receiver::Refined,
        ),
        (
            ONE,
            "const [{ k, c }] = [this];\n      size(k + c);",
            "k",
            Receiver::Refined,
        ),
        (
            TWO,
            "const [{ t }] = [this];\n      size(t);",
            "t",
            Receiver::Part,
        ),
        (
            BESIDE_IN,
            "const [{ t, c }] = [this];\n      size(t + c);",
            "t",
            Receiver::Part,
        ),
    ] {
        let typed_ast = lowered(&program("c = 3;", guard, body));
        assert_eq!(
            field_reads(&typed_ast, name),
            [("Other".to_string(), receiver)],
            "{body}"
        );
        assert_eq!(checked_uses(&typed_ast).len(), 1, "{body}");
    }
    // A key of several names: the chain of their names, each read through
    // its part (of two parts, `t` off `Other`, `c` off the class's
    // instance; of one, both off the class's instance refined by it).
    for (guard, receivers) in [
        (
            ONE,
            [
                ("Other".to_string(), Receiver::Refined),
                ("Other".to_string(), Receiver::Refined),
            ],
        ),
        (
            TWO,
            [
                ("Other".to_string(), Receiver::Part),
                ("C".to_string(), Receiver::Part),
            ],
        ),
    ] {
        let typed_ast = lowered(&program(
            "c = 3;",
            guard,
            "const key: \"t\" | \"c\" = size(0) > 2 ? \"t\" : \"c\";\n      const { [key]: v } = this;\n      size(v);",
        ));
        let reads: Vec<(String, Receiver)> = ["t", "c"]
            .iter()
            .flat_map(|name| field_reads(&typed_ast, name))
            .collect();
        assert_eq!(reads, receivers, "{guard}");
    }
    // A name of a part of no class (`"z" in this`, an interface's guard).
    lowered(&program(
        "c = 3;",
        BESIDE_IN,
        "const { z, k } = this;\n      size(k);",
    ));
    lowered(&program(
        "c = 3;",
        BESIDE_GUARD,
        "const { q, k } = this;\n      size(q + k);",
    ));
    // An array literal's `this` read by an operator, of a generic part:
    // row `any-ban`'s error (PRF-015), which covers the read, the error's
    // placeholder (no checked use).
    let source = program(
        "c = 3;",
        GENERIC,
        "const [x] = [this instanceof Other];\n      size(x ? 1 : 0);",
    );
    let typed_ast = banned(&source);
    assert!(checked_uses(&typed_ast).is_empty());
    assert_eq!(placeholders(&source, &typed_ast), ["this"]);
}

#[test]
fn a_comma_s_value_is_checked_at_the_comma_s_place_its_left_operand_kept() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-474.) A generic part's `this` (`this & Box<any>`, row `any-ban`'s
    // error at the read, PRF-015) as a comma's value: a member's receiver
    // through the comma, the error's placeholder; a condition's,
    // `typeof`'s and a statement's value, checked at the comma's place
    // (`unknown`, the view itself), its left operand run first:
    // `EffectThen` of the call and the checked use.
    let source = program("c = 3;", GENERIC, "size((size(1), this).t);");
    let typed_ast = banned(&source);
    assert_eq!(placeholders(&source, &typed_ast), ["this"]);
    for (body, then) in [
        ("if ((size(1), this)) {\n        size(2);\n      }", "cast"),
        (
            "const s = typeof (size(1), this);\n      size(s.length);",
            "cast",
        ),
        ("(size(1), this.a);", "view"),
        (
            "const x: unknown = (size(1), this.a) ?? 0;\n      size(x === 0 ? 1 : 0);",
            "cast",
        ),
    ] {
        let typed_ast = banned(&program("c = 3;", GENERIC, body));
        assert_eq!(
            calls_then(&typed_ast),
            [("size".to_string(), then.to_string())],
            "{body}"
        );
    }
    // Nested commas: each left operand, outermost first, then the use.
    let typed_ast = banned(&program("c = 3;", GENERIC, "(size(1), (size(2), this.a));"));
    assert_eq!(
        calls_then(&typed_ast),
        [
            ("size".to_string(), "view".to_string()),
            ("size".to_string(), "then".to_string())
        ]
    );
    // A comma read through to a use of a type the tree has (a member two
    // parts declare at two types, read by `+`): the operator's use, the
    // comma's left kept.
    let typed_ast = lowered(&program("c = 3;", TWO, "size((size(1), this).a + 1);"));
    assert_eq!(
        calls_then(&typed_ast),
        [("size".to_string(), "cast".to_string())]
    );
    // A pattern of a comma's value whose name is read checked (a name the
    // class and the part declare at two types, TypeScript's `never`): the
    // comma's left runs once, with the value held, not again in the read.
    let typed_ast = lowered(&program(
        "c = 3;\n  k = \"s\";",
        ONE,
        "const { k, t } = (size(1), this);\n      size(t);",
    ));
    let sizes = exprs(&typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Call { mangled, args, .. }
                if mangled.to_string().ends_with("#size")
                    && args.first().is_some_and(|arg| matches!(expr(&typed_ast, *arg).kind, TypedExprKind::Number(n) if n.to_bits() == 1.0_f64.to_bits())))
        })
        .count();
    assert_eq!(sizes, 1);
    assert_eq!(checked_uses(&typed_ast).len(), 1);
    // A comma's value under `!` as a member's receiver: the receiver, of
    // the part, its `this` the error's placeholder.
    let source = program("c = 3;", GENERIC, "size((size(1), this)!.t);");
    let typed_ast = banned(&source);
    assert_eq!(
        field_reads(&typed_ast, "t"),
        [("Box".to_string(), Receiver::Plain)]
    );
    assert_eq!(placeholders(&source, &typed_ast), ["this"]);
    // `this` as a comma's left operand: its own use, at TypeScript's type.
    lowered(&program("c = 3;", TWO, "(this, size(1));"));
    // A left operand the lowering refuses (an object literal's accessor;
    // a written `any` is row `any-ban`'s error now, PRF-015, and `==`
    // lowers since PRF-003): its own refusal alone, the checked use's not
    // (as a comma's, `lower_comma`).
    assert_eq!(
        located(&program(
            "c = 3;",
            TWO,
            "size((({ get v(): number { return 1; } }).v, this).a + 1);"
        )),
        [(
            "get v(): number { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
    // Of two parts, a comma's value held: the classes' intersection.
    let typed_ast = lowered(&program(
        "c = 3;",
        TWO,
        "const u = (size(1), (size(2), this));\n      size(u.t);",
    ));
    assert_eq!(calls_then(&typed_ast).len(), 2);
}

#[test]
fn a_member_target_of_a_pattern_or_a_loop_head_writes_the_part_that_declares_it() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-475.) A member of an unreached `this` as a destructuring
    // assignment's target (with a default too, nested), or a `for…of`
    // head's: written through the first of the class's instance and the
    // parts that declares it writable at a type TypeScript's type of the
    // access is assignable to: the class's own `a` (TypeScript's `never` of
    // two parts), `Other`'s `a` where the class has none, `Third`'s `r`
    // (readonly in `Other`), `t` of one part beside an `in` guard.
    for (members, guard, body, name, part) in [
        ("a = 1;", TWO, "for (this.a of [] as never[]) {}", "a", "C"),
        ("a = 1;", TWO, "[this.a] = [1 as never];", "a", "C"),
        (
            "a = 1;",
            TWO,
            "({ a: this.a } = { a: 1 as never });",
            "a",
            "C",
        ),
        ("c = 3;", TWO, "[this.a] = [1 as never];", "a", "Other"),
        (
            "c = 3;",
            TWO,
            "({ p: this.a } = { p: 1 as never });",
            "a",
            "Other",
        ),
        (
            "c = 3;",
            TWO,
            "for (this.a of [] as never[]) {}",
            "a",
            "Other",
        ),
        ("c = 3;", TWO, "[[this.a]] = [[1 as never]];", "a", "Other"),
        ("c = 3;", TWO, "[this.r] = [1 as never];", "r", "Third"),
        ("c = 3;", TWO, "[this.t = 3] = [];", "t", "Other"),
        ("c = 3;", BESIDE_IN, "[this.t] = [2];", "t", "Other"),
        ("c = 3;", ONE, "for (this.t of [1, 2]) {}", "t", "Other"),
    ] {
        let typed_ast = lowered(&program(members, guard, body));
        assert_eq!(field_writes(&typed_ast, name), [part.to_string()], "{body}");
    }
    // Of a generic part, TypeScript's `any`: row `any-ban`'s error at the
    // read of `this` (PRF-015), which covers the target (the write at the
    // member's type at its constraints before), the error's placeholder.
    for (body, covered) in [
        ("for (this.a of [\"x\"]) {}", "this"),
        (
            "({ a: this.a } = { a: \"x\" });",
            "({ a: this.a } = { a: \"x\" });",
        ),
        ("[this.a = \"y\"] = [];", "[this.a = \"y\"] = [];"),
        ("[this.t] = [4];", "[this.t] = [4];"),
    ] {
        let source = program("c = 3;", GENERIC, body);
        let typed_ast = banned(&source);
        assert_eq!(placeholders(&source, &typed_ast), [covered], "{body}");
    }
}

#[test]
fn a_generic_target_written_what_its_constraint_does_not_take_is_refused() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (I-475.) A generic part's member written a value its type at the
    // constraints does not take (TypeScript's `any` takes it): row
    // `any-ban`'s error at the read of `this` (I-287, PRF-015), which
    // covers the lowering's refusal of the write in each route (no
    // refusal, no ill-typed write: the write is the error's placeholder).
    for body in [
        "for (this.a of [5]) {}",
        "({ a: this.a } = { a: 5 });",
        "[this.a] = [5];",
        "[this.a = 5] = [];",
        "for (this.a in { p: 1 }) {}",
    ] {
        let source = program("c = 3;", GENERIC, body).replace("a!: T;", "a!: T;\n  b!: T;");
        let source = if body.contains(" in ") {
            source.replace("class Box<T extends string>", "class Box<T extends \"x\">")
        } else {
            source
        };
        let typed_ast = banned(&source);
        assert_eq!(placeholders(&source, &typed_ast), [body], "{body}");
    }
}

#[test]
fn the_forms_lower_in_a_program_with_errors() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (INT-026.) The checker's error alone: an array pattern of the value
    // itself (TS2488), a name no part has off a held value (TS2339), a
    // comma's left operand of a wrong argument (TS2345), a `for…in` head of
    // a member of no string type (TS2405).
    for body in [
        "const [x] = this;",
        "const u = this;\n      const { zz } = u;",
        "size((size(\"x\"), this).t);",
        "for (this.t in {}) {}",
        "[this.zz] = [1];",
    ] {
        let source = program("c = 3;", TWO, body);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{body}\n{diagnostics:#?}");
        assert!(
            !diagnostics[0]
                .message
                .contains("this compiler cannot lower")
                && !diagnostics[0].message.contains("internal"),
            "{body}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn the_forms_lower_in_bounded_time() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // A pattern of 500 names off a held value of two parts whose first
    // declares them, and 300 nested commas around `this`: linear walks
    // (the parts once per name; the commas once per use), or the tree's
    // height limit, no failure.
    let mut fields = String::new();
    for i in 0..500 {
        writeln!(fields, "  f{i} = {i};").unwrap();
    }
    let names: Vec<String> = (0..500).map(|i| format!("f{i}")).collect();
    let body = format!(
        "const u = this;\n      const {{ {} }} = u;\n      size(f0);",
        names.join(", ")
    );
    let source = program("c = 3;", TWO, &body)
        .replace("class Other {\n", &format!("class Other {{\n{fields}"));
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(60));
    let mut nested = "this.a".to_string();
    for _ in 0..300 {
        nested = format!("(size(1), {nested})");
    }
    let source = program("c = 3;", GENERIC, &format!("{nested};"));
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(started.elapsed() < std::time::Duration::from_secs(60));
    assert!(
        diagnostics.iter().all(|d| !d.message.contains("internal")
            && !d.message.contains("this compiler cannot lower")),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_held_member_reads_the_part_whose_type_typescript_s_read_holds() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (D-595, the guard audit.) A member a part declares optional (`k?:
    // number` of `Other`) and another required (`k = 4` of `Third`):
    // TypeScript reads `number`, which `Third`'s field holds: the pattern's
    // and the plain read through `Third`, not the first part.
    let source = program(
        "c = 3;",
        TWO,
        "const u = this;\n      const { k } = u;\n      size(k + u.k);",
    )
    .replace("class Other {\n  k = 1;", "class Other {\n  k?: number;")
    .replace("class Third {\n", "class Third {\n  k = 4;\n");
    let typed_ast = lowered(&source);
    assert_eq!(
        field_reads(&typed_ast, "k"),
        [
            ("Third".to_string(), Receiver::Part),
            ("Third".to_string(), Receiver::Part)
        ]
    );
    // A member no part declares at a type TypeScript's read holds (`a` of
    // `number` and of `string`, TypeScript's `never`): through the first
    // part that declares it, as a held `this & Other`'s one part is read
    // (I-522), the pattern's read and the plain one.
    for body in [
        "const u = this;\n      const { a } = u;\n      const n: never = a;",
        "const u = this;\n      const n: never = u.a;",
    ] {
        let typed_ast = lowered(&program("c = 3;", TWO, body));
        assert_eq!(
            field_reads(&typed_ast, "a"),
            [("Other".to_string(), Receiver::Part)],
            "{body}"
        );
    }
    // A field called off a held value through its part, and the class's own
    // method called off it, lower.
    lowered(
        &program(
            "c = 3;\n  own(): number {\n    return 1;\n  }",
            TWO,
            "const u = this;\n      size(u.h(size(1)) + u.own());",
        )
        .replace(
            "class Third {\n",
            "class Third {\n  h = (n: number): number => n;\n",
        ),
    );
    // A key of the part's name and the guard's own beside an `in` guard.
    lowered(&program(
        "c = 3;",
        BESIDE_IN,
        "const key: \"t\" | \"z\" = size(0) > 2 ? \"t\" : \"z\";\n      const u = this;\n      const { [key]: v } = u;\n      const w: unknown = v;\n      size(w === 1 ? 1 : 0);",
    ));
    // A slot that lowers, the intersection's: the checked use at it.
    let uses = checked_uses(&lowered(&program(
        "c = 3;",
        TWO,
        "const xs: (Other & Third)[] = [this];\n      size(xs.length);",
    )));
    assert_eq!(uses.len(), 1, "{uses:?}");
    // A generic part's `this` as an array's element, TypeScript's `this &
    // Box<any>`: row `any-ban`'s error at the read (I-287, PRF-015), which
    // covers the lowering's refusals of the pattern and its names.
    let source = program("c = 3;", GENERIC, "const [{ t }] = [this];\n      size(t);");
    let typed_ast = banned(&source);
    assert_eq!(
        placeholders(&source, &typed_ast),
        ["const [{ t }] = [this];", "size(t);"]
    );
}

#[test]
fn a_target_s_write_takes_the_write_type_and_the_part_that_holds_the_value() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (D-595, the guard audit.) A setter wider than its getter takes the
    // setter's type; a getter-only part is no target (`Third`'s `g`); a
    // `for…in` head's string, through `Third`'s `a = "x"`.
    let with_w = |source: String| {
        source.replace(
            "  only(): number {\n    return 6;\n  }\n}",
            "  only(): number {\n    return 6;\n  }\n  get w(): number {\n    return 1;\n  }\n  set w(v: number | string) {}\n}",
        )
    };
    for (members, guard, body, name, part) in [
        ("c = 3;", ONE, "[this.w] = [\"s\"];", "w", "Other"),
        ("c = 3;", TWO, "[this.g] = [7];", "g", "Third"),
        (
            "c = 3;",
            "this instanceof Third",
            "for (this.a in { p: 1 }) {}",
            "a",
            "Third",
        ),
    ] {
        let typed_ast = lowered(&with_w(program(members, guard, body)));
        assert_eq!(field_writes(&typed_ast, name), [part.to_string()], "{body}");
    }
    // A part at its type's own arguments beside a generic part at its
    // constraints, a `for…in` head's string through a generic part, a
    // target through a comma: each read of a `this` narrowed to `Box` is
    // row `any-ban`'s error (PRF-015), which covers the write (the error's
    // placeholder), of the target or of its `this`.
    let source = with_w(program(
        "c = 3;",
        "this instanceof Box && this instanceof Other",
        "[this.a] = [1];",
    ));
    assert_eq!(
        located(&source),
        [
            ("this".to_string(), narrowed_any(BOX_ANY)),
            ("this".to_string(), narrowed_any("this & Box<any> & Other")),
        ]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(placeholders(&source, &typed_ast), ["[this.a] = [1];"]);
    for (body, covered) in [
        ("for (this.a in { p: 1 }) {}", "this"),
        (
            "[(size(1), this).a] = [\"x\"];",
            "[(size(1), this).a] = [\"x\"];",
        ),
    ] {
        let source = with_w(program("c = 3;", GENERIC, body));
        let typed_ast = banned(&source);
        assert_eq!(placeholders(&source, &typed_ast), [covered], "{body}");
    }
    // A target by a key of several names: through the first part that
    // declares each writable (the base refused it).
    let typed_ast = lowered(&program(
        "c = 3;\n  run2(key: \"a\" | \"t\"): number {\n    if (this instanceof Other && this instanceof Third) {\n      [this[key]] = [1 as never];\n      for (this[key] of [] as never[]) {\n      }\n    }\n    return 0;\n  }",
        ONE,
        "size(1);",
    ));
    assert_eq!(this_viewed(&typed_ast), ["Other", "Other", "Other"]);
    // A key one of whose names no class part declares (`q`, the interface
    // guard's): refused, the base's refusal, with its owner (I-522).
    let found = located(&program(
        "c = 3;\n  run2(key: \"q\" | \"k\"): number {\n    if (this instanceof Other && isI(this)) {\n      [this[key]] = [1];\n    }\n    return 0;\n  }",
        ONE,
        "size(1);",
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        not_lowered(
            "the member `this[key]` of `this` narrowed in a branch no value reaches, by a key that names no one member"
        )
    );
    // A target only a part of no class declares (an interface's, an `in`
    // guard's): refused with its owner (I-522).
    for (guard, body) in [
        (BESIDE_GUARD, "[this.q] = [1];"),
        (BESIDE_IN, "[this.z] = [1];"),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(&program("c = 3;", guard, body), FILE);
        assert_eq!(diagnostics.len(), 1, "{body}\n{diagnostics:#?}");
        assert!(
            diagnostics[0].notes[0].1.contains("I-522, owner INT-102"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn a_target_through_a_generic_part_is_the_any_bans_to_cover() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (D-595, the guard audit; PRF-015.)
    // The class's own member under a generic part, TypeScript's `any` (of
    // `Box<any>`), written in every route, a value its own type takes or
    // not: the error covers the write (refused before where the value is
    // not of its type).
    for (members, body, covered) in [
        (
            "a = \"s\";",
            "for (this.a of [5]) {}",
            "for (this.a of [5]) {}",
        ),
        (
            "a = 1;",
            "for (this.a in { p: 1 }) {}",
            "for (this.a in { p: 1 }) {}",
        ),
        ("a = \"s\";", "[this.a] = [5];", "[this.a] = [5];"),
        ("a = \"s\";", "for (this.a of [\"x\"]) {}", "this"),
    ] {
        let source = program(members, GENERIC, body);
        let typed_ast = banned(&source);
        assert_eq!(placeholders(&source, &typed_ast), [covered], "{body}");
    }
    // The generic part's own in the other write routes: a rest, an object
    // pattern's default, an assigned pattern of a loop head, a target
    // through a comma, under `!`: the error covers the write (refused
    // before).
    for body in [
        "[...this.a] = [\"x\"];",
        "({ a: this.a = 5 } = { a: \"x\" });",
        "for ([this.a] of [[5]]) {}",
        "[(size(1), this).a] = [5];",
        "[this.a!] = [5];",
    ] {
        let source = program("c = 3;", GENERIC, body);
        let typed_ast = banned(&source);
        assert_eq!(placeholders(&source, &typed_ast), [body], "{body}");
    }
}

#[test]
fn a_comma_s_left_operand_keeps_its_error_and_the_height_bound() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // A comma's left operand the checker reports at (TS2345): its error,
    // beside row `any-ban`'s at the read of `this` narrowed to `Box`
    // (PRF-015), none of the lowering's. 1,100 nested commas around a use:
    // the tree's height limit, no failure.
    assert_eq!(
        located(&program("c = 3;", GENERIC, "(size(\"x\"), this.a);")),
        [
            (
                "\"x\"".to_string(),
                "Argument of type 'string' is not assignable to parameter of type 'number'."
                    .to_string()
            ),
            ("this".to_string(), narrowed_any(BOX_ANY)),
        ]
    );
    let mut nested = "this.a".to_string();
    for _ in 0..1100 {
        nested = format!("(size(1), {nested})");
    }
    let source = program("c = 3;", GENERIC, &format!("{nested};"));
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{diagnostics:#?}");
    assert_eq!(messages[0], narrowed_any(BOX_ANY), "{diagnostics:#?}");
    assert!(
        messages[1].contains("lowered expression nesting exceeds the compiler limit"),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_reachable_value_of_this_and_an_interface_reads_as_at_the_base() {
    // (Review round 1.) A value of `this & J` that no narrowing to an
    // unrelated class makes (a generic call's result, a guard that tells the
    // truth) is no unreached `this`: its members read, called and written as
    // at the base, no view through a part.
    let tag = "interface J {\n  r: number;\n}\nfunction tagJ<T>(x: T): T & J {\n  return Object.assign(x as object, { r: 5 }) as T & J;\n}\n";
    for body in [
        "return tagJ(this).r;",
        "const u = tagJ(this);\n    u.r = 6;\n    return u.r;",
        "const u = tagJ(this);\n    const { r } = u;\n    return r;",
    ] {
        let source = format!(
            "{tag}class C {{\n  c = 3;\n  f(): number {{\n    {body}\n  }}\n}}\nfunction main(): number {{\n  return new C().f();\n}}\n"
        );
        lowered(&source);
    }
    // A computed key of several names of the class's own `this` (the base
    // failed internally): by the chain of the names.
    for body in [
        "const { [key]: v } = this;\n    return v;",
        "const u = this;\n    const { [key]: v } = u;\n    return v;",
        "const { [key]: v } = id(this);\n    return v;",
    ] {
        let source = format!(
            "function id<U>(u: U): U {{\n  return u;\n}}\nclass C {{\n  c = 3;\n  d = 4;\n  f(key: \"c\" | \"d\"): number {{\n    {body}\n  }}\n}}\nfunction main(): number {{\n  return new C().f(\"d\");\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(field_reads(&typed_ast, "c").len(), 1, "{body}");
        assert_eq!(field_reads(&typed_ast, "d").len(), 1, "{body}");
    }
}

#[test]
fn the_round_two_forms_lower_or_are_refused_as_at_the_base() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // (Review round 2.) A held value of two parts TypeScript reduces to
    // `never` (literal discriminants): no part's view reads it by a key,
    // so `this` stays refused as at the base, no internal failure; of one
    // part beside an `in` guard, it lowers.
    let disc = |source: String| {
        source
            .replace("class Other {\n", "class Other {\n  kind: \"o\" = \"o\";\n")
            .replace("class Third {\n", "class Third {\n  kind: \"t\" = \"t\";\n")
    };
    let body = "const u = this;\n      size(u[\"t\"]);";
    assert_eq!(
        located(&disc(program("c = 3;", TWO, body))),
        [(
            "this".to_string(),
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
    );
    lowered(&disc(program("c = 3;", BESIDE_IN, body)));
    // A write to a held value through the part that declares it writable:
    // `Third`'s field `g` beside `Other`'s getter, `Third`'s `r` beside
    // `Other`'s readonly one.
    for (body, name) in [
        ("const u = this;\n      u.g = 4;", "g"),
        ("const u = this;\n      [u.g] = [4];", "g"),
        ("const u = this;\n      u.r = 3;", "r"),
    ] {
        let typed_ast = lowered(&program("c = 3;", TWO, body));
        assert_eq!(
            field_writes(&typed_ast, name),
            ["Third".to_string()],
            "{body}"
        );
    }
    // A reached `this` narrowed to a subclass, taken apart by a key of
    // several names (the base failed internally): by the chain of names.
    for body in [
        "const u = this;\n      const { [key]: v } = u;\n      return v + 3;",
        "const { [key]: v } = id(this);\n      return v + 3;",
        "for (const { [key]: v } of [this]) {\n        return v + 3;\n      }",
    ] {
        let source = format!(
            "function id<U>(u: U): U {{\n  return u;\n}}\nclass C {{\n  c = 3;\n  f(key: \"c\" | \"d\"): number {{\n    if (this instanceof D) {{\n      {body}\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  d = 4;\n}}\nfunction main(): number {{\n  return new D().f(\"d\");\n}}\n"
        );
        lowered(&source);
    }
    // A computed key the checker reports at (TS2304): its errors alone.
    let (_, diagnostics) = typecheck_to_typed_ast(
        "class C {\n  c = 3;\n  f(): number {\n    const { [key2]: v } = this;\n    return 1;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        FILE,
    );
    assert!(
        !diagnostics.is_empty()
            && diagnostics
                .iter()
                .all(|d| !d.message.contains("internal") && !d.message.contains("cannot lower")),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_held_this_narrowed_to_a_subclass_beside_a_part_keeps_the_base_s_refusal() {
    // (Review round 3.) A held `this & D …` of a subclass `D`, which a
    // value reaches (beside an `in` guard's or an interface's part, or of
    // `tagJ`), read by a pattern through the base constraint of its `this`:
    // refused with its owner, as at the base (I-523), never an internal
    // failure.
    let source = |guard: &str, body: &str| {
        format!(
            "interface J {{\n  j: number;\n}}\nfunction tagJ<T>(x: T): T & J {{\n  return x as T & J;\n}}\nclass C {{\n  c = 3;\n  run(): number {{\n    if ({guard}) {{\n      {body}\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  d = 6;\n}}\nfunction main(): number {{\n  return new D().run();\n}}\n"
        )
    };
    for (guard, body, held) in [
        (
            "this instanceof D && \"z\" in this",
            "const u = this;\n      const { d } = u;\n      return d;",
            "this & D & Record<\"z\", unknown>",
        ),
        (
            "this instanceof D",
            "const { d, c } = tagJ(this);\n      return d + c;",
            "this & D & J",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(&source(guard, body), FILE);
        assert!(!diagnostics.is_empty(), "{body}");
        for diagnostic in &diagnostics {
            assert_eq!(
                diagnostic.message,
                not_lowered(&format!(
                    "a member of a narrowed `this` held at the type `{held}`"
                )),
                "{body}"
            );
            assert!(
                diagnostic.notes[0].1.contains("I-523, owner INT-102"),
                "{diagnostics:#?}"
            );
        }
    }
    // A directive's hidden error on a target of a non-generic part's
    // `never`-reduced `any`: the type's refusal, no generic part's text.
    let found = located(
        &program(
            "kind: \"c\" = \"c\";",
            ONE,
            "// @ts-ignore\n      [this.t] = [\"s\"];",
        )
        .replace("class Other {\n", "class Other {\n  kind: \"o\" = \"o\";\n"),
    );
    assert!(
        found
            .iter()
            .all(|(_, m)| !m.contains("generic class") && !m.contains("internal")),
        "{found:#?}"
    );
}

#[test]
fn a_reachable_this_beside_a_part_of_no_class_reads_a_key_by_its_names() {
    let _trusted = common::trusting_guards();
    // (Review round 4, D-597 (3).) A computed key of several names of a
    // `this` held at `this & J` (an interface guard) or at `this &
    // Record<"z", unknown>` (an `in` guard), which a value reaches: the
    // chain of the key's names, each read off the class's instance (the
    // base read it by index beside one guard and failed internally beside
    // both).
    for guard in ["isJ(this)", "\"z\" in this", "isJ(this) && \"z\" in this"] {
        for body in [
            "const { [key]: v } = this;\n      return v;",
            "const u = this;\n      const { [key]: v } = u;\n      return v;",
            "for (const { [key]: v } of [this]) {\n        return v;\n      }",
        ] {
            let source = format!(
                "interface J {{\n  j: number;\n}}\nfunction isJ(x: unknown): x is J {{\n  return x !== null;\n}}\nclass C {{\n  c = 3;\n  d = 4;\n  f(key: \"c\" | \"d\"): number {{\n    if ({guard}) {{\n      {body}\n    }}\n    return 0;\n  }}\n}}\nfunction main(): number {{\n  return new C().f(\"d\");\n}}\n"
            );
            let typed_ast = lowered(&source);
            assert_eq!(field_reads(&typed_ast, "c").len(), 1, "{guard}: {body}");
            assert_eq!(field_reads(&typed_ast, "d").len(), 1, "{guard}: {body}");
        }
    }
}
