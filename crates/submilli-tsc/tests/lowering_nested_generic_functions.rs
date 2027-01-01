//! Generic function types inside other types, through the API (INT-049,
//! D-322, D-327): a generic function type as a member's, an element's, a
//! union member's, a parameter's or a result's type of another type, an
//! alias's body or a type argument, written as `Type::Function` with its
//! `generics` wherever it is; the calls of the values that hold one (a
//! property's, an element's, a result's) at the call's type arguments
//! (`CallClosure.type_args`); the members of an interface's runtime test
//! that are of a generic function type (D-240); a generic value given to
//! a type parameter bounded by a plain function type, which row
//! `generic-value-conversions` rejects (I-232, STC0036); and an object
//! literal of a converted generic property, of the type its converted
//! properties make (I-233). The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/
//! 438_*.ts` to `445_*.ts`), with `session.get<T>` observing the type
//! arguments that reach a body.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{FieldNarrowingTest, TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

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
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expressions(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| (id, typed_ast.try_expr(id).unwrap()))
        .collect()
}

/// The type arguments of each call of a function value, in order.
fn closure_call_type_args(typed_ast: &TypedAst) -> Vec<Vec<Type>> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::CallClosure { type_args, .. } => Some(type_args.clone()),
            _ => None,
        })
        .collect()
}

/// Whether `ty` holds a generic function type below its root.
fn holds_nested_generic_function(ty: &Type) -> bool {
    let mut found = false;
    submilli_front_end::type_size::for_each_child(ty.peel(), |child| {
        found |= child.is_generic_function() || holds_nested_generic_function(child);
    });
    found
}

fn literal(value: f64) -> Type {
    Type::NumberLiteral(submilli_front_end::types::LiteralF64(value))
}

fn plain(params: Vec<Type>, ret: Type) -> Type {
    Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params,
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    }
}

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";

#[test]
fn a_generic_function_type_inside_another_type_is_written_with_its_type_parameters() {
    // A member's, an alias's body, an element's, a union member's, a
    // function type's parameter's and result's, a type argument's: each
    // program lowers, and some expression's type holds the generic
    // function type below its root (an alias's body is the alias's).
    for (declarations, body) in [
        (
            "interface Box {\n  f: <T>(x: T) => T;\n}\n",
            "const b: Box = { f: id };\n  return b.f(3);",
        ),
        (
            "type Id = <T>(x: T) => T;\n",
            "const fs: Id[] = [id];\n  return fs[0](3);",
        ),
        (
            "",
            "const u: (<T>(x: T) => T) | undefined = id;\n  return u === undefined ? 0 : u(3);",
        ),
        (
            "function use(g: (h: <T>(x: T) => T) => number): number {\n  return g(id);\n}\n",
            "return use((h) => h(3));",
        ),
        (
            "function make(): () => <T>(x: T) => T {\n  return () => id;\n}\n",
            "const m = make;\n  return m()()(3);",
        ),
        (
            "function first<A>(xs: A[]): A {\n  return xs[0];\n}\n",
            "return first([id])(3);",
        ),
    ] {
        let source = format!("{ID}{declarations}function main(): number {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            expressions(&typed_ast)
                .iter()
                .any(|(_, e)| holds_nested_generic_function(&e.ty)),
            "{source}"
        );
        assert!(
            closure_call_type_args(&typed_ast)
                .iter()
                .any(|type_args| type_args == &[literal(3.0)]),
            "{source}\n{:#?}",
            closure_call_type_args(&typed_ast)
        );
    }
}

#[test]
fn a_call_of_a_property_that_holds_a_generic_function_passes_the_calls_type_arguments() {
    // Inferred and written type arguments; through a union of receivers
    // that each hold the property, and through an optional property after
    // a test.
    let typed_ast = lowered(&format!(
        "{ID}interface Box {{\n  f: <T>(x: T) => T;\n  g?: <T>(x: T) => T;\n}}\nfunction main(): number {{\n  const b: Box = {{ f: id, g: id }};\n  const s: string = b.f<string>(\"s\");\n  const n = b.f(3);\n  return b.g === undefined ? n : b.g(4) + s.length;\n}}\n"
    ));
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![Type::String], vec![literal(3.0)], vec![literal(4.0)]]
    );
}

#[test]
fn a_type_that_holds_a_generic_function_type_is_written_with_fresh_names_in_scope() {
    // Inside a generic function whose type parameter has the inner one's
    // name, the inner type's are written by names of their own, so that
    // the outer `T` is never captured (the contract's rule).
    let typed_ast = lowered(
        "interface Box<T> {\n  v: T;\n  f: <T>(x: T) => T;\n}\nfunction g<T>(b: Box<T>): T {\n  return b.f(b.v);\n}\nfunction main(): number {\n  return g<number>({ v: 3, f: <U,>(x: U): U => x });\n}\n",
    );
    let mut nested = Vec::new();
    for (_, e) in expressions(&typed_ast) {
        submilli_front_end::type_size::for_each_child(e.ty.peel(), |child| {
            if let Type::Function { generics, .. } = child.peel()
                && !generics.is_empty()
            {
                nested.push(generics.names.clone());
            }
        });
    }
    assert!(!nested.is_empty());
    assert!(
        nested
            .iter()
            .all(|names| names.iter().all(|name| name != "T")),
        "{nested:?}"
    );
}

#[test]
fn an_interfaces_runtime_test_has_its_members_of_generic_function_types() {
    // A generic method (as upstream's `method_value_type` writes it), a
    // property and an index signature of a generic function type, and a
    // generic call signature (upstream's `interface_signature`) are in the
    // test (D-240), each with its type parameters. (The index signature
    // is a number's: one of a string's, which may hold a `toString` the
    // runtime calls on its own, is refused, D-339.)
    let source = "interface G {\n  m<T>(x: T): T;\n  p: <T>(x: T) => T;\n  [k: number]: <T>(x: T) => T;\n}\ninterface C {\n  <T>(x: T): T;\n}\nfunction f(g: G, c: C): G | C {\n  return Math.random() > 2 ? g : c;\n}\n";
    let typed_ast = lowered(source);
    let tests: Vec<_> = typed_ast
        .runtime_type_tests
        .iter()
        .filter_map(|(reference, test)| match test {
            FieldNarrowingTest::Interface(test) => Some((reference.to_string(), test)),
            _ => None,
        })
        .collect();
    let g = tests
        .iter()
        .find(|(reference, _)| reference == "G")
        .map_or_else(|| panic!("{tests:#?}"), |(_, test)| *test);
    for member in ["m", "p"] {
        assert!(
            g.members
                .get(member)
                .is_some_and(|field| field.ty.is_generic_function()),
            "{member}: {g:#?}"
        );
    }
    assert!(
        g.index
            .as_ref()
            .is_some_and(|index| index.value.is_generic_function()),
        "{g:#?}"
    );
    let c = tests
        .iter()
        .find(|(reference, _)| reference == "C")
        .map_or_else(|| panic!("{tests:#?}"), |(_, test)| *test);
    assert!(
        c.call.as_ref().is_some_and(Type::is_generic_function),
        "{c:#?}"
    );
}

#[test]
fn an_object_literal_of_a_converted_generic_property_is_of_its_converted_type() {
    // I-233: the property's value is converted at its contextual type
    // (`InstantiateFunction`), and the literal is of the type its
    // properties make: `f` the converted `(x: number) => number`.
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  const o: {{ f: (x: number) => number }} = {{ f: id }};\n  return o.f(2);\n}}\n"
    ));
    let literal_types: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::ObjectLiteral { .. }))
        .map(|(_, e)| &e.ty)
        .collect();
    let [Type::Object { fields, .. }] = literal_types.as_slice() else {
        panic!("{literal_types:#?}");
    };
    assert_eq!(
        fields["f"].ty,
        plain(vec![Type::Number], Type::Number),
        "{fields:#?}"
    );
}

#[test]
fn a_generic_value_at_a_type_parameter_bounded_by_a_plain_function_type_is_rejected() {
    // I-232: TypeScript infers `F` as the value's own generic type, which
    // the bound admits; the body calls it through the bound, with no type
    // arguments. Row `generic-value-conversions` (G1, through the bound).
    let source = format!(
        "{ID}function f<F extends (x: number) => number>(g: F): number {{\n  return g(1);\n}}\nfunction main(): number {{\n  return f(id);\n}}\n"
    );
    let found = messages(&source);
    assert_eq!(
        found,
        [
            "a value of the type `<T>(x: T) => T` is used as `F`, whose bound `(x: number) => number` takes no type arguments"
        ],
        "{source}"
    );
    // The same given to a tag, a tagged template's substitution, the
    // argument after the template object (INT-045), and to a tag's rest
    // parameter of such elements.
    for tagged in [
        format!(
            "{ID}function f<F extends (x: number) => number>(s: readonly string[], g: F): number {{\n  return g(1);\n}}\nfunction main(): number {{\n  return f`a${{id}}b`;\n}}\n"
        ),
        format!(
            "{ID}function f<F extends (x: number) => number>(s: readonly string[], ...g: F[]): number {{\n  return g.length;\n}}\nfunction main(): number {{\n  return f`a${{id}}b`;\n}}\n"
        ),
    ] {
        assert_eq!(
            messages(&tagged),
            [
                "a value of the type `<T>(x: T) => T` is used as `F`, whose bound `(x: number) => number` takes no type arguments"
            ],
            "{tagged}"
        );
    }
    // The repair: a function of the bound's type that calls the generic one.
    let repair = format!(
        "{ID}function f<F extends (x: number) => number>(g: F): number {{\n  return g(1);\n}}\nfunction main(): number {{\n  return f((x: number) => id(x));\n}}\n"
    );
    lowered(&repair);
    // Nested: a property of a type parameter's bound.
    let nested = format!(
        "{ID}function f<O extends {{ g: (x: number) => number }}>(o: O): number {{\n  return o.g(1);\n}}\nfunction main(): number {{\n  return f({{ g: id }});\n}}\n"
    );
    assert_eq!(messages(&nested).len(), 1, "{nested}");
    // A bound of a generic function type of the value's positions is no
    // form of the row.
    lowered(&format!(
        "{ID}function f<F extends <U>(x: U) => U>(g: F): number {{\n  return g(1);\n}}\nfunction main(): number {{\n  return f(id);\n}}\n"
    ));
}

#[test]
fn nested_generic_types_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    // INT-026.
    for (source, error) in [
        (
            format!(
                "{ID}interface Box {{\n  f: <T>(x: T) => T;\n}}\nfunction main(): number {{\n  const b: Box = {{ f: id }};\n  const s: string = b.f(3);\n  return 0;\n}}\n"
            ),
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            format!(
                "{ID}type Id = <T>(x: T) => T;\nfunction main(): number {{\n  const fs: Id[] = [id];\n  return fs[0]<string>(3);\n}}\n"
            ),
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(found.contains(&error), "{source}\n{found:#?}");
        assert!(
            !found.iter().any(|m| m.starts_with("this compiler")),
            "{source}\n{found:#?}"
        );
        assert!(typed_ast.exprs_len() > 0, "{source}");
    }
}

#[test]
fn many_values_that_hold_generic_functions_lower_in_linear_work() {
    // Interfaces of a generic member, each called through its own value:
    // every flow's walk and every type's lowering once; twice the values
    // in about twice the time.
    let program = |count: usize| {
        let mut source = String::from(ID);
        for index in 0..count {
            writeln!(
                source,
                "interface B{index} {{\n  f: <T>(x: T) => T;\n}}\nconst b{index}: B{index} = {{ f: id }};"
            )
            .unwrap();
        }
        source.push_str("function main(): number {\n  let n = 0;\n");
        for index in 0..count {
            writeln!(source, "  n = n + b{index}.f({index});").unwrap();
        }
        source.push_str("  return n;\n}\n");
        source
    };
    let typed_ast = lowered(&program(1_000));
    assert_eq!(closure_call_type_args(&typed_ast).len(), 1_000);
    let small = lowering_time(&program(1_000));
    let large = lowering_time(&program(2_000));
    assert!(
        large < small.saturating_mul(4),
        "{small} µs, then {large} µs"
    );
}

#[test]
fn a_flow_deeper_than_the_rules_walk_is_refused_not_passed() {
    // I-234: past the rule's walk (64 levels), a generic function held
    // where a plain one is received goes unreported; the lowering, which
    // writes it there, refuses the flow, whose run would reach the
    // function with no type arguments.
    let depth = 70;
    let mut generic = String::from("<T>(x: T) => T");
    let mut plain = String::from("(x: number) => number");
    let mut value = String::from("id");
    for _ in 0..depth {
        generic = format!("{{ a: {generic} }}");
        plain = format!("{{ readonly a: {plain} }}");
        value = format!("{{ a: {value} }}");
    }
    let source = format!(
        "{ID}function main(): number {{\n  const v: {generic} = {value};\n  const w: {plain} = v;\n  return 0;\n}}\n"
    );
    let found = messages(&source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("this compiler cannot lower a value of the type `"),
        "{found:#?}"
    );
}

#[test]
fn a_generic_value_at_an_interface_of_a_generic_call_signature_is_held_as_it_is() {
    // The interface's signature is the value's by position: no
    // instantiation, and a call through the signature passes its type
    // arguments (`GenericMethodCall`; the pin's back end drops them, I-235).
    let typed_ast = lowered(&format!(
        "{ID}interface G {{\n  <T>(x: T): T;\n}}\nfunction pick(g: G): number {{\n  return g<number>(5);\n}}\nfunction main(): number {{\n  return pick(id);\n}}\n"
    ));
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|(_, e)| matches!(e.kind, TypedExprKind::InstantiateFunction { .. }))
    );
    assert!(expressions(&typed_ast).iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::GenericMethodCall { type_args, .. } if type_args == &[Type::Number]
    )));
}

