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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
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
fn a_delete_of_a_member_a_subclass_declares_otherwise_is_refused_by_its_construct() {
    // A required field: JavaScript would remove the property a `D`'s type
    // claims it holds, a write of what its declaration does not hold (row
    // `narrowed-this-member-write`, `Proposed`).
    let source = DELETE.replace("z?: number = 4;", "z: number = 4;");
    let found = located(&source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].0, "delete this.z");
    assert_eq!(
        found[0].1,
        not_lowered(
            "the `delete` of `this.z` of `this` narrowed, which the class `D` declares required"
        )
    );
    assert!(
        found[0].2.contains("narrowed-this-member-write") && found[0].2.contains("PRF-005"),
        "{found:#?}"
    );
    assert_eq!(
        found[1].1,
        not_lowered(
            "the `delete` of `this[key(\"z\")]` of `this` narrowed, which the class `D` declares required"
        )
    );
    // A method or an accessor, whose prototype's member JavaScript keeps:
    // no form yet (I-448). (A method's read as a value is EXT-001's.)
    for member in [
        "z(): number {\n    return 1;\n  }",
        "get z(): number {\n    return 1;\n  }",
    ] {
        let source = DELETE.replace("z?: number = 4;", member);
        let deletes: Vec<String> = located(&source)
            .into_iter()
            .filter(|(text, _, _)| text.starts_with("delete"))
            .map(|(_, message, _)| message)
            .collect();
        assert_eq!(
            deletes,
            [
                not_lowered(
                    "the `delete` of `this.z` of `this` narrowed, which the class `D` declares as a method or an accessor"
                ),
                not_lowered(
                    "the `delete` of `this[key(\"z\")]` of `this` narrowed, which the class `D` declares as a method or an accessor"
                )
            ],
            "{source}"
        );
    }
}

#[test]
fn a_delete_that_names_no_optional_member_keeps_its_routes() {
    // The guard's member required: the `delete`'s own refusal (row
    // `delete`), not the narrowed `this`'s.
    let required = DELETE.replace(
        "this is { z?: number }",
        "this is { z: number | undefined }",
    );
    let found = located(&required);
    assert_eq!(found[0].1, not_lowered("the `delete` of `this.z`"));
    assert!(found[0].2.contains("is a required property"), "{found:#?}");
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
    // A member two classes declare at types whose intersection neither
    // holds (`number & string`), a key that names no one member, a value of
    // several classes, a pattern of names of two classes.
    let both = TWICE.replace("t = 2;", "t = 2;\n  a = \"x\";");
    let found = located(&both);
    assert!(
        found.iter().any(|(text, message, _)| text == "this.a"
            && *message
                == not_lowered(
                    "the member `this.a` of `this` narrowed in a branch no value reaches, which neither its class nor one class it is narrowed to has at the access's type"
                )),
        "{found:#?}"
    );
    let keyed = TWICE
        .replace("m(): unknown {", "m(k: \"a\" | \"t\"): unknown {")
        .replace("this[\"t\"]", "Number(this[k])");
    let found = located(&keyed);
    assert_eq!(
        found
            .iter()
            .map(|(text, message, _)| (text.as_str(), message.clone()))
            .collect::<Vec<_>>(),
        [(
            "this[k]",
            not_lowered(
                "the member `this[k]` of `this` narrowed in a branch no value reaches, by a key that names no one member"
            )
        )]
    );
    // A value of several classes: where its place takes one class's
    // instance (the checker's contextual type), that class's view; where it
    // takes another type, the first candidate assignable to it (the
    // instance for `object`); under `satisfies` (whose own record the use
    // reads), refused (an internal failure at the base, review round 1);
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
    {
        let body = "(this satisfies Other).a";
        let value = TWICE.replace("this.a + this.t + this.c + this[\"t\"]", body) + take;
        let found = located(&value);
        assert_eq!(
            found
                .iter()
                .map(|(text, message, _)| (text.as_str(), message.clone()))
                .collect::<Vec<_>>(),
            [(
                "this",
                not_lowered(
                    "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
                )
            )],
            "{body}"
        );
    }
    lowered(&TWICE.replace(
        "this.a + this.t + this.c + this[\"t\"]",
        "this instanceof Error ? 1 : 0",
    ));
    let pattern = "class Other {\n  k = 1;\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { j, k } = this;\n      return j + k;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found = located(pattern);
    assert_eq!(
        found
            .iter()
            .map(|(text, message, _)| (text.as_str(), message.clone()))
            .collect::<Vec<_>>(),
        [(
            "this",
            not_lowered(
                "a pattern of `this` narrowed in a branch no value reaches, whose names no one class has"
            )
        )]
    );
    // A rest reads every name, and a computed name no one name: no one
    // class's.
    for other in [
        pattern
            .replace("{ j, k }", "{ j, ...k }")
            .replace("j + k", "j + k.k"),
        pattern
            .replace("{ j, k }", "{ [\"k\"]: k }")
            .replace("j + k", "k"),
    ] {
        let found = located(&other);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            found[0].1,
            not_lowered(
                "a pattern of `this` narrowed in a branch no value reaches, whose names no one class has"
            ),
            "{other}"
        );
    }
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
    // I-433: `instanceof` of a generic class gives `any` arguments, which
    // the tree has none of; the class's instance at each type parameter's
    // base constraint (`unknown` where none or where it names a type
    // parameter), a member whose value a member's read takes read at its
    // type there.
    let typed_ast = lowered(
        "class Other<T extends string, U> {\n  k: T[] = [];\n  u?: U;\n  n = 2;\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      const { n } = this;\n      return this.k.length + this.j + n;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let views = this_narrowed_to(&typed_ast);
    assert_eq!(views.len(), 2, "{views:?}");
    assert!(
        views
            .iter()
            .all(|(name, args)| name == "Other" && *args == [Type::String, Type::Unknown]),
        "{views:?}"
    );
    let k = exprs(&typed_ast).into_iter().any(|e| {
        matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "k")
            && e.ty == Type::Array(Box::new(Type::String))
    });
    assert!(k);
    // A constraint that names a type parameter: `unknown`; one that names
    // none: itself.
    for (constraint, argument) in [
        ("T[]", Type::Unknown),
        ("string[]", Type::Array(Box::new(Type::String))),
    ] {
        let typed_ast = lowered(&format!(
            "class Other<T extends string, U extends {constraint}> {{\n  u!: U;\n  n = 1;\n}}\nclass C {{\n  t(): number {{\n    if (this instanceof Other) {{\n      return this.n;\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        ));
        assert_eq!(
            this_narrowed_to(&typed_ast),
            [("Other".to_string(), vec![Type::String, argument])]
        );
    }
    // A member whose value goes anywhere else, read or written, has
    // TypeScript's `any`, whose place the tree has no value of (I-449):
    // refused by its construct.
    for (body, text) in [
        ("const n: number = this.a;\n      return n;", "this.a"),
        ("return String(this.a).length;", "this.a"),
        ("this.a = \"s\";\n      return 1;", "this.a"),
        ("this.a = 5;\n      return 1;", "this.a"),
    ] {
        let found = located(&format!(
            "class Other<T extends string> {{\n  a!: T;\n}}\nclass C {{\n  t(): number {{\n    if (this instanceof Other) {{\n      {body}\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        ));
        assert_eq!(found.len(), 1, "{body}: {found:#?}");
        assert_eq!(found[0].0, text, "{body}: {found:#?}");
        // (A read's own type, `any`, refused first; a write's at `this`'s
        // view.)
        assert!(
            found[0].1 == not_lowered("the type `any`")
                || found[0].1
                    == not_lowered(
                        "the member `this.a` of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, used other than as a member's receiver"
                    ),
            "{body}: {found:#?}"
        );
    }
}

#[test]
fn a_this_narrowed_twice_along_one_chain_keeps_its_route_and_parts_of_no_class_are_no_views() {
    // No unrelated class: a subclass then its subclass (the most derived,
    // D-428), no branch the unreached view takes.
    lowered(
        "class C {\n  c = 1;\n  m(): number {\n    if (this instanceof D) {\n      if (this instanceof E) {\n        return this.e + this.d;\n      }\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  d = 2;\n}\nclass E extends D {\n  e = 3;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // An unrelated class beside an object type (`"z" in this`) or an
    // interface (a predicate's): the class's and the other class's members
    // read, in a pattern too; the object type's or the interface's member
    // refused by its construct.
    lowered(
        "interface I {\n  q: number;\n}\nfunction isI(x: object): x is I {\n  return \"q\" in x;\n}\nclass Other {\n  b = 1;\n}\nclass C {\n  j = 5;\n  r(): number {\n    if (this instanceof Other && isI(this)) {\n      const { b } = this;\n      const { j } = this;\n      return b + j + this.b + this.j;\n    }\n    if (this instanceof Other && \"z\" in this) {\n      return this.b + this.j;\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let found = located(
        "class Other {\n  a = 1;\n}\nclass C {\n  m(): unknown {\n    if (this instanceof Other && \"z\" in this) {\n      return this.z;\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        found
            .iter()
            .map(|(text, message, _)| (text.as_str(), message.clone()))
            .collect::<Vec<_>>(),
        [(
            "this.z",
            not_lowered(
                "the member `this.z` of `this` narrowed in a branch no value reaches, which neither its class nor one class it is narrowed to has at the access's type"
            )
        )]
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
    // refused by its construct.
    let found = located(
        "class Other {\n  a = 1;\n}\nfunction both(o: { a: number; c: number }): number {\n  return o.a + o.c;\n}\nclass C {\n  c = 3;\n  m(): number {\n    if (this instanceof Other) {\n      return both(this);\n    }\n    return 0;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(
        found
            .iter()
            .map(|(text, message, _)| (text.as_str(), message.clone()))
            .collect::<Vec<_>>(),
        [(
            "this",
            not_lowered(
                "`this` narrowed in a branch no value reaches, read as a value where no one class it may be an instance of is taken"
            )
        )]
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
fn a_generic_part_s_value_pattern_and_called_member_are_refused() {
    // A part viewed at its constraints (review round 2): its value, a
    // pattern of a member at another type than TypeScript's, a call on a
    // member read at its constraints (whose arguments TypeScript types
    // `any`): refused, none written into a place of another type.
    let source = |body: &str| {
        format!(
            "class Box<T extends string> {{\n  k: T[] = [];\n  n = 1;\n}}\nfunction take(b: {{ k: number[] }}): number {{\n  return b.k.length;\n}}\nclass C {{\n  m(): number {{\n    if (this instanceof Box) {{\n      {body}\n    }}\n    return 8;\n  }}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    for (body, text, construct) in [
        (
            "return take(this);",
            "this",
            "`this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments, read as a value",
        ),
        (
            "const { k }: { k: number[] } = this;\n      return k.length;",
            "this",
            "a pattern of `this` narrowed to a generic class in a branch no value reaches, which TypeScript types by `any` type arguments",
        ),
        ("return this.k.indexOf(5);", "this.k", "the type `any[]`"),
        // (A write of the read member: no view at the constraints, the
        // access's own `any[]`.)
        (
            "this.k.length = 0;\n      return 0;",
            "this.k",
            "the type `any[]`",
        ),
    ] {
        let found = located(&source(body));
        assert_eq!(
            found
                .iter()
                .map(|(text, message, _)| (text.as_str(), message.clone()))
                .collect::<Vec<_>>(),
            [(text, not_lowered(construct))],
            "{body}"
        );
    }
    // A pattern of a member of no type parameter, and a read's member:
    // lowered.
    lowered(&source(
        "const { n } = this;\n      return n + this.k.length;",
    ));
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
    // is of stays refused (row `narrowed-this-member-write`).
    let found = located(
        "class C<T, U> {\n  w(v: U): string {\n    if (\"z\" in this) {\n      this.z = v;\n      return String(this.z);\n    }\n    return \"no\";\n  }\n}\nclass G<V> extends C<V, string> {\n  z: V;\n  constructor(v: V) {\n    super();\n    this.z = v;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        not_lowered(
            "a write of `this.z` of `this` narrowed, of a value the class `G` that declares it does not hold"
        )
    );
    assert!(found[0].2.contains("narrowed-this-member-write"));
}

#[test]
fn the_constructs_lower_in_a_program_with_errors() {
    // The checker's error alone (INT-026): the lowering adds none.
    for construct in [
        DELETE,
        TWICE,
        "class Other<T> {\n  k: T[] = [];\n}\nclass C {\n  j = 5;\n  t(): number {\n    if (this instanceof Other) {\n      return this.k.length + this.j;\n    }\n    return 7;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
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