#[test]
fn a_contextual_generic_closure_of_a_generic_parameter_is_of_its_own_type() {
    // The closure takes its contextual signature's type parameters, and
    // its parameter's generic function type is written by the same names
    // in the closure's own type and in the parameter's slot (one name per
    // type parameter).
    let typed_ast = lowered(&format!(
        "{ID}type HO = <A>(f: <B>(x: B) => B, a: A) => A;\nfunction main(): number {{\n  const ho: HO = (f, a) => f(a);\n  return ho(id, 3);\n}}\n"
    ));
    assert!(
        closure_call_type_args(&typed_ast)
            .iter()
            .any(|type_args| type_args == &[literal(3.0)]),
        "{:#?}",
        closure_call_type_args(&typed_ast)
    );
}

#[test]
fn an_intersection_of_the_byte_array_and_an_object_keeps_its_parts() {
    // `Uint8Array & { x?: 1 }` (whose byte array was outside the subset
    // for its generic methods before INT-049) is the intersection of its
    // parts, as an array's is: its elements read by index, its own member
    // by name; through a type parameter's bound too.
    for source in [
        "function read(u: Uint8Array & { x?: 1 }, i: number): number {\n  return u[i] + u.length + (u.x ?? 0);\n}\n",
        "function read<T extends Uint8Array>(u: T & { x?: 1 }, i: number): number {\n  return u[i] + u.length;\n}\n",
        "function read<T extends Uint8Array>(x: (T & { e?: number }) | string, i: number): number | string {\n  return x[i];\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert!(
            expressions(&typed_ast)
                .iter()
                .any(|(_, e)| matches!(e.kind, TypedExprKind::IndexAccess { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_generic_value_whose_parameter_calls_a_generic_function_as_a_plain_one_is_rejected() {
    // Converted at its root, the value's parameter of a plain function
    // type receives the slot's generic one, which its body calls with no
    // type arguments: G1 inside a parameter (the rule's walk of the
    // instance), and the same at a generic slot of its positions.
    for source in [
        format!(
            "{ID}function main(): number {{\n  const f: (h: <U>(x: U) => U) => number = <T,>(h: (x: number) => number): number => h(1);\n  return f(id);\n}}\n"
        ),
        format!(
            "{ID}function main(): number {{\n  const f: <T>(h: <U>(x: U) => U, t: T) => T = <T,>(h: (x: number) => number, t: T): T => t;\n  return f(id, 1);\n}}\n"
        ),
    ] {
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].contains("which takes no type arguments"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_generic_closures_structural_bound_needs_no_shape() {
    // A bound is no value's type (upstream's shapes collect none): a
    // generic closure bounded by a union lowers, where the validator
    // asked for the bound's shape before (an internal failure since
    // INT-038, found by INT-049's sweep of the pin's corpus: ten cases).
    let typed_ast = lowered(
        "function main(): number {\n  const ok = <F extends \"a\" | \"b\">(f: F): number => f.length;\n  return ok(\"a\");\n}\n",
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|(_, e)| matches!(&e.kind, TypedExprKind::Closure { generics, .. } if !generics.constraints.is_empty()))
    );
}

#[test]
fn nested_contextual_closures_of_one_type_parameter_name_it_apart() {
    // Two contextual generic closures, one inside the other, take the
    // same contextual signature's type parameter (TypeScript's
    // `assignContextualParameterTypes`, I-231): the inner one names it
    // afresh, so it binds no name in scope (the pin's
    // `compiler/genericFunctionHasFreshTypeArgs.ts`, whose write of the
    // inner's `y` to the outer's `x` is row
    // `shared-contextual-type-parameters`' error since PRF-017, STC0073:
    // `tests/generic_rules.rs`).
    let typed_ast = lowered(
        "function f(p: <T>(x: T) => void): void {}\nfunction main(): number {\n  f((x) => f((y) => {\n    const z = y;\n  }));\n  return 0;\n}\n",
    );
    let names: Vec<Vec<String>> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure { generics, .. } => Some(generics.names.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_ne!(names[0], names[1], "{names:?}");
}

#[test]
fn a_closure_inside_one_sharing_its_functions_type_parameter_lists_the_functions_by_its_name() {
    // A closure inside the generic function whose type it takes (`const b:
    // typeof id = (y) => …` in `id`) shares the function's type parameter
    // (`assignContextualParameterTypes`) and names it afresh; a closure
    // inside it lists the function's by the function's name, then the
    // closure's (PRF-017, D-901: an internal failure before, "a closure
    // does not list the type parameters in scope"). Parity
    // `1016_closure_sharing_its_functions_type_parameters.ts` runs it.
    let typed_ast = lowered(
        "function id<T>(x: T): T {\n  const b: typeof id = (y) => {\n    const k = () => y;\n    return k();\n  };\n  return b(x);\n}\nfunction main(): number { return id(3); }\n",
    );
    let closures: Vec<(Vec<String>, Vec<String>)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                ..
            } => Some((generics.names.clone(), runtime_generics.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(closures.len(), 2, "{closures:?}");
    // (The inner closure first: the walk lists an expression after those
    // it holds.)
    let (k_own, k_scope) = &closures[0];
    let (b_own, b_scope) = &closures[1];
    assert_eq!(b_scope, &["T".to_string()], "{closures:?}");
    assert_eq!(b_own.len(), 1, "{closures:?}");
    assert_ne!(b_own[0], "T", "{closures:?}");
    assert!(k_own.is_empty(), "{closures:?}");
    assert_eq!(
        k_scope,
        &["T".to_string(), b_own[0].clone()],
        "{closures:?}"
    );
}

#[test]
fn a_closure_inside_one_sharing_a_renamed_type_parameter_lists_it_by_that_name() {
    // A method's type parameter that shadows its class's is named afresh
    // before any closure (`T%0` beside the class's `T`); a closure sharing
    // it, and one inside that, list it by that name (D-901).
    let typed_ast = lowered(
        "class K<T> {\n  constructor(public t: T) {}\n  id<T>(x: T): T {\n    const b: typeof this.id = (y) => {\n      const k = () => y;\n      return k();\n    };\n    return b(x);\n  }\n}\nfunction main(): number { return new K(\"s\").id(3); }\n",
    );
    let closures: Vec<(Vec<String>, Vec<String>)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                ..
            } => Some((generics.names.clone(), runtime_generics.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(closures.len(), 2, "{closures:?}");
    let (k_own, k_scope) = &closures[0];
    let (b_own, b_scope) = &closures[1];
    assert_eq!(b_scope.len(), 2, "{closures:?}");
    assert_eq!(b_scope[0], "T", "{closures:?}");
    assert_ne!(b_scope[1], "T", "{closures:?}");
    assert_eq!(b_own.len(), 1, "{closures:?}");
    assert!(!b_scope.contains(&b_own[0]), "{closures:?}");
    assert!(k_own.is_empty(), "{closures:?}");
    let mut expected = b_scope.clone();
    expected.push(b_own[0].clone());
    assert_eq!(k_scope, &expected, "{closures:?}");
}

#[test]
fn a_sharing_closure_inside_another_keeps_the_functions_name_for_its_type_parameter() {
    // `c` shares `id`'s `T` inside `b`, which shares it too: each names it
    // afresh, and the closures inside them list `id`'s by its own name,
    // the name it had before the outermost (D-901), not `b`'s.
    let typed_ast = lowered(
        "function id<T>(x: T): T {\n  const b: typeof id = (y) => {\n    const c: typeof id = (z) => {\n      const k = () => z;\n      return k();\n    };\n    const m = () => y;\n    return c(m());\n  };\n  const n = () => x;\n  return b(n());\n}\nfunction main(): number { return id(3); }\n",
    );
    let closures: Vec<(Vec<String>, Vec<String>)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                ..
            } => Some((generics.names.clone(), runtime_generics.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(closures.len(), 5, "{closures:?}");
    // Every closure lists `id`'s `T` first, by its own name.
    assert!(
        closures
            .iter()
            .all(|(_, scope)| scope.first().map(String::as_str) == Some("T")),
        "{closures:?}"
    );
    // The two sharing closures name it apart from it and from each other.
    let own: Vec<&String> = closures.iter().flat_map(|(own, _)| own.iter()).collect();
    assert_eq!(own.len(), 2, "{closures:?}");
    assert!(own.iter().all(|name| name.as_str() != "T"), "{closures:?}");
    assert_ne!(own[0], own[1], "{closures:?}");
}

// ---------------------------------------------------------------------
// Review round 1
// ---------------------------------------------------------------------

#[test]
fn a_generic_value_at_its_own_positions_is_compared_at_the_slots_type_parameters() {
    // The value's parameters and result are read at the slot's type
    // parameters (one type parameter for both sides), so a tuple's
    // methods and a curried generic result are the slot's: no rule's
    // error, no refusal (each was a false G2 or a defence on the first
    // candidate). A result at a generic contextual type flows to the
    // function's own result.
    for source in [
        "function pair<T>(x: T): [T, T] {\n  return [x, x];\n}\nfunction main(): number {\n  const g: <U>(x: U) => [U, U] = pair;\n  return g(3)[1];\n}\n",
        "function main(): number {\n  const h: <U>(y: U) => [U] = <U,>(y: U): [U] => [y];\n  return h(1)[0];\n}\n",
        "function main(): number {\n  const k: <A>(a: A) => <B>(b: B) => A = <A,>(a: A) => <B,>(b: B): A => a;\n  return k(3)(\"x\");\n}\n",
        "function k<A>(a: A): <B extends A>(b: B) => B {\n  return <B extends A,>(b: B): B => b;\n}\nfunction main(): number {\n  const g: <X>(a: X) => <Y extends X>(b: Y) => Y = k;\n  return g(3)(4);\n}\n",
        "function mk<T>(x: T): { h: <U>(y: U) => [T, U] } {\n  return { h: <U,>(y: U): [T, U] => [x, y] };\n}\nfunction main(): number {\n  return mk(1).h(\"a\")[0];\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn an_array_or_a_tuple_literal_of_converted_elements_is_of_their_types() {
    // As an object literal's fields are (I-233): the elements converted
    // at their contextual type make the literal's type, so the literal
    // flows to its slot as it is (each was the I-234 defence's refusal).
    let load = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction load2<T>(key: string): T | undefined {\n  return undefined;\n}\ntype P = (key: string) => number | undefined;\n";
    for body in [
        "const xs: P[] = [load, load2];\n  return xs.length;",
        "const t: [P, number] = [load, 1];\n  return t[1];",
        "const os: { f: P }[] = [{ f: load }];\n  return os.length;",
        "const o: { fs: P[] } = { fs: [load] };\n  return o.fs.length;",
    ] {
        let typed_ast = lowered(&format!("{load}function main(): number {{\n  {body}\n}}\n"));
        assert!(
            expressions(&typed_ast).iter().all(|(_, e)| !matches!(
                &e.kind,
                TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
            ) || !holds_nested_generic_function(&e.ty)),
            "{body}"
        );
    }
}

#[test]
fn bounds_that_differ_by_an_alias_label_are_the_same() {
    for source in [
        "type AB = \"a\" | \"b\";\ntype G1 = <T extends AB>(k: T) => T;\nfunction idS<T extends \"a\" | \"b\">(k: T): T {\n  return k;\n}\nfunction main(): number {\n  const g: G1 = idS;\n  return g(\"a\").length;\n}\n",
        "type AB = \"a\" | \"b\";\ntype G1 = <T extends AB>(k: T) => T;\ntype G2 = <T extends \"a\" | \"b\">(k: T) => T;\nfunction idS<T extends AB>(k: T): T {\n  return k;\n}\nfunction main(): number {\n  const box: { f: G1 } = { f: idS };\n  const b2: { f: G2 } = box;\n  return b2.f(\"a\").length;\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_union_whose_fitting_members_all_take_the_value_as_it_is_passes_it() {
    // No instance is chosen: passed as it is (was "… more than one member
    // of which it fits"); a union of a generic and a plain member it fits
    // stays ambiguous (INT-047).
    let load = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\ntype L = <T>(key: string) => T | undefined;\ntype L2 = <T>(key: string) => T | undefined;\n";
    let typed_ast = lowered(&format!(
        "{load}function main(): number {{\n  const u: L | L2 = load;\n  return 1;\n}}\n"
    ));
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|(_, e)| matches!(e.kind, TypedExprKind::InstantiateFunction { .. }))
    );
    let ambiguous = messages(&format!(
        "{load}function main(): number {{\n  const u: L | ((key: string) => number | undefined) = load;\n  return 1;\n}}\n"
    ));
    assert_eq!(ambiguous.len(), 1, "{ambiguous:#?}");
    assert!(ambiguous[0].contains("more than one member of which it fits"));
}

#[test]
fn a_bound_is_read_at_the_calls_type_arguments() {
    // `F extends (key: string) => A | undefined` at the call's `A`: the
    // message and its repair name the bound the call reads.
    let found = messages(
        "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction f<A, F extends (key: string) => A | undefined>(a: A, g: F): A | undefined {\n  return g(\"n\");\n}\nfunction main(): number {\n  return f(-1, load) ?? 0;\n}\n",
    );
    assert_eq!(
        found,
        [
            "a value of the type `<T>(key: string) => T | undefined` is used as `F`, whose bound `(key: string) => -1 | undefined` takes no type arguments"
        ]
    );
}

#[test]
fn a_spread_into_a_literal_is_related_by_its_members() {
    // G1 through a spread (STC0036 with its repair, not the defence).
    let found = messages(
        "function load<T>(key: string): T | undefined {\n  return undefined;\n}\ntype L = <T>(key: string) => T | undefined;\ntype P = (key: string) => number | undefined;\nfunction main(): number {\n  const base: { f: L } = { f: load };\n  const o: { f: P; k: number } = { ...base, k: 2 };\n  return o.k;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("a value of the type `{ f: L; }` is used as `{ f: P; k: number; }`"),
        "{found:#?}"
    );
}

#[test]
fn an_arguments_position_counts_a_tuple_spreads_elements() {
    // TypeScript's effective arguments (`getEffectiveCallArguments`): a
    // tuple spread before the value shifts its position, and an element
    // of a tuple literal spread as arguments has its own: each reaches
    // the bounded parameter (G1 through the bound), where the first
    // candidate read the wrong one and passed the value unconverted.
    let id = ID;
    for source in [
        format!(
            "{id}function f<F extends (x: number) => number>(a: number, b: number, g: F): number {{\n  return g(a + b);\n}}\nconst t: [number, number] = [1, 2];\nfunction main(): number {{\n  return f(...t, id);\n}}\n"
        ),
        format!(
            "{id}function f<F extends (x: number) => number>(...gs: F[]): number {{\n  return gs.length;\n}}\nfunction main(): number {{\n  return f(...[id]);\n}}\n"
        ),
        format!(
            "{id}function f<O extends {{ g: (x: number) => number }}>(a: number, b: number, o: O): number {{\n  return o.g(a + b);\n}}\nconst t: [number, number] = [1, 2];\nfunction main(): number {{\n  return f(...t, {{ g: id }});\n}}\n"
        ),
    ] {
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].contains("bound"), "{source}\n{found:#?}");
    }
}

/// How long `source` takes to lower, in microseconds (the best of two).
fn lowering_time(source: &str) -> u128 {
    (0..2)
        .map(|_| {
            let start = std::time::Instant::now();
            let _ = typecheck_to_typed_ast(source, FILE);
            start.elapsed().as_micros()
        })
        .min()
        .unwrap_or(0)
}

#[test]
fn an_arguments_site_is_found_in_linear_work() {
    // Each argument of a call of 20,000 and of 40,000: the rule and the
    // lowering find an argument's position once per call, by a binary
    // search (was quadratic in the arguments).
    let call = |count: usize| {
        format!(
            "{ID}function f<F>(g: F, ...xs: number[]): number {{\n  return xs.length;\n}}\nfunction main(): number {{\n  return f(id, {});\n}}\n",
            vec!["0"; count].join(", ")
        )
    };
    let small = lowering_time(&call(20_000));
    let large = lowering_time(&call(40_000));
    assert!(
        large < small.saturating_mul(4),
        "{small} µs, then {large} µs"
    );
}

#[test]
fn the_check_of_a_held_value_is_linear_in_its_types() {
    // A union of plain functions held at a function type of a union
    // parameter (every member paired with the slot's parameter), and
    // generic functions nested in each other's parameters: twice the size
    // takes about twice the time (each was quadratic or worse).
    let unions = |count: usize| {
        let held: Vec<String> = (0..count)
            .map(|index| format!("((p: P) => {index})"))
            .collect();
        let slot: Vec<String> = (0..count)
            .map(|index| format!("{{ a: number; b{index}: 1 }}"))
            .collect();
        format!(
            "type P = {{ a: number }};\ntype H = {};\ntype S = (p: {}) => number;\nfunction f(h: H): number {{\n  const s: S = h;\n  return 0;\n}}\n",
            held.join(" | "),
            slot.join(" | ")
        )
    };
    let small = lowering_time(&unions(2_000));
    let large = lowering_time(&unions(4_000));
    assert!(
        large < small.saturating_mul(4),
        "{small} µs, then {large} µs"
    );
    let nested = |depth: usize, flows: usize| {
        let mut ty = String::from("number");
        for level in (0..depth).rev() {
            ty = format!("<T{level}>(x: T{level}, g: {ty}) => T{level}");
        }
        let mut source = format!("type G = {ty};\nfunction f(g: G): number {{\n");
        for flow in 0..flows {
            writeln!(source, "  const h{flow}: G = g;").unwrap();
        }
        source.push_str("  return 0;\n}\n");
        source
    };
    let small = lowering_time(&nested(60, 20));
    let large = lowering_time(&nested(120, 20));
    assert!(
        large < small.saturating_mul(6),
        "{small} µs, then {large} µs"
    );
}

// ---------------------------------------------------------------------
// Review round 2
// ---------------------------------------------------------------------

#[test]
fn a_spread_arguments_elements_are_received_at_their_positions() {
    // Each element of a spread tuple, or a spread array's element, is
    // received by the parameter at its position, and through its bounds:
    // G1 (and G1 through a bound) where it holds a generic function at a
    // plain one (these ran with poisoned type arguments on the first
    // round's candidate).
    let load = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\ntype P = (key: string) => unknown;\n";
    for body in [
        "function call(g: P): number {\n  return 0;\n}\nfunction main(): number {\n  const t: [typeof load] = [load];\n  return call(...t);\n}\n",
        "function call(...gs: P[]): number {\n  return gs.length;\n}\nfunction main(): number {\n  const a = [load];\n  return call(...a);\n}\n",
        "function call(o: { readonly g: P }): number {\n  return 0;\n}\nfunction main(): number {\n  const t: [{ g: typeof load }] = [{ g: load }];\n  return call(...t);\n}\n",
        "function f<F extends P>(g: F): number {\n  return 0;\n}\nfunction main(): number {\n  const t: [typeof load] = [load];\n  return f(...t);\n}\n",
    ] {
        let source = format!("{load}{body}");
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].contains("which takes no type arguments"),
            "{source}\n{found:#?}"
        );
    }
    // A spread of plain functions, or of generic ones at a generic
    // parameter of their positions, is no form of the row.
    lowered(&format!(
        "{load}function call(g: <U>(key: string) => U | undefined): number {{\n  return 0;\n}}\nfunction main(): number {{\n  const t: [typeof load] = [load];\n  return call(...t);\n}}\n"
    ));
}

#[test]
fn a_contextual_closure_at_a_recursive_generic_alias_is_of_its_own_type() {
    // Its own type and its parameters' slots name the alias's type
    // parameter apart where it is bound around (one inside the other):
    // the two are the same up to those names (was an internal failure).
    for source in [
        "type Rec = <T>(x: T, next?: Rec) => T;\nfunction main(): number {\n  const r: Rec = (x, next) => x;\n  return r(4);\n}\n",
        "type Rec = <T>(x: T, next?: Rec) => T;\nfunction apply(r: Rec): number {\n  return r(4);\n}\nfunction main(): number {\n  return apply((x, next) => x);\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_parameter_that_names_no_bounded_type_parameter_takes_its_argument_as_any() {
    // Where one argument infers a type parameter as a generic function,
    // another argument whose parameter names none of the call's type
    // parameters read through their bounds is converted at its own type,
    // as TypeScript instantiates it there (were false STC0036 errors).
    for source in [
        format!(
            "{ID}function f<F>(b: (x: string) => string, g: F): number {{\n  return b(\"s\").length;\n}}\nfunction main(): number {{\n  return f(id, id);\n}}\n"
        ),
        format!(
            "{ID}function f<F extends <U>(x: U) => U>(b: (x: string) => string, g: F): number {{\n  return b(\"s\").length + g(1);\n}}\nfunction main(): number {{\n  return f(id, id);\n}}\n"
        ),
        format!(
            "{ID}function f<F>(b: {{ h: (x: string) => string }}, g: F): number {{\n  return b.h(\"s\").length;\n}}\nfunction main(): number {{\n  return f({{ h: id }}, id);\n}}\n"
        ),
    ] {
        lowered(&source);
    }
}

#[test]
fn a_spread_literal_of_a_spread_is_one_argument_of_its_tuple() {
    // `f(...[...t, load])`: the literal's own spread shifts its elements,
    // so the literal is read as the spread's operand, element by element
    // at their positions.
    let found = messages(
        "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction f<A, F extends (key: string) => number | undefined>(a: A, b: A, g: F): number {\n  return 0;\n}\nfunction main(): number {\n  const t: [number, number] = [1, 2];\n  return f(...[...t, load]);\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("the bound of `F`"), "{found:#?}");
}

#[test]
fn the_tree_check_reads_a_parameters_bound_on_the_receiving_side() {
    // A parameter of a generic function type whose bound names the outer
    // type parameter, held at the same type of other names: the renames
    // follow the sides as a parameter swaps them (was a refusal).
    lowered(
        "function apply(g: <X>(f: <Y extends X>(y: Y) => Y, x: X) => X): number {\n  return 0;\n}\nconst h = <A,>(f: <B extends A>(b: B) => B, a: A): A => f(a);\nfunction main(): number {\n  return apply(h);\n}\n",
    );
}

#[test]
fn unions_of_generic_members_paired_each_with_each_lower() {
    // A union of functions whose parameters hold generic members, held at
    // a function type of a union parameter of such members: each member
    // with each (as the relation pairs them), within the check's budget.
    // (Each parameter is told apart by a readonly member `n` the slot's
    // members declare: an optional member they lack would be row
    // `optional-member-width`'s error, O-33, PRF-020, D-933.)
    let union = |count: usize| {
        let held: Vec<String> = (0..count)
            .map(|index| format!("((p: {{ g: G; readonly n: number | 'h{index}' }}) => {index})"))
            .collect();
        let slot: Vec<String> = (0..count)
            .map(|index| format!("{{ g: G; n: number; k{index}: 1 }}"))
            .collect();
        format!(
            "type G = <T>(x: T) => T;\ntype H = {};\ntype S = (p: {}) => number;\nfunction f(h: H): number {{\n  const s: S = h;\n  return 0;\n}}\n",
            held.join(" | "),
            slot.join(" | ")
        )
    };
    lowered(&union(40));
}

#[test]
fn a_branded_strings_generic_field_is_called_at_the_calls_type_arguments() {
    // `v.f!(4)` of a `string & { f?: G }`: the dispatch's group call of
    // the field's function, its result at the call's type arguments.
    let typed_ast = lowered(
        "type G = <T>(x: T) => T;\nfunction use(v: string & { f?: G }): number {\n  return v.f!(4);\n}\n",
    );
    assert!(
        closure_call_type_args(&typed_ast)
            .iter()
            .any(|type_args| type_args == &[literal(4.0)]),
        "{:#?}",
        closure_call_type_args(&typed_ast)
    );
}

#[test]
fn an_array_literals_converted_type_keeps_the_checkers_widened_members() {
    let typed_ast = lowered(&format!(
        "{ID}type P = (x: number) => number;\nfunction main(): number {{\n  const xs: (P | number)[] = [id, 1];\n  xs.push(2);\n  return xs.length;\n}}\n"
    ));
    let literal_types: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::ArrayLiteral { .. }))
        .map(|(_, e)| &e.ty)
        .collect();
    // (The first; `push`'s rest arguments are an array literal too.)
    let Some(Type::Array(element)) = literal_types.first() else {
        panic!("{literal_types:#?}");
    };
    let Type::Union(members) = element.peel() else {
        panic!("{element:#?}");
    };
    assert!(members.contains(&Type::Number), "{members:#?}");
    assert!(
        !members.iter().any(Type::is_generic_function),
        "{members:#?}"
    );
}

// ---------------------------------------------------------------------
// Review round 3
// ---------------------------------------------------------------------

/// `inner` nested `depth` times in `{ a: … }`.
fn nested_in(depth: usize, inner: &str) -> String {
    let mut ty = inner.to_string();
    for _ in 0..depth {
        ty = format!("{{ a: {ty} }}");
    }
    ty
}

/// `inner` nested `depth` times in `{ readonly a: … }`: a slot whose
/// members relate covariantly, as the pin's (row
/// `writable-member-invariance`, O-21, would reject a writable one before
/// the rule speaks; PRF-020, D-933).
fn readonly_nested_in(depth: usize, inner: &str) -> String {
    let mut ty = inner.to_string();
    for _ in 0..depth {
        ty = format!("{{ readonly a: {ty} }}");
    }
    ty
}

#[test]
fn every_form_the_tree_check_pairs_is_refused_past_the_rules_walk() {
    // Past the rule's 64 levels, the tree's own check pairs what the
    // relation pairs: a union receiving a value (each member of its kind),
    // a tuple at an array, a member at an index signature, two references
    // to one declaration by their type arguments, rest parameters by
    // position, and a plain function at a slot that passes it a generic
    // one; each is refused, not lowered to run with no type arguments
    // (each lowered on round 2's candidate, the last one an internal
    // failure).
    let depth = 70;
    let g = "<T>(x: T) => T";
    let p = "(x: number) => number";
    let forms: Vec<(String, String, String)> = vec![
        (
            nested_in(depth, g),
            readonly_nested_in(depth, &format!("({p}) | null")),
            nested_in(depth, "id"),
        ),
        (
            nested_in(depth, &format!("[{g}]")),
            readonly_nested_in(depth, &format!("readonly ({p})[]")),
            nested_in(depth, "[id]"),
        ),
        (
            nested_in(depth, &format!("{{ f: {g} }}")),
            readonly_nested_in(depth, &format!("{{ readonly [k: string]: {p} }}")),
            nested_in(depth, "{ f: id }"),
        ),
        // (A rest at a rest of its arity: a function of fixed parameters
        // there is row `rest-and-overrides`' error, O-35, D-918.)
        (
            nested_in(depth, &format!("(...f: ({p})[]) => number")),
            readonly_nested_in(depth, &format!("(...fs: ({g})[]) => number")),
            nested_in(depth, "(...f) => 0"),
        ),
        (
            nested_in(depth, &format!("(f: {p}) => number")),
            readonly_nested_in(depth, &format!("(f: {g}) => number")),
            nested_in(depth, "(f) => 0"),
        ),
    ];
    for (generic, plain, value) in forms {
        let source = format!(
            "{ID}function main(): number {{\n  const v: {generic} = {value};\n  const w: {plain} = v;\n  return 0;\n}}\n"
        );
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("this compiler cannot lower a value of the type `"),
            "{found:#?}"
        );
    }
    let mut boxes = String::from("X");
    for _ in 0..depth {
        boxes = format!("Box<{boxes}>");
    }
    let source = format!(
        "{ID}interface Box<X> {{\n  readonly a: X;\n}}\ntype G = <T>(x: T) => T;\ntype P = (x: number) => number;\nfunction f(v: {}): number {{\n  const w: {} = v;\n  return 0;\n}}\n",
        boxes.replace('X', "G"),
        boxes.replace('X', "P")
    );
    let found = messages(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
}

#[test]
fn the_tree_check_passes_what_each_form_holds_as_it_is() {
    // The same forms of a generic function type at its own positions (an
    // alias of the same type): no refusal.
    let defs =
        "type G = <T>(x: T) => T;\ntype G2 = <U>(y: U) => U;\ninterface Box<X> {\n  a: X;\n}\n";
    for (held, slot) in [
        ("{ f: G }", "{ f: G2 } | null"),
        ("{ 0: G }", "{ [k: number]: G2 }"),
        ("[G]", "G2[]"),
        ("Box<G>", "Box<G2>"),
        ("(...fs: G[]) => number", "(f: G2, g: G2) => number"),
    ] {
        lowered(&format!(
            "{defs}function f(v: {held}): number {{\n  const w: {slot} = v;\n  return 0;\n}}\n"
        ));
    }
}

#[test]
fn an_array_spread_argument_is_one_flow() {
    // An array is spread into the rest parameter (or at its own position
    // in a program TypeScript rejects for it): one flow per spread,
    // whatever the callee's parameters (was one per parameter).
    let call = |count: usize| {
        let parameters: Vec<String> = (0..count).map(|index| format!("a{index}: F")).collect();
        let calls: String = "  f(...xs);\n".repeat(count);
        format!(
            "{ID}function f<F>({}): number {{\n  return 0;\n}}\nfunction main(): number {{\n  const xs = [id];\n{calls}  return 0;\n}}\n",
            parameters.join(", ")
        )
    };
    let small = lowering_time(&call(500));
    let large = lowering_time(&call(1_000));
    assert!(
        large < small.saturating_mul(6),
        "{small} µs, then {large} µs"
    );
}

// ---------------------------------------------------------------------
// Review round 4
// ---------------------------------------------------------------------

#[test]
fn a_flow_of_an_interface_that_holds_a_generic_function_is_read_past_the_rules_walk() {
    // The tree holds an interface by its name; the rule's walk of the
    // checker's types reads its members and call signature, and a flow it
    // could not decide past its 64 levels is refused (each lowered on
    // round 3's candidate, to run with no type arguments).
    let depth = 70;
    let plain = "(x: number) => number";
    for (declarations, held, slot) in [
        (
            "interface Box {\n  a: <T>(x: T) => T;\n}\n",
            nested_in(depth, "Box"),
            readonly_nested_in(depth, &format!("{{ readonly a: {plain} }}")),
        ),
        (
            "interface Box {\n  a: <T>(x: T) => T;\n}\ninterface Pox {\n  readonly a: (x: number) => number;\n}\n",
            nested_in(depth, "Box"),
            readonly_nested_in(depth, "Pox"),
        ),
        (
            "interface G1 {\n  <T>(x: T): T;\n}\n",
            nested_in(depth, "G1"),
            readonly_nested_in(depth, plain),
        ),
        (
            "interface Pox {\n  readonly a: (x: number) => number;\n}\n",
            nested_in(depth, "{ a: <T>(x: T) => T }"),
            readonly_nested_in(depth, "Pox"),
        ),
    ] {
        let source = format!(
            "{declarations}function f(v: {held}): number {{\n  const w: {slot} = v;\n  return 0;\n}}\n"
        );
        let found = messages(&source);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("this compiler cannot lower a value of the type `"),
            "{found:#?}"
        );
    }
}

#[test]
fn the_tree_check_reads_no_named_types_arguments_and_names_numbers_as_typescript() {
    // An interface's type arguments are the rule's (its walk relates them
    // by their variances), not the tree check's: a bound naming an outer
    // type parameter inside one, and one nested 16 deep, lower; a member
    // named `inf`, `1.0` or `1e3` is no number's (TypeScript's
    // `isNumericLiteralName`).
    lowered(
        "interface Box<X> {\n  a: X;\n}\ntype A = <T>(x: T, b: Box<<U extends T>(x: U) => number>) => number;\ntype B = <S>(x: S, b: Box<<V extends S>(x: V) => number>) => number;\nfunction f(a: A): number {\n  const b: B = a;\n  const c: { g: B } = { g: a };\n  return 0;\n}\n",
    );
    let boxes = |inner: &str| format!("{}{inner}{}", "Box<".repeat(16), ">".repeat(16));
    lowered(&format!(
        "interface Box<X> {{\n  a: X;\n}}\ntype G = <T>(x: T) => T;\ntype G2 = <U>(y: U) => U;\nfunction f(v: {}): number {{\n  const w: {} = v;\n  const z: {} = v;\n  return 0;\n}}\n",
        boxes("G"),
        boxes("G2"),
        boxes("G")
    ));
    lowered(&format!(
        "{ID}function f(v: {{ inf: <T>(x: T) => T; \"1.0\": <T>(x: T) => T; \"1e3\": <T>(x: T) => T }}): number {{\n  const w: {{ [k: number]: (x: number) => number }} = v;\n  return 0;\n}}\n"
    ));
}

#[test]
fn the_tree_check_of_an_object_at_a_union_of_objects_is_charged_per_member() {
    // A value of many members at a union of as many object types, past
    // the rule's walk: each member read is charged, so twice the members
    // take a bounded time (was quadratic, uncharged).
    let program = |count: usize| {
        let fields: Vec<String> = (0..count)
            .map(|index| format!("f{index}: number"))
            .collect();
        let members: Vec<String> = (0..count)
            .map(|index| format!("{{ g: (x: number) => number; k{index}: 1 }}"))
            .collect();
        let held = nested_in(
            70,
            &format!("{{ g: <T>(x: T) => T; {} }}", fields.join("; ")),
        );
        let slot = nested_in(70, &members.join(" | "));
        format!("function f(v: {held}): number {{\n  const w: {slot} = v;\n  return 0;\n}}\n")
    };
    let small = lowering_time(&program(500));
    let large = lowering_time(&program(1_000));
    assert!(
        large < small.saturating_mul(6),
        "{small} µs, then {large} µs"
    );
}

#[test]
fn written_type_arguments_to_a_plain_field_under_a_directive_are_the_pins_error() {
    // TS2558, which `@ts-ignore` does not hide (row
    // `suppression-directives`, PRF-002): the error covers the call, beside
    // the directive's warning.
    let found = messages(
        "interface Pox {\n  f: (x: number) => number;\n}\nfunction g(b: Pox): number {\n  // @ts-ignore\n  return b.f<number>(3);\n}\n",
    );
    assert_eq!(
        found,
        [
            "Expected 0 type arguments, but got 1.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// Review round 5
// ---------------------------------------------------------------------

/// Interfaces `<prefix>0` to `<prefix><depth - 1>`, each holding the next
/// as `a`, the last holding `leaf` as `f`.
fn interface_chain(prefix: &str, depth: usize, leaf: &str) -> String {
    let mut declarations = String::new();
    for index in 0..depth {
        if index + 1 == depth {
            writeln!(
                declarations,
                "interface {prefix}{index} {{\n  f: {leaf};\n}}"
            )
            .unwrap();
        } else {
            writeln!(
                declarations,
                "interface {prefix}{index} {{\n  a: {prefix}{};\n}}",
                index + 1
            )
            .unwrap();
        }
    }
    declarations
}

/// [`interface_chain`] of `readonly` members: a slot whose members relate
/// covariantly, as the pin's (row `writable-member-invariance`, O-21,
/// would reject a writable one before the rule speaks; PRF-020, D-933).
fn readonly_chain(prefix: &str, depth: usize, leaf: &str) -> String {
    interface_chain(prefix, depth, leaf)
        .replace("\n  a: ", "\n  readonly a: ")
        .replace("\n  f: ", "\n  readonly f: ")
}

#[test]
fn a_generic_values_parameters_past_the_rules_walk_are_refused_at_every_root_flow() {
    // A generic function whose parameter's interfaces end, 70 levels down,
    // in a plain function where the slot's end in a generic one: converted
    // at a plain type, passed as it is at a generic one of its positions,
    // and as an argument, each refused (each ran with no type arguments
    // on round 4's candidate); at 4 levels the rule reports each.
    for (depth, expected) in [
        (4, "which takes no type arguments"),
        (70, "this compiler cannot lower"),
    ] {
        let declarations = format!(
            "{}{}",
            interface_chain("A", depth, "<U>(key: string) => U | undefined"),
            readonly_chain("B", depth, "(key: string) => number | undefined")
        );
        let header = format!(
            "{declarations}function g<T>(p: B0, t: T): T {{\n  return t;\n}}\nfunction call(h: (p: A0, t: number) => number): number {{\n  return 0;\n}}\n"
        );
        for body in [
            "const h: (p: A0, t: number) => number = g;\n  return 0;",
            "const h: <S>(p: A0, t: S) => S = g;\n  return 0;",
            "return call(g);",
        ] {
            let source = format!("{header}function main(): number {{\n  {body}\n}}\n");
            let found = messages(&source);
            assert_eq!(found.len(), 1, "{depth} {body}\n{found:#?}");
            assert!(found[0].contains(expected), "{depth} {body}\n{found:#?}");
        }
    }
}

#[test]
fn flows_of_two_generic_interfaces_of_generic_methods_lower_in_linear_work() {
    // `Box<A_k>` held at `View<A_k>`, whose generic methods are passed as
    // they are: the rule's walk does not descend into them, and the walks'
    // memo of a cycle explored in full keeps each pair once; every flow
    // lowers (on round 4's candidate the budget lasted eight flows, every
    // later one refused).
    let program = |count: usize| {
        let mut source = String::from(
            "interface Box<T> {\n  v: T;\n  map<U>(f: (x: T) => U): Box<U>;\n  flat<U>(f: (x: T) => Box<U>): Box<U>;\n  zip<U>(o: Box<U>): Box<[T, U]>;\n}\ninterface View<T> {\n  v: T;\n  map<U>(f: (x: T) => U): View<U>;\n  flat<U>(f: (x: T) => View<U>): View<U>;\n  zip<U>(o: View<U>): View<[T, U]>;\n}\n",
        );
        for index in 0..count {
            writeln!(
                source,
                "interface A{index} {{\n  n{index}: number;\n}}\nfunction f{index}(b: Box<A{index}>): number {{\n  const r: View<A{index}> = b;\n  return 0;\n}}"
            )
            .unwrap();
        }
        source
    };
    lowered(&program(100));
    let small = lowering_time(&program(200));
    let large = lowering_time(&program(400));
    assert!(
        large < small.saturating_mul(4),
        "{small} µs, then {large} µs"
    );
}

#[test]
fn every_spread_argument_past_the_rules_walk_is_refused() {
    // Two statements of the same spread flow past the rule's walk: each is
    // refused (the second passed on round 4's candidate, its walk's cut
    // memoized and read as clean).
    let depth = 70;
    let declarations = format!(
        "{}{}",
        interface_chain("A", depth, "<U>(x: U) => U"),
        readonly_chain("B", depth, "(x: number) => number")
    );
    let source = format!(
        "{declarations}type G = <T>(p: B0, t: T) => T;\ntype S = <T>(p: A0, t: T) => T;\nfunction f(a: S, b: S): number {{\n  return 0;\n}}\nfunction one(t: [G, G]): number {{\n  return f(...t);\n}}\nfunction two(t: [G, G]): number {{\n  return f(...t);\n}}\n"
    );
    let found = messages(&source);
    assert_eq!(found.len(), 2, "{found:#?}");
}

// ---------------------------------------------------------------------
// Review round 6
// ---------------------------------------------------------------------

#[test]
fn thousands_of_distinct_ordinary_flows_lower_with_no_refusal() {
    // 5,000 distinct flows of arrays of interfaces to readonly arrays (each
    // a walk of the arrays' generic methods), then one flow of a plain
    // object: each lowers (on round 5's candidate the program's one budget
    // ran out after some 4,400 flows and every later one was refused, the
    // last plain flow among them).
    let mut source = String::new();
    for index in 0..5000 {
        writeln!(
            source,
            "interface I{index} {{\n  n{index}: number;\n  xs: number[];\n}}\nfunction f{index}(a: I{index}[]): number {{\n  const r: readonly I{index}[] = a;\n  return r.length;\n}}"
        )
        .unwrap();
    }
    source.push_str(
        "interface P {\n  s: 'zz';\n  f: (x: 'q') => 'r';\n  m?: number;\n}\ninterface Q {\n  s: 'zz';\n  f: (x: 'q') => 'r';\n  m?: number;\n}\nfunction tail(p: P): number {\n  const q: Q = p;\n  return 0;\n}\n",
    );
    lowered(&source);
}

#[test]
fn a_type_parameters_value_past_the_rules_walk_is_refused_in_every_position() {
    // A value of a type parameter (or of an indexed access of one) whose
    // bound holds a generic function 70 levels deep, given to a plain
    // function type: at a declaration, an argument, a result, by its
    // bound's interface, through an indexed access, and a plain function
    // at a generic slot under a parameter. Each is refused, not lowered
    // to run with no type arguments (each lowered on round 5's
    // candidate). One level deep, the rule rejects it (STC0036).
    let depth = 70;
    let g = "<T>(x: T) => T";
    let p = "(x: number) => number";
    let deep_g = nested_in(depth, g);
    let deep_p = readonly_nested_in(depth, p);
    let refused = "this compiler cannot lower a value of the type `";
    let programs = [
        format!(
            "function f<V extends {deep_g}>(v: V): number {{\n  const w: {deep_p} = v;\n  return 0;\n}}\n"
        ),
        format!(
            "function take(w: {deep_p}): number {{\n  return 0;\n}}\nfunction f<V extends {deep_g}>(v: V): number {{\n  return take(v);\n}}\n"
        ),
        format!("function f<V extends {deep_g}>(v: V): {deep_p} {{\n  return v;\n}}\n"),
        format!(
            "function f<V extends {{ k: {deep_g} }}>(v: V[\"k\"]): number {{\n  const w: {deep_p} = v;\n  return 0;\n}}\n"
        ),
        format!(
            "function f<V extends {}>(v: V): number {{\n  const w: {} = v;\n  return 0;\n}}\n",
            nested_in(depth, &format!("(g: {p}) => number")),
            readonly_nested_in(depth, &format!("(g: {g}) => number"))
        ),
        format!(
            "{}{}function f<V extends A0>(v: V): number {{\n  const w: B0 = v;\n  return 0;\n}}\n",
            interface_chain("A", depth, g),
            readonly_chain("B", depth, p)
        ),
    ];
    for program in &programs {
        let found = messages(program);
        assert_eq!(found.len(), 1, "{program}\n{found:#?}");
        assert!(found[0].starts_with(refused), "{program}\n{found:#?}");
    }
    let shallow = format!(
        "function f<V extends {}>(v: V): number {{\n  const w: {} = v;\n  return 0;\n}}\n",
        nested_in(1, g),
        readonly_nested_in(1, p)
    );
    let found = messages(&shallow);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("a value of the type `V` is used as `"),
        "{found:#?}"
    );
}

#[test]
fn a_type_parameters_value_held_as_it_is_lowers() {
    // The same type parameter's value at a slot of the same generic
    // function type, 30 levels deep (within the rule's walk): no refusal.
    // (Past the walk's 64 levels a flow is refused as undecided whatever
    // it holds, I-234.)
    let depth = 30;
    let deep_g = nested_in(depth, "<T>(x: T) => T");
    let deep_g2 = nested_in(depth, "<U>(y: U) => U");
    lowered(&format!(
        "function f<V extends {deep_g}>(v: V): number {{\n  const w: {deep_g2} = v;\n  return 0;\n}}\n"
    ));
}

#[test]
fn a_spread_into_a_literal_the_checker_rejects_is_its_errors_only() {
    // The literal `[...temp]` of `number[]` at `[string, string]`: the
    // checker's error alone, no STC0036 of the arrays' generic methods
    // (round 6's candidate reported one, a cascade, as it walked each
    // spread whatever the literal's relation). Where the literal is
    // related, its spread's generic function is still the rule's.
    let found = messages(
        "function main(): number {\n  const temp = [1, 2, 3];\n  const t: [string, string] = [...temp];\n  return 0;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("Type 'number[]' is not assignable to type '[string, string]'."),
        "{found:#?}"
    );
    for source in [
        "function main(): number {\n  const gens = [id];\n  const ps: Array<(x: number) => number> = [...gens];\n  return ps.length;\n}\n",
        "function main(): number {\n  const o = { f: id };\n  const p: { f: (x: number) => number; n: number } = { ...o, n: 1 };\n  return p.n;\n}\n",
    ] {
        let found = messages(&format!("{ID}{source}"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with("a value of the type `"), "{found:#?}");
    }
}

// ---------------------------------------------------------------------
// Review round 7
// ---------------------------------------------------------------------

#[test]
fn a_generic_member_through_nullish_and_falsy_operators_is_received_as_the_checker_relates_it() {
    // The left operand of `??` and `||` and the operand of `!` flow on
    // without `null`, `undefined` or their falsy members, as the checker
    // types them: the interface's generic member at a plain one is
    // STC0036 at one level and refused past the rule's walk (each lowered
    // on round 6's candidate and ran with no type arguments, the session
    // read failing where JavaScript gives 5).
    let flows = [
        ("x: A0 | undefined, z: B0", "x ?? z"),
        ("x: A0 | undefined", "x!"),
        ("x: A0 | null", "x!"),
        ("x: A0 | undefined, z: B0", "x || z"),
        ("x: A0 | 0, z: B0", "x || z"),
        ("x: A0 | undefined, z: B0", "(x) ?? z"),
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_chain("B", depth, "(x: number) => number")
        );
        for (parameters, expression) in flows {
            for body in [
                format!("  const y: B0 = {expression};\n  return 0;"),
                format!("  return take({expression});"),
            ] {
                let source = format!(
                    "{declarations}function take(b: B0): number {{\n  return 0;\n}}\nfunction f({parameters}): number {{\n{body}\n}}\n"
                );
                let found = messages(&source);
                assert_eq!(found.len(), 1, "{depth} {expression}\n{found:#?}");
                let expected = if depth == 1 {
                    "a value of the type `A0` is used as `B0`"
                } else {
                    "this compiler cannot lower a value of the type `"
                };
                assert!(
                    found[0].starts_with(expected),
                    "{depth} {expression}\n{found:#?}"
                );
            }
        }
    }
    // At a slot of the same generic member: held as it is.
    let same = format!(
        "{}{}",
        interface_chain("A", 1, "<T>(x: T) => T"),
        interface_chain("G", 1, "<U>(y: U) => U")
    );
    for (parameters, expression) in [
        ("x: A0 | undefined, z: G0", "x ?? z"),
        ("x: A0 | undefined", "x!"),
        ("x: A0 | 0, z: G0", "x || z"),
    ] {
        lowered(&format!(
            "{same}function f({parameters}): number {{\n  const y: G0 = {expression};\n  return 0;\n}}\n"
        ));
    }
}

#[test]
fn deep_flows_after_a_spent_budget_are_each_refused() {
    // Six deep flows of interfaces of two members per level: the first
    // spends its question's budget. Every one is refused, whatever the
    // order (on round 6's candidate a pair cut by the spent budget was
    // kept as clean, and the third to sixth flows lowered, their calls
    // with no type arguments).
    let depth = 70;
    let mut source = String::new();
    // (`B`'s members are readonly: a writable one would be row
    // `writable-member-invariance`'s error, O-21, PRF-020, D-933.)
    for (prefix, leaf, modifier) in [
        ("A", "<T>(x: T) => T", ""),
        ("B", "(x: number) => number", "readonly "),
    ] {
        for index in 0..depth {
            if index + 1 == depth {
                writeln!(
                    source,
                    "interface {prefix}{index} {{ {modifier}f: {leaf}; }}"
                )
                .unwrap();
            } else {
                let next = index + 1;
                writeln!(
                    source,
                    "interface {prefix}{index} {{ {modifier}m0: {prefix}{next}; {modifier}m1: {prefix}{next}; }}"
                )
                .unwrap();
            }
        }
    }
    for index in 0..6 {
        writeln!(
            source,
            "function f{index}(x: A0 & {{ k{index}: 1 }}): number {{\n  const y: B0 = x;\n  return 0;\n}}"
        )
        .unwrap();
    }
    let found = messages(&source);
    assert_eq!(found.len(), 6, "{found:#?}");
    assert!(
        found
            .iter()
            .all(|message| message.starts_with("this compiler cannot lower a value of the type `")),
        "{found:#?}"
    );
}

#[test]
fn a_large_union_of_generic_members_held_at_itself_lowers() {
    // A union of 1,000 objects of differently bounded generic members,
    // held at itself, in an array of itself and at itself with
    // `undefined`: no refusal (on round 6's candidate the tree's check
    // scanned the receiving union's members for each held one, past its
    // budget, and refused "a value of the type `U` used as `U`" from 300
    // members).
    let members: Vec<String> = (0..1000)
        .map(|index| format!("{{ kind: 'k{index}'; f: <T extends 'k{index}'>(x: T) => T }}"))
        .collect();
    let source = format!(
        "type U = {};\nfunction main(u: U): number {{\n  const v: U = u;\n  const w: U[] = [u];\n  const x: U | undefined = u;\n  return w.length;\n}}\n",
        members.join(" | ")
    );
    lowered(&source);
}

// ---------------------------------------------------------------------
// Review round 8
// ---------------------------------------------------------------------

#[test]
fn spread_elements_and_bounds_past_the_rules_walk_are_refused() {
    // A generic member reaching a plain one through a spread argument's
    // elements or a callee's bound (an argument, or a literal argument as
    // a whole): STC0036 at one level, refused past the rule's walk (each
    // lowered on round 7's candidate at 70 levels, the walks' cut read as
    // clean, and ran with no type arguments).
    let forms = [
        (
            "function take(b: B0): number {\n  return 0;\n}",
            "t: [A0]",
            "take(...t)",
        ),
        (
            "function take(...b: B0[]): number {\n  return 0;\n}",
            "t: [A0]",
            "take(...t)",
        ),
        (
            "function take(...b: B0[]): number {\n  return 0;\n}",
            "t: A0[]",
            "take(...t)",
        ),
        (
            "function take<X extends B0>(b: X): number {\n  return 0;\n}",
            "t: [A0]",
            "take(...t)",
        ),
        (
            "function take(b: { readonly p: B0 }): number {\n  return 0;\n}",
            "t: [{ p: A0 }]",
            "take(...t)",
        ),
        (
            "function take<X extends B0>(b: X): number {\n  return 0;\n}",
            "a: A0",
            "take(a)",
        ),
        (
            "function take<X extends B0>(b: { p: X }): number {\n  return 0;\n}",
            "a: A0",
            "take({ p: a })",
        ),
        (
            "function take<X extends B0>(b: X[]): number {\n  return 0;\n}",
            "a: A0",
            "take([a])",
        ),
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_chain("B", depth, "(x: number) => number")
        );
        for (callee, parameter, call) in forms {
            let source = format!(
                "{declarations}{callee}\nfunction f({parameter}): number {{\n  return {call};\n}}\n"
            );
            let found = messages(&source);
            assert_eq!(found.len(), 1, "{depth} {call}\n{found:#?}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(found[0].starts_with(expected), "{depth} {call}\n{found:#?}");
            if depth == 1 {
                assert!(found[0].contains(" is used as `"), "{call}\n{found:#?}");
            }
        }
    }
    // The same flows at a callee of the same generic member: no refusal.
    let same = format!(
        "{}{}",
        interface_chain("A", 1, "<T>(x: T) => T"),
        interface_chain("B", 1, "<U>(y: U) => U")
    );
    for (callee, parameter, call) in forms {
        lowered(&format!(
            "{same}{callee}\nfunction f({parameter}): number {{\n  return {call};\n}}\n"
        ));
    }
}

// ---------------------------------------------------------------------
// Review round 9
// ---------------------------------------------------------------------

/// `type {prefix}0 = { a: {prefix}1 }` … to `depth` levels, the last of a
/// member `f: leaf`.
fn alias_chain(prefix: &str, depth: usize, leaf: &str) -> String {
    let mut declarations = String::new();
    for index in 0..depth {
        if index + 1 == depth {
            writeln!(declarations, "type {prefix}{index} = {{\n  f: {leaf};\n}};").unwrap();
        } else {
            writeln!(
                declarations,
                "type {prefix}{index} = {{\n  a: {prefix}{};\n}};",
                index + 1
            )
            .unwrap();
        }
    }
    declarations
}

/// [`alias_chain`] of `readonly` members (as [`readonly_chain`]).
fn readonly_alias_chain(prefix: &str, depth: usize, leaf: &str) -> String {
    alias_chain(prefix, depth, leaf)
        .replace("\n  a: ", "\n  readonly a: ")
        .replace("\n  f: ", "\n  readonly f: ")
}

#[test]
fn a_slot_that_passes_a_generic_function_into_a_plain_parameter_is_read_on_both_sides() {
    // The value is a plain function whose parameter is plain where the
    // slot (a callee's bound, a spread's parameter, a parameter of
    // structural aliases at an interface chain) passes it a generic
    // function: STC0036 at one level, refused past the rule's walk (each
    // lowered on round 8's candidate, at one level or at 70, and ran with
    // no type arguments).
    let forms = [
        (
            "function take<X extends (t: A0) => number>(x: X, a: A0): number {\n  return x(a);\n}",
            "take(h, a)",
        ),
        (
            "function take(g: (t: A0) => number, a: A0): number {\n  return g(a);\n}",
            "take(...t)",
        ),
        (
            "function take(g: (t: A0) => number, a: A0): number {\n  return g(a);\n}",
            "take(h, a)",
        ),
        (
            "function take<X extends { g: (t: A0) => number }>(x: X, a: A0): number {\n  return x.g(a);\n}",
            "take({ g: h }, a)",
        ),
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_alias_chain("D", depth, "(x: number) => number")
        );
        for (callee, call) in forms {
            let source = format!(
                "{declarations}{callee}\nfunction f(a: A0, h: (t: D0) => number, t: [(t: D0) => number, A0]): number {{\n  return {call};\n}}\n"
            );
            let found = messages(&source);
            assert!(!found.is_empty(), "{depth} {call}\n{source}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(
                found.iter().all(|message| message.starts_with(expected)),
                "{depth} {call}\n{found:#?}"
            );
        }
    }
    // The bound's generic function at the value's generic parameter: no
    // finding.
    let same = format!(
        "{}{}",
        interface_chain("A", 1, "<T>(x: T) => T"),
        alias_chain("D", 1, "<U>(y: U) => U")
    );
    for (callee, call) in forms {
        lowered(&format!(
            "{same}{callee}\nfunction f(a: A0, h: (t: D0) => number, t: [(t: D0) => number, A0]): number {{\n  return {call};\n}}\n"
        ));
    }
}

#[test]
fn a_spread_of_an_operand_in_parentheses_is_a_spread() {
    // `[...(xs)]`, `{ ...(o) }` and `take(...(t))`: the operand flows as
    // it does without the parentheses (on round 8's candidate the
    // parentheses hid the spread: lowered at one level or at 70, and ran
    // with no type arguments).
    let forms = [
        (
            "xs: A0[]",
            "const bs: B0[] = [...(xs)];\n  return bs.length;",
        ),
        ("t: [A0]", "const bs: [B0] = [...(t)];\n  return bs.length;"),
        ("t: [A0]", "return take(...(t));"),
        ("xs: A0[]", "return rest(...(xs));"),
        (
            "o: { p: A0 }",
            "const q: { p: B0 } = { ...(o) };\n  return 0;",
        ),
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}function take(b: B0): number {{\n  return 0;\n}}\nfunction rest(...bs: B0[]): number {{\n  return 0;\n}}\n",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_chain("B", depth, "(x: number) => number")
        );
        for (parameter, body) in forms {
            let source =
                format!("{declarations}function f({parameter}): number {{\n  {body}\n}}\n");
            let found = messages(&source);
            assert_eq!(found.len(), 1, "{depth} {body}\n{found:#?}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(found[0].starts_with(expected), "{depth} {body}\n{found:#?}");
        }
    }
}

// ---------------------------------------------------------------------
// Review round 10
// ---------------------------------------------------------------------

#[test]
fn an_interface_value_at_a_slot_that_passes_it_a_generic_function_is_read_on_the_slots_side() {
    // `P { a: () => P; f: (t: (x: number) => number) => number }`, whose
    // own walk is complete and holds no generic function, at a chain of
    // interfaces `Q_i { a: () => Q_i+1 }` whose last passes `f` a generic
    // function: STC0036 at
    // one level, refused at 40 (each lowered on round 9's candidate at 40
    // levels, as the slots were read only for a value holding a function
    // type, and ran with no type arguments), in each position.
    let forms = [
        "function f(p: P): number {\n  const q: Q0 = p;\n  return 0;\n}",
        "function take(q: Q0): number {\n  return 0;\n}\nfunction f(p: P): number {\n  return take(p);\n}",
        "function bounded<X extends Q0>(x: X): number {\n  return 0;\n}\nfunction f(p: P): number {\n  return bounded(p);\n}",
        "function f(ps: P[]): number {\n  const qs: readonly Q0[] = ps;\n  return 0;\n}",
        "function f(o: { q: P }): number {\n  const r: { readonly q: Q0 } = o;\n  return 0;\n}",
        "function f(p: P): Q0 {\n  return p;\n}",
    ];
    let p = "interface P {\n  a: () => P;\n  f: (t: (x: number) => number) => number;\n}\n";
    for depth in [1, 40] {
        let mut declarations = String::from(p);
        for index in 0..depth {
            if index + 1 == depth {
                writeln!(
                    declarations,
                    "interface Q{index} {{\n  readonly f: (t: <T>(x: T) => T) => number;\n}}"
                )
                .unwrap();
            } else {
                writeln!(
                    declarations,
                    "interface Q{index} {{\n  readonly a: () => Q{};\n}}",
                    index + 1
                )
                .unwrap();
            }
        }
        for form in forms {
            let source = format!("{declarations}{form}\n");
            let found = messages(&source);
            assert!(!found.is_empty(), "{depth} {form}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(
                found.iter().all(|message| message.starts_with(expected)),
                "{depth} {form}\n{found:#?}"
            );
        }
    }
}

#[test]
fn a_bounded_type_past_the_type_limits_is_no_failure_of_the_program() {
    // The bounded type of a callback of 100 parameters of `T extends Big`
    // (400 array members): a type only the check builds, past the type
    // limits. The program lowers (round 9's candidate failed it, "type is
    // larger than the compiler limit").
    let mut source = String::from("type Big = {\n");
    for index in 0..400 {
        writeln!(source, "  f{index}: number[];").unwrap();
    }
    source.push_str("};\ninterface I extends Big {\n  tag: number;\n}\n");
    let parameters: Vec<String> = (0..100).map(|index| format!("a{index}: T")).collect();
    let names: Vec<String> = (0..100).map(|index| format!("a{index}")).collect();
    writeln!(
        source,
        "function f<T extends Big>(cb: ({}) => number, t: T): number {{\n  return 0;\n}}\nfunction main(i: I): number {{\n  return f(({}) => 0, i);\n}}",
        parameters.join(", "),
        names.join(", ")
    )
    .unwrap();
    lowered(&source);
}

// ---------------------------------------------------------------------
// Review round 11
// ---------------------------------------------------------------------

#[test]
fn an_operator_whose_type_is_its_left_operands_is_read_at_that_operand() {
    // `a || a` and `a ?? a2` of an object `a`: TypeScript types them as
    // `a`, which the lowering writes alone; the operand flows to the
    // operator's slot. STC0036 at one level, refused at 70 (each lowered
    // on round 10's candidate at 70 levels, the operator asked and not
    // its operand, and ran with no type arguments).
    let forms = [
        "function f(a: A0): number {\n  const w: B0 = a || a;\n  return 0;\n}",
        "function f(a: A0, a2: A0): number {\n  const w: B0 = a ?? a2;\n  return 0;\n}",
        "function f(a: A0): B0 {\n  return a ?? a;\n}",
        "function take(b: B0): number {\n  return 0;\n}\nfunction f(a: A0, a2: A0): number {\n  return take(a ?? a2);\n}",
        "function f(a: A0): number {\n  const ws: B0[] = [a || a];\n  return ws.length;\n}",
        "function f(a: A0): number {\n  const o: { p: B0 } = { p: a || a };\n  return 0;\n}",
        "function f<X extends A0>(x: X): number {\n  const w: B0 = x || x;\n  return 0;\n}",
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_chain("B", depth, "(x: number) => number")
        );
        for form in forms {
            let source = format!("{declarations}{form}\n");
            let found = messages(&source);
            assert!(!found.is_empty(), "{depth} {form}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(
                found.iter().all(|message| message.starts_with(expected)),
                "{depth} {form}\n{found:#?}"
            );
        }
    }
    // At a slot of the same generic member: no refusal.
    let same = format!(
        "{}{}",
        interface_chain("A", 1, "<T>(x: T) => T"),
        interface_chain("B", 1, "<U>(y: U) => U")
    );
    for form in forms {
        lowered(&format!("{same}{form}\n"));
    }
}

#[test]
fn an_instance_or_a_spread_slot_past_the_type_limits_is_no_failure_of_the_program() {
    // Types only the defences build (a generic value's instance at 100
    // parameters of a 400-member alias, a spread element's bounded slot)
    // past the type limits: the programs lower (round 10's candidate
    // failed each, "type is larger than the compiler limit").
    let mut big = String::from("type Big = {\n");
    for index in 0..400 {
        writeln!(big, "  f{index}: number[];").unwrap();
    }
    big.push_str("};\ninterface I extends Big {\n  tag: number;\n}\n");
    let optional: Vec<String> = (1..100).map(|index| format!("a{index}?: T")).collect();
    let many = format!(
        "function many<T>(a0: T, {}): number {{\n  return 0;\n}}\n",
        optional.join(", ")
    );
    lowered(&format!(
        "{big}{many}function main(): number {{\n  const g: (a0: Big) => number = many;\n  return 0;\n}}\n"
    ));
    lowered(&format!(
        "{big}{many}function take(g: (a0: Big) => number): number {{\n  return 0;\n}}\nfunction main(): number {{\n  return take(many);\n}}\n"
    ));
    let parameters: Vec<String> = (0..100).map(|index| format!("a{index}: T")).collect();
    let elements: Vec<String> = (0..100).map(|index| format!("a{index}: I")).collect();
    lowered(&format!(
        "{big}function f<T extends Big>(cb: ({}) => number, t: T): number {{\n  return 0;\n}}\nfunction main(t: [({}) => number, I]): number {{\n  return f(...t);\n}}\n",
        parameters.join(", "),
        elements.join(", ")
    ));
}

// ---------------------------------------------------------------------
// Review round 12
// ---------------------------------------------------------------------

#[test]
fn a_spread_of_an_iterable_gives_its_iterated_elements_to_their_slot() {
    // `[...s]` and `take(...s)` of a `Set`, a `ReadonlySet`, an `Iterable`
    // or a `Map` whose elements hold a generic member, at a plain one:
    // STC0036 at one level, refused at 70 (each lowered on round 11's
    // candidate, the spread read only of arrays and tuples, and ran with
    // no type arguments).
    let forms = [
        (
            "s: Set<A0>",
            "const ws: B0[] = [...s];\n  return ws.length;",
        ),
        (
            "s: ReadonlySet<A0>",
            "const ws: B0[] = [...s];\n  return ws.length;",
        ),
        (
            "s: Iterable<A0>",
            "const ws: B0[] = [...s];\n  return ws.length;",
        ),
        (
            "s: Set<A0>",
            "const ws: B0[] = [...s, ...s];\n  return ws.length;",
        ),
        (
            "s: Set<A0>",
            "const ws: B0[] = [...(s)];\n  return ws.length;",
        ),
        (
            "m: Map<string, A0>",
            "const es: (readonly [string, B0])[] = [...m];\n  return es.length;",
        ),
        ("s: Set<A0>", "return take(...s);"),
    ];
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}function take(...bs: B0[]): number {{\n  return 0;\n}}\n",
            interface_chain("A", depth, "<T>(x: T) => T"),
            readonly_chain("B", depth, "(x: number) => number")
        );
        for (parameter, body) in forms {
            let source =
                format!("{declarations}function f({parameter}): number {{\n  {body}\n}}\n");
            let found = messages(&source);
            assert!(!found.is_empty(), "{depth} {body}");
            let expected = if depth == 1 {
                "a value of the type `"
            } else {
                "this compiler cannot lower a value of the type `"
            };
            assert!(
                found.iter().all(|message| message.starts_with(expected)),
                "{depth} {body}\n{found:#?}"
            );
        }
    }
    // At a slot of the same generic member: no refusal.
    let same = format!(
        "{}{}function take(...bs: B0[]): number {{\n  return 0;\n}}\n",
        interface_chain("A", 1, "<T>(x: T) => T"),
        interface_chain("B", 1, "<U>(y: U) => U")
    );
    for (parameter, body) in forms {
        lowered(&format!(
            "{same}function f({parameter}): number {{\n  {body}\n}}\n"
        ));
    }
}

#[test]
fn plain_data_nested_past_the_rules_walk_lowers() {
    // Interface chains of 90 levels with a `number` at the bottom, and no
    // function type anywhere: each flow lowers (round 11's candidate
    // refused them as undecided, the walk of what they hold cut at 64
    // levels).
    let depth = 90;
    let declarations = format!(
        "{}{}function take(b: B0): number {{\n  return 0;\n}}\n",
        interface_chain("A", depth, "number"),
        interface_chain("B", depth, "number")
    );
    for body in [
        "const w: B0 = a;\n  return 0;",
        "return take(a);",
        "const ws: B0[] = [a];\n  return ws.length;",
    ] {
        lowered(&format!(
            "{declarations}function f(a: A0): number {{\n  {body}\n}}\n"
        ));
    }
    lowered(&format!(
        "{declarations}function f(a: A0): B0 {{\n  return a;\n}}\n"
    ));
}

// ---------------------------------------------------------------------
// The fail-safe default (the operator, D-339)
// ---------------------------------------------------------------------

/// A body of `f(a: A0, b: B0, c: boolean): number`, or, after `@@`, a
/// body of `return 0;` and declarations of their own, for each kind of
/// flow of a value that holds a generic member (`a`) the probes of review
/// rounds 3 to 13 reached: each a slot of `B0` receives it at.
const FLOWS: &[(&str, &str)] = &[
    ("init", "const w: B0 = a; return 0;"),
    ("assign", "let w: B0 = b; w = a; return 0;"),
    (
        "assign_value",
        "let w: B0 = b; const v: B0 = (w = a); return 0;",
    ),
    ("return", "return 0;@@function g(a: A0): B0 { return a; }"),
    ("arrow_body", "const g: (a: A0) => B0 = (x) => x; return 0;"),
    ("arrow_body2", "const g = (): B0 => a; return 0;"),
    ("argument", "return take(a);"),
    ("array", "const ws: B0[] = [a]; return 0;"),
    ("tuple", "const ws: [B0] = [a]; return 0;"),
    ("object", "const o: { p: B0 } = { p: a }; return 0;"),
    ("shorthand", "const o: { a: B0 } = { a }; return 0;"),
    (
        "shorthand_noctx",
        "const o = { a }; const p: { a: B0 } = o; return 0;",
    ),
    ("cond", "const w: B0 = c ? a : a; return 0;"),
    ("nullish", "const w: B0 = a ?? a; return 0;"),
    ("or", "const w: B0 = a || b; return 0;"),
    ("and", "const w: B0 = c && a || b; return 0;"),
    ("nonnull", "const w: B0 = a!; return 0;"),
    ("cast_as", "const w = a as B0; return 0;"),
    ("cast_angle", "const w = <B0>a; return 0;"),
    ("satisfies", "const w: B0 = a satisfies A0; return 0;"),
    ("template", "const s = `${a}`; return s.length;"),
    (
        "default_param",
        "return 0;@@const a0: A0 = null!; function g(p: B0 = a0): number { return 0; }",
    ),
    (
        "member_assign",
        "const h: { p: B0 } = { p: b }; h.p = a; return 0;",
    ),
    (
        "element_assign",
        "const hs: B0[] = [b]; hs[0] = a; return 0;",
    ),
    (
        "record_assign",
        "const r: Record<string, B0> = {}; r['k'] = a; return 0;",
    ),
    (
        "nullish_assign",
        "let w: B0 | undefined = undefined; w ??= a; return 0;",
    ),
    (
        "or_assign",
        "let w: B0 | undefined = undefined; w ||= a; return 0;",
    ),
    (
        "and_assign",
        "let w: B0 | undefined = b; w &&= a; return 0;",
    ),
    ("spread_array", "const ws: B0[] = [...[a]]; return 0;"),
    ("spread_call", "return rest(...[a]);"),
    (
        "spread_call_var",
        "const xs: A0[] = [a]; return rest(...xs);",
    ),
    (
        "spread_object",
        "const o: { p: B0 } = { ...{ p: a } }; return 0;",
    ),
    ("set_ctor", "const s = new Set<B0>([a]); return s.size;"),
    (
        "map_set",
        "const m = new Map<string, B0>(); m.set('k', a); return m.size;",
    ),
    (
        "map_ctor",
        "const m = new Map<string, B0>([['k', a]]); return m.size;",
    ),
    ("push", "const bs: B0[] = []; bs.push(a); return bs.length;"),
    (
        "record_lit",
        "const r: Record<string, B0> = { k: a }; return 0;",
    ),
    ("union_slot", "const w: B0 | number = a; return 0;"),
    ("unknown_slot", "const u: unknown = a; return 0;"),
    ("console", "console.log(a); return 0;"),
    (
        "typeparam",
        "return 0;@@function g<X extends A0>(x: X): number { const w: B0 = x; return 0; }",
    ),
    (
        "typeparam_arg",
        "return 0;@@function g<X extends A0>(x: X): number { return take(x); }",
    ),
    (
        "export_const",
        "return 0;@@const a1: A0 = null!; export const w: B0 = a1;",
    ),
    ("iife", "return ((x: B0) => 0)(a);"),
    (
        "fnvalue_call",
        "const k: (b: B0) => number = (x) => 0; return k(a);",
    ),
    (
        "inferred_result",
        "return 0;@@function g(a: A0) { return a; } function h(a: A0): number { const w: B0 = g(a); return 0; }",
    ),
    (
        "generic_call",
        "return 0;@@function idf<X>(x: X): X { return x; } function h(a: A0): number { const w: B0 = idf(a); return 0; }",
    ),
    (
        "generic_call_ctx",
        "return 0;@@function idf<X>(x: X): X { return x; } function h(a: A0): number { const w: B0 = idf<B0>(a); return 0; }",
    ),
    (
        "map_method",
        "const ws: B0[] = [a].map((x) => x); return 0;",
    ),
    ("concat", "const ws: B0[] = [a].concat([a]); return 0;"),
    (
        "slice",
        "const xs: A0[] = [a]; const ws: B0[] = xs.slice(); return 0;",
    ),
    ("array_from", "const ws: B0[] = Array.from([a]); return 0;"),
    ("switch", "switch (a) { case a: return 1; } return 0;"),
    ("eq", "return a === a ? 1 : 0;"),
    ("in", "return 'f' in a ? 1 : 0;"),
    ("typeof", "return typeof a === 'object' ? 1 : 0;"),
    (
        "forof",
        "for (const x of [a]) { const w: B0 = x; } return 0;",
    ),
    (
        "forof_target",
        "let w: B0 = b; for (w of [a]) { } return 0;",
    ),
    ("closure_capture", "const g = (): B0 => a; return 0;"),
    ("arg_closure", "return take2(() => a);"),
    (
        "nested_fn_return",
        "function g(): B0 { return a; } return 0;",
    ),
    ("readonly_arr", "const ws: readonly B0[] = [a]; return 0;"),
    (
        "tuple_spread_lit",
        "const t: [A0] = [a]; const ws: [B0] = [...t]; return 0;",
    ),
    (
        "obj_spread_var",
        "const o1: { p: A0 } = { p: a }; const o: { p: B0 } = { ...o1 }; return 0;",
    ),
    (
        "index_read",
        "const xs: A0[] = [a]; const w: B0 = xs[0]; return 0;",
    ),
    (
        "prop_read",
        "const o1: { p: A0 } = { p: a }; const w: B0 = o1.p; return 0;",
    ),
    (
        "call_result",
        "return 0;@@function mk(a: A0): A0 { return a; } function h(a: A0): number { const w: B0 = mk(a); return 0; }",
    ),
    ("optional_prop", "const o: { p?: B0 } = { p: a }; return 0;"),
    ("param_optional", "return take3(a);"),
    (
        "two_union",
        "const w: B0 | A0 = a; const v: B0 = w as B0; return 0;",
    ),
    ("json", "return JSON.stringify(a).length;"),
    ("string_conv", "return String(a).length;"),
    (
        "array_of_union",
        "const ws: (B0 | number)[] = [a, 1]; return 0;",
    ),
    (
        "nested_cond_obj",
        "const o: { p: B0 } = c ? { p: a } : { p: b }; return 0;",
    ),
    (
        "set_spread",
        "const s = new Set<A0>([a]); const ws: B0[] = [...s]; return 0;",
    ),
    (
        "set_spread_call",
        "const s = new Set<A0>([a]); return rest(...s);",
    ),
    (
        "paren_spread",
        "const xs: A0[] = [a]; const ws: B0[] = [...(xs)]; return 0;",
    ),
    (
        "paren_spread_call",
        "const t: [A0] = [a]; return rest(...(t));",
    ),
    (
        "bound",
        "return 0;@@function g<X extends B0>(x: X): number { return 0; } function h(a: A0): number { return g(a); }",
    ),
    (
        "bound_literal",
        "return 0;@@function g<X extends B0>(x: { p: X }): number { return 0; } function h(a: A0): number { return g({ p: a }); }",
    ),
    (
        "union_receiver",
        "const w: B0 | { g: number } = a; return 0;",
    ),
    ("or_left_only", "const w: B0 = a || a; return 0;"),
    (
        "spread_lit_lit",
        "const ws: B0[] = [...[...[a]]]; return 0;",
    ),
    (
        "shorthand_param",
        "return 0;@@const a2: A0 = null!; function g(p = a2): number { const w: B0 = p; return 0; }",
    ),
    (
        "paren_object",
        "const o: { p: B0 } = ({ p: (a) }); return 0;",
    ),
];

/// The flows of [`FLOWS`] whose value reaches no slot of `B0`: compared
/// (by `===`, or as a `switch`'s discriminant and label, held at its own
/// type, INT-055), tested, made a string, or given to the global scope's
/// `unknown` (I-244, I-070: row `generic-value-conversions`' forms do not
/// cover a flow through `unknown`). (A thrown value flowed into a catch
/// variable's `unknown`, INT-056, until row `throw-error-only`, STC0043,
/// PRF-012, rejected a `throw` of no `Error`: a catch variable holds an
/// `Error` alone.)
const NO_SLOT_OF_B0: &[&str] = &[
    "console",
    "eq",
    "in",
    "json",
    "string_conv",
    "switch",
    "template",
    "typeof",
    "unknown_slot",
];

/// The program of the flow `form` of [`FLOWS`], at interfaces `depth`
/// levels deep ending in `a_leaf` and `b_leaf`.
fn flow_program(form: &str, depth: usize, (a_leaf, b_leaf): (&str, &str)) -> String {
    let (body, declarations) = form.split_once("@@").unwrap_or((form, ""));
    format!(
        "{}{}function take(b: B0): number {{\n  return 0;\n}}\nfunction rest(...bs: B0[]): number {{\n  return bs.length;\n}}\nfunction take2(g: () => B0): number {{\n  return 0;\n}}\nfunction take3(b?: B0): number {{\n  return 0;\n}}\n{declarations}\nfunction f(a: A0, b: B0, c: boolean): number {{\n  {body}\n}}\n",
        interface_chain("A", depth, a_leaf),
        interface_chain("B", depth, b_leaf),
    )
}

/// Whether `message` is a refusal or a rejection of a flow of a generic
/// function value: STC0036, or the lowering's defence (STC0025).
fn is_generic_flow_refusal(message: &str) -> bool {
    message.contains("takes no type arguments")
        || message.contains("whose type parameters differ by position")
        || message.contains("used as `")
        || message.contains("which may hold a generic function")
        || message.starts_with("a value of the type `")
}

#[test]
fn every_kind_of_flow_is_written_as_it_is_only_where_it_is_one_the_lowering_recognizes() {
    // Each flow of [`FLOWS`] of a value holding a generic member at a slot
    // holding a plain one, at 1 level and past the rule's walk (70): never
    // lowered as it is (each such tree would run the member with no type
    // arguments), but where the value reaches no slot of `B0`; at a slot of
    // the same generic member, at 1 level, no flow is refused for what it
    // holds (each is written as it is).
    let plain = "(key: string) => number | undefined";
    let generic_a = "<T>(key: string) => T | undefined";
    let generic_b = "<U>(key: string) => U | undefined";
    for depth in [1, 70] {
        for (name, form) in FLOWS {
            let source = flow_program(form, depth, (generic_a, plain));
            let found = messages(&source);
            if NO_SLOT_OF_B0.contains(name) {
                assert!(found.is_empty(), "{depth} {name}\n{found:#?}");
            } else {
                assert!(!found.is_empty(), "{depth} {name} lowered as it is");
            }
        }
    }
    for (name, form) in FLOWS {
        // (A nested array literal at an iterable of tuples: I-241's false
        // G2 of the arrays' `flatMap`, INT-047. A `for…of` whose head is
        // a variable declared outside the loop writes each value with no
        // conversion: refused where it may hold a generic function, the
        // fail-safe way, D-339, I-278, INT-047.)
        if *name == "map_ctor" || *name == "forof_target" {
            continue;
        }
        let source = flow_program(form, 1, (generic_a, generic_b));
        let found = messages(&source);
        assert!(
            !found.iter().any(|message| is_generic_flow_refusal(message)),
            "{name}\n{found:#?}"
        );
    }
}

#[test]
fn a_tuple_literal_spread_argument_is_received_element_by_element() {
    // `rest(...[a])` and `rest(...[load])`: the literal has no contextual
    // type, so its elements are held as they are; its elements reach the
    // rest parameter one by one. At a plain one refused (each lowered and
    // ran with no type arguments on round 12's candidate), at one of the
    // same generic member lowered.
    for depth in [1, 70] {
        let declarations = format!(
            "{}{}{}",
            interface_chain("A", depth, "<T>(key: string) => T | undefined"),
            readonly_chain("B", depth, "(key: string) => number | undefined"),
            interface_chain("G", depth, "<U>(key: string) => U | undefined"),
        );
        let source = format!(
            "{declarations}function rest(...bs: B0[]): number {{\n  return bs.length;\n}}\nfunction f(a: A0): number {{\n  return rest(...[a]);\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered("a value of the type `[A0]` used as `B0`")],
            "{depth}"
        );
        let source = format!(
            "{declarations}function rest(...gs: G0[]): number {{\n  return gs.length;\n}}\nfunction f(a: A0): number {{\n  return rest(...[a]);\n}}\n"
        );
        if depth == 1 {
            lowered(&source);
        }
    }
    let root = format!(
        "{ID}function rest(...ps: ((x: number) => number)[]): number {{\n  return ps.length;\n}}\nfunction f(): number {{\n  return rest(...[id]);\n}}\n"
    );
    assert_eq!(
        messages(&root),
        [not_lowered(
            "a value of the type `[<T>(x: T) => T]` used as `(x: number) => number`"
        )]
    );
    lowered(&format!(
        "{ID}function rest(...gs: (<U>(x: U) => U)[]): number {{\n  return gs.length;\n}}\nfunction f(): number {{\n  return rest(...[id]);\n}}\n"
    ));
}

#[test]
fn a_literal_of_no_contextual_type_is_walked_where_it_flows() {
    // An inner literal spread into another (`[...[a]]`, `[...[...[a]]]`)
    // has no contextual type: its elements are of its own element type,
    // and the literal flows to the outer one's slot as a whole. Refused at
    // a plain member (lowered with no refusal on round 12's candidate and
    // ran with no type arguments), lowered at the same generic one.
    for form in [
        "const ws: B0[] = [...[a]];",
        "const ws: B0[] = [...[...[a]]];",
    ] {
        for (leaf, refused) in [
            ("(key: string) => number | undefined", true),
            ("<U>(key: string) => U | undefined", false),
        ] {
            let source = format!(
                "{}{}function f(a: A0): number {{\n  {form}\n  return 0;\n}}\n",
                interface_chain("A", 1, "<T>(key: string) => T | undefined"),
                readonly_chain("B", 1, leaf),
            );
            let found = messages(&source);
            assert_eq!(!found.is_empty(), refused, "{form} {leaf}\n{found:#?}");
            assert!(
                found.iter().all(|message| message
                    .starts_with(&not_lowered("a value of the type `A0[]` used as ")[..44])),
                "{form}\n{found:#?}"
            );
        }
    }
}

#[test]
fn a_flow_the_checker_does_not_relate_is_its_errors() {
    // `const w: { f: (k: number) => … } = a` of an `a: A0` whose member
    // takes a string: the checker rejects it, and the flow is no pair the
    // walk can read. With its error: the error alone (the tree is unfit to
    // run), under a suppression directive too, which hides nothing (row
    // `suppression-directives`, PRF-002; round 12's candidate lowered it
    // when a directive hid the error, and the member ran with no type
    // arguments).
    let declarations = interface_chain("A", 1, "<T>(key: string) => T | undefined");
    let body = "const w: { f: (k: number) => number | undefined } = a;\n  return 0;";
    let found = messages(&format!(
        "{declarations}function f(a: A0): number {{\n  {body}\n}}\n"
    ));
    assert!(
        found.len() == 1 && found[0].starts_with("Type 'A0' is not assignable"),
        "{found:#?}"
    );
    let found = messages(&format!(
        "{declarations}function f(a: A0): number {{\n  // @ts-ignore\n  {body}\n}}\n"
    ));
    assert_eq!(
        found,
        [
            "Type 'A0' is not assignable to type '{ f: (k: number) => number | undefined; }'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ]
    );
}

#[test]
fn values_held_as_they_are_where_they_are_written_lower() {
    // A shorthand property of no contextual type, an unannotated
    // parameter's default and an unannotated variable hold the value at
    // its own type: recognized as such, no refusal.
    let declarations = interface_chain("A", 70, "<T>(key: string) => T | undefined");
    for body in [
        "const o = { a };\n  return 0;",
        "const xs = [a];\n  const ys = [...xs];\n  return ys.length;",
        "const o = { p: a };\n  const q = { ...o };\n  return 0;",
        "const v = c ? a : a;\n  return 0;",
    ] {
        lowered(&format!(
            "{declarations}function f(a: A0, c: boolean): number {{\n  {body}\n}}\n"
        ));
    }
    lowered(&format!(
        "{declarations}const a0: A0 = null!;\nfunction g(p = a0): number {{\n  return 0;\n}}\n"
    ));
}

// ---------------------------------------------------------------------
// Review round 14
// ---------------------------------------------------------------------

#[test]
fn a_generic_member_the_runtime_calls_on_its_own_is_refused_at_its_type() {
    // JavaScript calls a value's `toString` or `valueOf` with no type
    // arguments at a template's span, an operand of `+` or a unary
    // operator, `String(v)`, `console.log`, an array's `join`: a type
    // holding one of a generic function type is refused wherever it is
    // (each program lowered on round 13's candidate and ran with no type
    // arguments), as the base refused it; a plain one lowers.
    let declarations = "function gstr<T>(): string {\n  return \"abc\";\n}\nfunction gnum<T>(): number {\n  return 3;\n}\nfunction pstr(): string {\n  return \"abc\";\n}\ninterface S0 {\n  toString: <T>() => string;\n}\ninterface S1 {\n  toString<T>(): string;\n}\ninterface V0 {\n  valueOf: <T>() => number;\n}\ninterface J0 {\n  toJSON: <T>() => string;\n}\ninterface L0 {\n  toLocaleString: <T>() => string;\n}\n";
    for body in [
        "const o = { toString: gstr };\n  return `${o}`.length;",
        "const o: S0 = { toString: gstr };\n  return `${o}`.length;",
        "const o: S1 = { toString: gstr };\n  return String(o).length;",
        "const w = { a: { b: { c: { toString: gstr } } } };\n  return `${w.a.b.c}`.length;",
        "const o: S0 = { toString: gstr };\n  return [o].join(\",\").length;",
        "const o: S0 = { toString: gstr };\n  console.log(o);\n  return 0;",
        "const o: V0 = { valueOf: gnum };\n  return +o;",
        "const o: V0 = { valueOf: gnum };\n  return -o;",
        "const o: J0 = { toJSON: gstr };\n  return JSON.stringify(o).length;",
        "const o: L0 = { toLocaleString: gstr };\n  return 0;",
        // A member stored under such a name through an index signature
        // (round 14's fix check: each ran with no type arguments).
        "const r: { [k: string]: <T>() => string } = {};\n  r[\"toString\"] = gstr;\n  return String(r).length;",
        "const r: Record<string, <T>() => string> = {};\n  r[\"toString\"] = gstr;\n  return `${r}`.length;",
        "const r: { [k: string]: <T>() => number } = {};\n  r[\"valueOf\"] = gnum;\n  return +r;",
    ] {
        let found = messages(&format!(
            "{declarations}function main(): number {{\n  {body}\n}}\n"
        ));
        // (A unary operator of an object is row `unary-numeric`'s error
        // too since PRF-003; the type's refusal stays beside it. A write by
        // the name of `Object`'s method `toString`, which the pin resolves
        // the key to over the index signature, is row `method-slot-write`'s,
        // O-192, PRF-024; the prelude's `Object` has no `valueOf`, so that
        // key is the index signature's.)
        let refused = |message: &String| message.starts_with(&not_lowered("the type `")[..34]);
        let method_writes = found
            .iter()
            .filter(|message| message.ends_with(common::METHOD_WRITE))
            .count();
        assert_eq!(
            method_writes,
            usize::from(body.contains("  r[\"toString\"]")),
            "{body}\n{found:#?}"
        );
        assert!(
            found.iter().any(refused)
                && found.iter().all(|message| {
                    refused(message)
                        || message.starts_with("Unary '")
                        || message.ends_with(common::METHOD_WRITE)
                }),
            "{body}\n{found:#?}"
        );
    }
    lowered(&format!(
        "{declarations}function main(): number {{\n  const o = {{ toString: pstr }};\n  return `${{o}}`.length;\n}}\n"
    ));
    // A plain function at a string index signature, and a generic one at
    // a number's, which holds no such name. (The first writes `Object`'s
    // method: row `method-slot-write`'s error, O-192, PRF-024, beside which
    // the program lowers as without it.)
    let source = format!(
        "{declarations}function main(): number {{\n  const r: {{ [k: string]: () => string }} = {{}};\n  r[\"toString\"] = pstr;\n  return String(r).length;\n}}\n"
    );
    let (_, others) = common::typecheck_writing_methods(&source, FILE, &["r[\"toString\"]"]);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    lowered(&format!(
        "{declarations}function main(): number {{\n  const r: {{ [k: number]: <T>() => string }} = {{}};\n  r[0] = gstr;\n  return 0;\n}}\n"
    ));
}

/// `@acme/gen`: `HandlerP`, a property of a generic function type, and
/// `Handler`, a generic method, each dispatched through a vtable.
fn generic_handlers() -> submilli_front_end::PackageDeclaration {
    use submilli_front_end::{
        Dispatch, GenericParameters, MethodSig, Param, PropertySig, Span, TypeKind, TypeSymbol,
        mangle,
    };
    let key_result = |generics: GenericParameters| Type::Function {
        generics,
        params: vec![Type::String],
        optional: 0,
        ret: Box::new(Type::union(vec![
            Type::TypeVar("T".to_string()),
            Type::Undefined,
        ])),
        predicate: None,
        has_rest: false,
    };
    let interface =
        |name: &str, methods: Vec<(String, MethodSig)>, properties: Vec<(String, PropertySig)>| {
            (
                name.to_string(),
                TypeSymbol {
                    name: name.to_string(),
                    mangled_name: mangle::package_symbol("@acme/gen", name),
                    declaration_span: Span::at(FileId(0)),
                    kind: TypeKind::Interface {
                        call: None,
                        construct: None,
                        extends: Vec::new(),
                        more_indexes: Vec::new(),
                        generics: GenericParameters::default(),
                        methods: methods.into_iter().collect(),
                        properties: properties.into_iter().collect(),
                        index: None,
                        dispatch: Dispatch::VTable,
                        doc: None,
                    },
                    type_only: false,
                },
            )
        };
    let mut declaration = submilli_front_end::PackageDeclaration::with_package("@acme/gen");
    declaration.types.extend([
        interface(
            "HandlerP",
            Vec::new(),
            vec![(
                "run".to_string(),
                PropertySig {
                    ty: key_result(GenericParameters::unconstrained(vec!["T".to_string()])),
                    readonly: false,
                    optional: false,
                    intrinsic: false,
                    doc: None,
                },
            )],
        ),
        interface(
            "Handler",
            vec![(
                "run".to_string(),
                MethodSig {
                    abstract_member: false,
                    private_name: false,
                    overloads: Vec::new(),
                    optional: false,
                    generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                    params: vec![Param::new("key", Type::String)],
                    ret: Type::union(vec![Type::TypeVar("T".to_string()), Type::Undefined]),
                    predicate: None,
                    inherited_from: None,
                    reads_this: false,
                    doc: None,
                },
            )],
            Vec::new(),
        ),
    ]);
    declaration
}

#[test]
fn a_callers_interface_that_holds_a_generic_member_is_read_past_the_rules_walk() {
    // A value of a caller package's interface holding a generic member
    // (a property's or a method's), filled by the script, nested 70
    // levels in a type held at one whose interfaces end in a plain
    // member: refused (round 13's candidate took a package's interface as
    // plain past the walk, and it ran with no type arguments); at 1 level
    // STC0036.
    use submilli_tsc::Features;
    use submilli_tsc::typechecker::infer::infer_with_features;
    let package = generic_handlers();
    for interface in ["HandlerP", "Handler"] {
        for depth in [1, 70] {
            let open = "{ p: ".repeat(depth);
            let close = " }".repeat(depth);
            // (`VB`'s members are readonly: a writable one would be row
            // `writable-member-invariance`'s error, O-21, PRF-020, D-933.)
            let open_readonly = "{ readonly p: ".repeat(depth);
            let source = format!(
                "import {{ get }} from \"submilli:session\";\nimport * as gen from \"@acme/gen\";\nfunction load<T>(key: string): T | undefined {{\n  return get<T>(key);\n}}\ntype VA = {open}gen.{interface}{close};\ntype VB = {open_readonly}{{ readonly run: (key: string) => number | undefined }}{close};\nfunction f(va: VA): number {{\n  const vb: VB = va;\n  return 0;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let (tree, diagnostics) = submilli_tsc::SyntaxTree::parse(&source, FILE).unwrap();
            assert_eq!(diagnostics, []);
            let all: Vec<submilli_front_end::PackageDeclaration> = common::runtime()
                .into_iter()
                .chain([package.clone()])
                .collect();
            let refs: Vec<&submilli_front_end::PackageDeclaration> = all.iter().collect();
            let found: Vec<String> =
                match infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]) {
                    Ok((_, diagnostics)) => diagnostics.into_iter().map(|d| d.message).collect(),
                    Err(error) => {
                        assert!(error.fatal.is_none(), "{:?}", error.fatal);
                        error.diagnostics.into_iter().map(|d| d.message).collect()
                    }
                };
            let expected = if depth == 1 {
                "a value of the type `VA` is used as `VB`"
            } else {
                "this compiler cannot lower a value of the type `VA` used as `VB`"
            };
            assert!(
                found.len() == 1 && found[0].starts_with(expected),
                "{interface} {depth}\n{found:#?}"
            );
        }
    }
}

/// The slot of a property's value is the property its literal's type has
/// (I-547), and where that is another's (a later spread's, a later property's
/// of a computed name), the one its value declares: a generic value is
/// converted in each of them, at the type of its own.
#[test]
fn a_generic_value_in_a_property_is_converted_wherever_its_literal_ends() {
    let whole = "const whole: { f: (x: number) => number } = { f: (x) => x };\nconst name = \"f\" as const;\n";
    for literal in [
        "{ f: id }",
        "{ ...whole, f: id }",
        "{ [name]: id }",
        "{ \"f\": id }",
        "({ f: (id) })",
    ] {
        let typed_ast = lowered(&format!(
            "{ID}{whole}function main(): number {{\n  const o: {{ f: (x: number) => number }} = {literal};\n  return o.f(2);\n}}\n"
        ));
        let converted = expressions(&typed_ast)
            .into_iter()
            .filter(|(_, e)| matches!(e.kind, TypedExprKind::InstantiateFunction { .. }))
            .count();
        assert_eq!(converted, 1, "{literal}");
    }
}

/// Object literals nested in each other, each with a method, are checked once:
/// not once for each literal around them (I-547).
#[test]
fn nested_literals_with_methods_lower_in_bounded_time() {
    let nested = |levels: usize| {
        format!(
            "function main(): void {{ const o = {}1{}; }}\n",
            "{ g() { return 1; }, h: ".repeat(levels),
            " }".repeat(levels)
        )
    };
    let time = |levels: usize| {
        let source = nested(levels);
        (0..3)
            .map(|_| {
                let start = std::time::Instant::now();
                messages(&source);
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    // (Three doublings of a type written out at each level, D-204, are 64
    // times as much; the literal again at each level was 500.)
    let (few, many) = (time(20), time(160));
    assert!(
        many < few * 100,
        "20 levels take {few:?}, 160 take {many:?}"
    );
}
