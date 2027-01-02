//! The script's own type declarations through the API (INT-016, D-199):
//! an `interface`, a `type` and an `enum` of a script as the typed AST's
//! `TypedTypeDecl`s, with their mangled names and generics; the types that
//! name them (`InterfaceRef`, `Alias`, `AliasRef`, `NumberEnum`,
//! `StringEnum`); the reads of an enum's members; the types declared in a
//! block, lifted under a key of their own; a recursive alias, and a
//! utility type applied to an alias inside its own definition, lowered to
//! a synthesized recursive alias (SUB-2154). The parity crate runs such
//! trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::float_cmp
)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    InterfaceNarrowingTest, TypedInterfaceDecl, TypedInterfaceMember, TypedTypeAliasDecl,
    TypedTypeDecl,
};
use submilli_front_end::types::{EnumMember, LiteralF64, TupleType};
use submilli_front_end::{
    FieldNarrowingTest, FileId, GenericParameters, IndexSignature, MangledName, Member, MemberKey,
    ObjectField, Package, Type, TypedAst, TypedExprKind, mangle,
};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The message of O-46's rule (PRF-013) at an interface of a call
/// signature and fields.
const CALLABLE_WITH_FIELDS: &str =
    "Interfaces with a call signature and fields are excluded from this language profile.";

/// The typed AST of `source`, lowered beside the diagnostics `expected`
/// (the profile's rules only add diagnostics, D-231).
fn lowered_beside(source: &str, expected: &[&str]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        expected,
        "{source}\n{diagnostics:#?}"
    );
    typed_ast
}

/// The messages of the diagnostics of `source`, which must not lower.
fn refused(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(!diagnostics.is_empty(), "{source}");
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// Row `any-ban`'s error at a written `any` (PRF-015).
const ANY_WRITTEN: &str = "The type 'any' is excluded from this language profile.";

/// The STC0025 message of `construct`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn main_name(key: &str) -> MangledName {
    mangle::package_symbol(mangle::USER_PACKAGE, key)
}

fn interface(key: &str, args: Vec<Type>) -> Type {
    Type::interface_ref(Package::user(), key, main_name(key), args)
}

fn alias(key: &str, args: Vec<Type>, ty: Type) -> Type {
    Type::alias_ty(Package::user(), key, main_name(key), args, Box::new(ty))
}

fn alias_ref(key: &str, args: Vec<Type>) -> Type {
    Type::alias_ref(Package::user(), key, main_name(key), args)
}

fn var(name: &str) -> Type {
    Type::TypeVar(name.to_string())
}

fn field(ty: Type) -> ObjectField {
    ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    }
}

fn optional(ty: Type) -> ObjectField {
    ObjectField {
        optional: true,
        ..field(ty)
    }
}

fn object(fields: Vec<(&str, ObjectField)>) -> Type {
    Type::Object {
        more_indexes: Vec::new(),
        fields: fields
            .into_iter()
            .map(|(name, field)| (name.to_string(), field))
            .collect(),
        index: None,
    }
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

/// The declaration of the type whose key is `key`.
fn declaration<'t>(typed_ast: &'t TypedAst, key: &str) -> &'t TypedTypeDecl {
    typed_ast
        .types
        .iter()
        .find(|declaration| declaration_name(declaration) == key)
        .unwrap_or_else(|| panic!("no declaration `{key}` in {:#?}", typed_ast.types))
}

fn declaration_name(declaration: &TypedTypeDecl) -> &str {
    match declaration {
        TypedTypeDecl::Interface(declaration) => &declaration.name.name,
        TypedTypeDecl::Class(declaration) => &declaration.name.name,
        TypedTypeDecl::NumberEnum(declaration) => &declaration.name.name,
        TypedTypeDecl::StringEnum(declaration) => &declaration.name.name,
        TypedTypeDecl::Alias(declaration) => &declaration.name.name,
    }
}

fn interface_declaration<'t>(typed_ast: &'t TypedAst, key: &str) -> &'t TypedInterfaceDecl {
    match declaration(typed_ast, key) {
        TypedTypeDecl::Interface(declaration) => declaration,
        other => panic!("{other:#?}"),
    }
}

fn alias_declaration<'t>(typed_ast: &'t TypedAst, key: &str) -> &'t TypedTypeAliasDecl {
    match declaration(typed_ast, key) {
        TypedTypeDecl::Alias(declaration) => declaration,
        other => panic!("{other:#?}"),
    }
}

/// The type of the first parameter of the script's function `name`.
fn parameter_type(typed_ast: &TypedAst, name: &str) -> Type {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .unwrap();
    function.params[0].ty.clone()
}

/// The expressions of the tree.
fn expressions(typed_ast: &TypedAst) -> Vec<(TypedExprKind, Type)> {
    typed_ast
        .expr_ids()
        .unwrap()
        .map(|id| {
            let expr = typed_ast.try_expr(id).unwrap();
            (expr.kind.clone(), expr.ty.clone())
        })
        .collect()
}

/// The text of `source` at a declaration's name.
fn text_at(source: &str, span: submilli_front_end::Span) -> &str {
    &source[span.start as usize..span.end as usize]
}

// ---------------------------------------------------------------------
// Interfaces
// ---------------------------------------------------------------------

#[test]
fn an_interface_is_a_declaration_of_its_members_and_the_types_that_name_it_refer_to_it() {
    let source = "interface Point {\n  x: number;\n  readonly y?: string;\n  near(other: Point, slack?: number): boolean;\n}\nfunction f(p: Point): void {}\n";
    let typed_ast = lowered(source);
    let point = interface("Point", Vec::new());
    assert_eq!(parameter_type(&typed_ast, "f"), point);
    let declaration = interface_declaration(&typed_ast, "Point");
    assert_eq!(text_at(source, declaration.name.span), "Point");
    assert!(declaration.generics.is_empty());
    assert_eq!(declaration.index, None);
    assert_eq!(
        declaration.property_names,
        BTreeSet::from(["x".to_string(), "y".to_string()])
    );
    let [
        TypedInterfaceMember::Property {
            name: x,
            ty: x_ty,
            readonly: false,
            optional: false,
            ..
        },
        TypedInterfaceMember::Property {
            name: y,
            ty: y_ty,
            readonly: true,
            optional: true,
            ..
        },
        TypedInterfaceMember::Method {
            name: near,
            generics,
            params,
            return_type,
            ..
        },
    ] = declaration.members.as_slice()
    else {
        panic!("{:#?}", declaration.members);
    };
    assert_eq!((x.name.as_str(), x_ty), ("x", &Type::Number));
    // An optional member's type is written without the `undefined` the
    // checker adds.
    assert_eq!((y.name.as_str(), y_ty), ("y", &Type::String));
    assert_eq!(text_at(source, near.span), "near");
    assert!(generics.is_empty());
    assert_eq!(return_type, &Type::Boolean);
    let [other, slack] = params.as_slice() else {
        panic!("{params:#?}");
    };
    assert_eq!(
        (other.name.name.as_str(), &other.ty, other.optional),
        ("other", &point, false)
    );
    assert_eq!(
        (slack.name.name.as_str(), &slack.ty, slack.optional),
        ("slack", &Type::Number, true)
    );
}

#[test]
fn a_generic_interface_has_its_type_parameters_with_their_bounds() {
    let source = "interface Box<T extends string, U = number> {\n  v: T;\n  w: U[];\n}\nfunction f(b: Box<\"a\", boolean>): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        parameter_type(&typed_ast, "f"),
        interface(
            "Box",
            vec![Type::StringLiteral("a".to_string()), Type::Boolean]
        )
    );
    let declaration = interface_declaration(&typed_ast, "Box");
    assert_eq!(declaration.generics.names, ["T", "U"]);
    assert_eq!(
        declaration.generics.constraints.get("T"),
        Some(&Type::String)
    );
    assert_eq!(declaration.generics.constraints.get("U"), None);
    let tys: Vec<&Type> = declaration
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::Property { ty, .. } => ty,
            _ => panic!("{member:#?}"),
        })
        .collect();
    assert_eq!(tys, [&var("T"), &array_of(var("U"))]);
}

#[test]
fn an_interfaces_call_and_index_signatures_are_its_members() {
    let source = "interface Op {\n  (x: number): number;\n}\ninterface Dict {\n  [key: string]: number;\n}\nfunction f(op: Op): void {}\nfunction g(d: Dict): void {}\n";
    let typed_ast = lowered(source);
    let op = interface_declaration(&typed_ast, "Op");
    let [
        TypedInterfaceMember::CallSignature {
            span,
            params,
            return_type,
            ..
        },
    ] = op.members.as_slice()
    else {
        panic!("{:#?}", op.members);
    };
    // Upstream's member of a call signature (SUB-1524), from its opening
    // parenthesis.
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        "(x: number): number;"
    );
    assert_eq!(params.len(), 1);
    assert_eq!(return_type, &Type::Number);
    let dict = interface_declaration(&typed_ast, "Dict");
    assert!(dict.members.is_empty());
    assert_eq!(
        dict.index,
        Some(IndexSignature {
            string_keyof_includes_number: true,
            key: Box::new(Type::String),
            value: Box::new(Type::Number),
            readonly: false,
        })
    );
}

#[test]
fn an_interfaces_reference_has_its_runtime_test() {
    let source =
        "interface Named {\n  name: string;\n}\nfunction f(n: Named): Named {\n  return n;\n}\n";
    let typed_ast = lowered(source);
    let named = interface("Named", Vec::new());
    let Some(FieldNarrowingTest::Interface(InterfaceNarrowingTest {
        members, methods, ..
    })) = typed_ast.runtime_type_tests.get(&named)
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert_eq!(
        members.get("name").map(|member| &member.ty),
        Some(&Type::String)
    );
    assert!(methods.is_empty());
}

#[test]
fn an_interfaces_member_is_read_and_called_as_a_vtable_interfaces() {
    // A user's interface is dispatched through a vtable: a property is a
    // field of the value, and a method is called with the interface.
    let source = "interface Counter {\n  count: number;\n  next(by: number): number;\n}\nfunction f(c: Counter): number {\n  return c.next(c.count);\n}\n";
    let typed_ast = lowered(source);
    let kinds: Vec<TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert!(
        kinds.iter().any(|kind| matches!(
            kind,
            TypedExprKind::FieldAccess { name, .. } if name.name == "count"
        )),
        "{kinds:#?}"
    );
    assert!(
        kinds.iter().any(|kind| matches!(
            kind,
            TypedExprKind::MethodCall { iface, member, .. }
                if *iface == main_name("Counter") && member.is_named("next")
        )),
        "{kinds:#?}"
    );
}

// ---------------------------------------------------------------------
// Aliases
// ---------------------------------------------------------------------

#[test]
fn an_alias_labels_the_type_it_names_and_is_a_declaration() {
    let source = "type P = { x: number };\ntype Id = number | string;\ntype Pair = [number, string];\ntype Words = string[];\ntype Name = string;\nfunction f(p: P): void {}\nfunction g(id: Id): void {}\nfunction h(pair: Pair): void {}\nfunction i(words: Words): void {}\nfunction j(name: Name): void {}\n";
    let typed_ast = lowered(source);
    let p_body = object(vec![("x", field(Type::Number))]);
    let id_body = Type::union(vec![Type::Number, Type::String]);
    let pair = Type::Tuple(TupleType {
        variadic: None,
        elements: vec![Type::Number, Type::String],
        optional: 0,
    });
    let words = array_of(Type::String);
    for (function, expected) in [
        ("f", alias("P", Vec::new(), p_body.clone())),
        ("g", alias("Id", Vec::new(), id_body.clone())),
        ("h", alias("Pair", Vec::new(), pair.clone())),
        // The checker keeps the alias of an array or a tuple it declares,
        // and none of a primitive: the type is what TypeScript reads.
        ("i", alias("Words", Vec::new(), words.clone())),
        ("j", Type::String),
    ] {
        assert_eq!(parameter_type(&typed_ast, function), expected, "{function}");
    }
    for (key, body) in [
        ("P", p_body),
        ("Id", id_body),
        ("Pair", pair),
        ("Words", words),
        ("Name", Type::String),
    ] {
        let declaration = alias_declaration(&typed_ast, key);
        assert!(declaration.generics.is_empty(), "{key}");
        assert_eq!(declaration.ty, body, "{key}");
    }
}

#[test]
fn a_generic_alias_is_labelled_with_its_type_arguments() {
    let source = "type Wrap<T> = { v: T };\nfunction f(w: Wrap<number>): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        parameter_type(&typed_ast, "f"),
        alias(
            "Wrap",
            vec![Type::Number],
            object(vec![("v", field(Type::Number))])
        )
    );
    let declaration = alias_declaration(&typed_ast, "Wrap");
    assert_eq!(declaration.generics.names, ["T"]);
    assert_eq!(declaration.ty, object(vec![("v", field(var("T")))]));
}

#[test]
fn a_recursive_alias_names_itself_by_a_reference() {
    let source = "type List = { v: number; next: List | null };\nfunction f(l: List): void {}\n";
    let typed_ast = lowered(source);
    let body = object(vec![
        (
            "next",
            field(Type::union(vec![Type::Null, alias_ref("List", Vec::new())])),
        ),
        ("v", field(Type::Number)),
    ]);
    assert_eq!(
        parameter_type(&typed_ast, "f"),
        alias("List", Vec::new(), body.clone())
    );
    assert_eq!(alias_declaration(&typed_ast, "List").ty, body);
    // A generic one, at other type arguments inside itself.
    let source =
        "type Grow<T> = { v: T; more: Grow<T[]> | null };\nfunction f(g: Grow<number>): void {}\n";
    let typed_ast = lowered(source);
    let declaration = alias_declaration(&typed_ast, "Grow");
    assert_eq!(
        declaration.ty,
        object(vec![
            (
                "more",
                field(Type::union(vec![
                    Type::Null,
                    alias_ref("Grow", vec![array_of(var("T"))])
                ]))
            ),
            ("v", field(var("T"))),
        ])
    );
}

#[test]
fn a_utility_type_of_an_alias_inside_its_own_definition_is_a_synthesized_recursive_alias() {
    // tsc accepts `Partial<Tree>` inside `Tree`; upstream's own front end
    // rejects it (SUB-2154). The application, met again inside itself,
    // refers to an alias the lowering synthesizes for it, whose body is
    // the application's type.
    let source = "type Tree = { kids: Partial<Tree>[] };\nfunction f(t: Tree): void {}\n";
    let typed_ast = lowered(source);
    let synthesized = alias_declaration(&typed_ast, "Partial%u1");
    assert!(synthesized.generics.is_empty());
    assert_eq!(
        synthesized.ty,
        object(vec![(
            "kids",
            optional(array_of(alias_ref("Partial%u1", Vec::new())))
        )])
    );
    let partial = Type::alias_ty(
        Package::prelude(),
        "Partial",
        mangle::prelude("Partial"),
        vec![alias_ref("Tree", Vec::new())],
        Box::new(synthesized.ty.clone()),
    );
    let body = object(vec![("kids", field(array_of(partial)))]);
    assert_eq!(alias_declaration(&typed_ast, "Tree").ty, body);
    assert_eq!(
        parameter_type(&typed_ast, "f"),
        alias("Tree", Vec::new(), body)
    );
}

// ---------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------

#[test]
fn an_enum_is_a_declaration_of_its_members_values() {
    let source = "enum Color {\n  Red,\n  Green = 5,\n  Blue,\n  Mask = 1 << 3,\n}\nenum Dir {\n  Up = \"U\",\n  Down = \"D\",\n}\nfunction f(c: Color, d: Dir): void {}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::NumberEnum(color) = declaration(&typed_ast, "Color") else {
        panic!();
    };
    let members: Vec<(&str, f64)> = color
        .members
        .iter()
        .map(|member| (member.name.name.as_str(), member.value))
        .collect();
    assert_eq!(
        members,
        [("Red", 0.0), ("Green", 5.0), ("Blue", 6.0), ("Mask", 8.0)]
    );
    let TypedTypeDecl::StringEnum(dir) = declaration(&typed_ast, "Dir") else {
        panic!();
    };
    let members: Vec<(&str, &str)> = dir
        .members
        .iter()
        .map(|member| (member.name.name.as_str(), member.value.as_str()))
        .collect();
    assert_eq!(members, [("Up", "U"), ("Down", "D")]);
    let f = &typed_ast.functions[0];
    assert_eq!(
        f.params[0].ty,
        Type::number_enum(Package::user(), "Color", main_name("Color"))
    );
    assert_eq!(
        f.params[1].ty,
        Type::string_enum(Package::user(), "Dir", main_name("Dir"))
    );
}

#[test]
fn an_enum_members_read_is_its_value() {
    let source = "enum Color {\n  Red,\n  Green = 5,\n}\nenum Dir {\n  Up = \"U\",\n  Down = \"D\",\n}\nfunction f(): number {\n  const c = Color.Green;\n  const d: Dir = Dir.Down;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let reads = expressions(&typed_ast);
    let green = reads
        .iter()
        .find(|(kind, _)| matches!(kind, TypedExprKind::NumberEnumMember { .. }))
        .unwrap();
    let TypedExprKind::NumberEnumMember {
        enum_mangled,
        variant,
        value,
    } = &green.0
    else {
        unreachable!();
    };
    assert_eq!(
        (enum_mangled, variant.name.as_str(), *value),
        (&main_name("Color"), "Green", 5.0)
    );
    assert_eq!(
        green.1,
        Type::NumberEnum {
            mangled: main_name("Color"),
            package: Package::user(),
            name: "Color".to_string(),
            member: Some(EnumMember::new("Green", LiteralF64(5.0), 2)),
        }
    );
    assert!(
        reads.iter().any(|(kind, _)| matches!(
            kind,
            TypedExprKind::StringEnumMember { enum_mangled, variant, value }
                if *enum_mangled == main_name("Dir") && variant.name == "Down" && value == "D"
        )),
        "{reads:#?}"
    );
    // The member's type has its runtime test.
    assert!(typed_ast.runtime_type_tests.contains_key(&green.1));
}

// ---------------------------------------------------------------------
// Types declared in a block
// ---------------------------------------------------------------------

#[test]
fn a_type_declared_in_a_block_is_lifted_under_a_key_of_its_own() {
    let source =
        "function f(): number {\n  type N = number | string;\n  const n: N = 1;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let start = source.find("{\n  type").unwrap();
    let key = format!("N%{start}");
    let declaration = alias_declaration(&typed_ast, &key);
    assert_eq!(text_at(source, declaration.name.span), "N");
    let n = Type::union(vec![Type::Number, Type::String]);
    assert_eq!(declaration.ty, n);
    // Two blocks may declare one name.
    let source = "function f(): number {\n  {\n    interface I { a: number }\n  }\n  {\n    interface I { b: string }\n  }\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let keys: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(keys.len(), 2, "{keys:?}");
    assert!(keys.iter().all(|key| key.starts_with("I%")), "{keys:?}");
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn a_type_declared_in_a_generic_function_lifts_its_functions_type_parameters() {
    let source = "function f<T>(x: T): T {\n  interface Box {\n    v: T;\n  }\n  let b: Box | null = null;\n  return x;\n}\n";
    let typed_ast = lowered(source);
    let start = source.find("{\n  interface").unwrap();
    let key = format!("Box%{start}%1");
    let declaration = interface_declaration(&typed_ast, &key);
    assert_eq!(declaration.generics.names, ["T"]);
    let TypedInterfaceMember::Property { ty, .. } = &declaration.members[0] else {
        panic!();
    };
    assert_eq!(ty, &var("T"));
}

// ---------------------------------------------------------------------
// What is still refused
// ---------------------------------------------------------------------

/// The runtime test of the interface reference `key` in `typed_ast`.
fn interface_test<'t>(typed_ast: &'t TypedAst, key: &Type) -> &'t InterfaceNarrowingTest {
    match typed_ast.runtime_type_tests.get(key) {
        Some(FieldNarrowingTest::Interface(test)) => test,
        _ => panic!("no test of {key}: {:#?}", typed_ast.runtime_type_tests),
    }
}

/// The names and types of a runtime test's members.
fn member_types(test: &InterfaceNarrowingTest) -> Vec<(&str, &Type)> {
    test.members
        .iter()
        .map(|(name, member)| (name.as_str(), &member.ty))
        .collect()
}

#[test]
fn an_interface_that_extends_another_keeps_its_bases_and_inherits_their_members() {
    // CD-005 (D-220): the bases as written, in the interface's own type
    // parameters; the declaration's own members in `members`, every
    // property in `property_names`; the entry (here its runtime test at
    // `B<number>`) with every member TypeScript resolves.
    let source = "interface A<T> {\n  a: T;\n  m(x: T): T;\n}\ninterface B<U> extends A<U[]> {\n  b: U;\n}\nfunction f(x: B<number>): B<number> {\n  return x;\n}\n";
    let typed_ast = lowered(source);
    let b = interface_declaration(&typed_ast, "B");
    assert_eq!(b.extends, [interface("A", vec![array_of(var("U"))])]);
    assert_eq!(b.generics.names, ["U"]);
    assert_eq!(
        b.members
            .iter()
            .map(|member| match member {
                TypedInterfaceMember::Property { name, .. }
                | TypedInterfaceMember::Method { name, .. } => name.name.as_str(),
                _ => panic!("{member:#?}"),
            })
            .collect::<Vec<_>>(),
        ["b"]
    );
    assert_eq!(
        b.property_names
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(interface_declaration(&typed_ast, "A").extends.is_empty());
    let test = interface_test(&typed_ast, &interface("B", vec![Type::Number]));
    let m = Type::Function {
        generics: GenericParameters::default(),
        params: vec![array_of(Type::Number)],
        optional: 0,
        ret: Box::new(array_of(Type::Number)),
        predicate: None,
        has_rest: false,
    };
    assert_eq!(
        member_types(test),
        [
            ("a", &array_of(Type::Number)),
            ("b", &Type::Number),
            ("m", &m)
        ]
    );
    assert_eq!(
        test.methods.iter().map(String::as_str).collect::<Vec<_>>(),
        ["m"]
    );
}

#[test]
fn an_own_member_overrides_an_inherited_one_and_two_bases_give_one() {
    // `resolveObjectTypeMembers`: an own member of a name hides the
    // base's; a member both bases declare (TypeScript requires them to
    // agree, TS2320) is the interface's once; an index signature and a
    // generic method are inherited (the method of its generic function
    // type in the test, INT-049). (`A`'s `a` is read-only: a writable
    // one relates `Over`'s invariantly, row `writable-member-invariance`,
    // O-21, PRF-020.)
    let source = "interface A {\n  readonly a: number;\n  m<U>(x: U): U;\n  [k: string]: unknown;\n}\ninterface Over extends A {\n  a: 1;\n}\ninterface O1 {\n  x: number;\n  f(): void;\n}\ninterface O2 {\n  x: number;\n  f(): void;\n}\ninterface Two extends O1, O2 {\n  y: number;\n}\nfunction f(o: Over, t: Two): Two {\n  return t;\n}\nfunction g(o: Over): Over {\n  return o;\n}\n";
    let typed_ast = lowered(source);
    let over = interface_test(&typed_ast, &interface("Over", Vec::new()));
    let types = member_types(over);
    assert_eq!(types[0], ("a", &Type::NumberLiteral(LiteralF64(1.0))));
    assert!(
        matches!(types.as_slice(), [_, ("m", m)] if m.is_generic_function()),
        "{types:#?}"
    );
    assert_eq!(over.methods.iter().collect::<Vec<_>>(), ["m"]);
    assert_eq!(
        over.index
            .as_ref()
            .map(|index| (&*index.key, &*index.value)),
        Some((&Type::String, &Type::Unknown))
    );
    let over_declaration = interface_declaration(&typed_ast, "Over");
    assert!(over_declaration.index.is_some(), "{over_declaration:#?}");
    let two = interface_test(&typed_ast, &interface("Two", Vec::new()));
    assert_eq!(
        two.members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["f", "x", "y"]
    );
    assert_eq!(
        interface_declaration(&typed_ast, "Two").extends,
        [interface("O1", Vec::new()), interface("O2", Vec::new())]
    );
}

#[test]
fn a_base_may_be_an_alias_of_an_object_type_a_utility_type_or_a_call_signature() {
    // TypeScript's bases are any object type of statically known members
    // (D-220): an alias, written back as its label, `Partial<Q>`, and an
    // interface whose call signature is inherited as its `call` (beside
    // O-46's error at `D`, which inherits it beside its field, PRF-013).
    let source = "type P = { p: number };\ninterface Q extends P {\n  q: string;\n}\ninterface R extends Partial<Q> {\n  r: boolean;\n}\ninterface Cb {\n  (x: number): string;\n}\ninterface D extends Cb {\n  d: number;\n}\nfunction f(q: Q, r: R, d: D): D {\n  return d;\n}\nfunction g(q: Q): Q {\n  return q;\n}\nfunction h(r: R): R {\n  return r;\n}\n";
    let typed_ast = lowered_beside(source, &[CALLABLE_WITH_FIELDS]);
    let p_body = object(vec![("p", field(Type::Number))]);
    assert_eq!(
        interface_declaration(&typed_ast, "Q").extends,
        [alias("P", Vec::new(), p_body)]
    );
    let [Type::Alias { name, args, .. }] =
        interface_declaration(&typed_ast, "R").extends.as_slice()
    else {
        panic!("{:#?}", interface_declaration(&typed_ast, "R"));
    };
    assert_eq!(
        (name.as_str(), args.as_slice()),
        ("Partial", &[interface("Q", Vec::new())][..])
    );
    assert_eq!(
        member_types(interface_test(&typed_ast, &interface("Q", Vec::new()))),
        [("p", &Type::Number), ("q", &Type::String)]
    );
    let r = interface_test(&typed_ast, &interface("R", Vec::new()));
    assert_eq!(
        r.members
            .iter()
            .map(|(name, member)| (name.as_str(), member.optional))
            .collect::<Vec<_>>(),
        [("p", true), ("q", true), ("r", false)]
    );
    let d = interface_test(&typed_ast, &interface("D", Vec::new()));
    assert!(d.methods.is_empty(), "{d:#?}");
    let Some(Type::Function { params, ret, .. }) = &d.call else {
        panic!("{d:#?}");
    };
    assert_eq!(
        (params.as_slice(), &**ret),
        (&[Type::Number][..], &Type::String)
    );
}

#[test]
fn a_base_the_contract_does_not_hold_is_refused_at_it() {
    // A construct signature is no member of the contract's interfaces,
    // inherited (here from the global scope's `RegExpConstructor`) or own
    // (row `construct-signatures`). An inherited overload set is
    // `lowering_global_scope.rs`'s (a caller's method of two signatures).
    // (A class base lowers since INT-063, D-420: `lowering_classes.rs`.)
    let source = "interface Made extends RegExpConstructor {}\nfunction f(m: Made): void {}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            "the construct signature that the interface `Made` inherits"
        )],
        "{source}"
    );
}

#[test]
fn repeated_interfaces_merge_into_one_declaration() {
    // INT-025 (O-73): `lowering_modules` holds the edges.
    let source = "interface I {\n  a: number;\n}\ninterface I {\n  b: string;\n}\nfunction f(x: I): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(typed_ast.types.len(), 1);
    assert!(matches!(
        declaration(&typed_ast, "I"),
        TypedTypeDecl::Interface(i) if i.members.len() == 2
    ));
}

#[test]
fn an_enum_the_contract_cannot_hold_is_refused_at_its_declaration() {
    for (source, construct) in [
        (
            "enum E {\n  A = 1,\n  B = \"b\",\n}\nfunction f(e: E): void {}\n",
            "the enum `E` of number and string members",
        ),
        (
            "enum E {\n  A = \"abc\".length,\n}\nfunction f(e: E): void {}\n",
            "the enum member `E.A` computed at run time",
        ),
    ] {
        assert_eq!(refused(source), [not_lowered(construct)], "{source}");
    }
    // An enum read as a value of its own.
    let source = "enum E {\n  A,\n}\nfunction f(): number {\n  const e = E;\n  return 1;\n}\n";
    assert_eq!(refused(source), [not_lowered("the enum `E` as a value")]);
}

#[test]
fn a_declaration_whose_member_has_no_lowering_is_the_one_error_of_the_types_that_name_it() {
    let source = "interface I {\n  a: symbol;\n}\nfunction f(x: I): I {\n  return x;\n}\n";
    assert_eq!(refused(source), [not_lowered("the type `symbol`")]);
    // A member of a written `any` is row `any-ban`'s error at the keyword
    // (PRF-015), which roots the declaration's type as a refusal does.
    let source = "interface I {\n  a: any;\n}\nfunction f(x: I): I {\n  return x;\n}\n";
    assert_eq!(refused(source), [ANY_WRITTEN]);
    let source = "type F = new () => number;\nfunction f(x: F): void {}\n";
    assert_eq!(refused(source).len(), 1);
}

#[test]
fn a_number_literal_type_of_an_enum_member_is_the_member() {
    let source = "enum E {\n  A = 1,\n  B = 2,\n}\nfunction f(x: E.B): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        parameter_type(&typed_ast, "f"),
        Type::NumberEnum {
            mangled: main_name("E"),
            package: Package::user(),
            name: "E".to_string(),
            member: Some(EnumMember::new("B", LiteralF64(2.0), 2)),
        }
    );
}

// ---------------------------------------------------------------------
// The edges of each declaration
// ---------------------------------------------------------------------

#[test]
fn a_declaration_with_a_modifier_or_a_doc_comment_lowers() {
    // `export` at the top level is a script's module form (INT-025,
    // `lowering_modules`); in a block it is the pin's error (TS1184).
    lowered("export interface I {\n  a: number;\n}\n");
    lowered("export type A = number;\n");
    // A documentation comment is the declaration's `doc` (INT-118,
    // `lowering_docs`).
    let typed_ast = lowered("/** An id. */\ntype A = number;\n");
    let [TypedTypeDecl::Alias(alias)] = typed_ast.types.as_slice() else {
        panic!("{:#?}", typed_ast.types);
    };
    assert_eq!(
        alias.doc.as_ref().map(|doc| doc.summary.as_str()),
        Some("An id.")
    );
    let typed_ast = lowered("/** An id. */\nexport interface I {\n  a: number;\n}\n");
    let [TypedTypeDecl::Interface(interface)] = typed_ast.types.as_slice() else {
        panic!("{:#?}", typed_ast.types);
    };
    assert_eq!(
        interface.doc.as_ref().map(|doc| doc.summary.as_str()),
        Some("An id.")
    );
    // A `const enum` is an enum (O-66).
    let typed_ast = lowered("const enum E {\n  A = 2,\n}\nfunction f(e: E): void {}\n");
    assert!(matches!(
        declaration(&typed_ast, "E"),
        TypedTypeDecl::NumberEnum(e) if e.members.len() == 1 && e.members[0].value == 2.0
    ));
}

#[test]
fn an_interface_member_outside_the_contract_is_refused_at_it() {
    for (source, construct) in [
        (
            "interface I {\n  new (): I;\n}\nfunction f(x: I): void {}\n",
            "a `ConstructSignature`",
        ),
        (
            "interface I {\n  get a(): number;\n}\nfunction f(x: I): void {}\n",
            "a `GetAccessor`",
        ),
        (
            "interface I {\n  m(a: number): number;\n  m(a: string): string;\n}\nfunction f(x: I): void {}\n",
            "the overloads of `m` of the interface `I`",
        ),
        (
            "interface I {\n  (a: number): number;\n  (a: string): string;\n}\nfunction f(x: I): void {}\n",
            "the overloads of the call signature of the interface `I`",
        ),
        // (A `this` parameter is O-60's refusal, with its repair note:
        // INT-039, `tests/lowering_methods.rs`. A predicate of `this` is
        // the entry's with its `This` subject, D-751:
        // `tests/lowering_generic_calls.rs`.
        // A pattern's parameter lowers since INT-118:
        // `an_interfaces_destructured_parameter_is_named_as_a_functions`.)
    ] {
        assert_eq!(refused(source), [not_lowered(construct)], "{source}");
    }
}

#[test]
fn an_interfaces_destructured_parameter_is_named_as_a_functions() {
    // A pattern binds nothing in a signature: the parameter is of its
    // type, named `#pattern_p_<n>` as a function's destructured parameter
    // is, the name upstream's front end gives one, by which the engine's
    // `doc_consistency` knows it (INT-118).
    let source = "interface I {\n  m({ a }: { a: number }, [b]: number[]): number;\n  ({ c }: { c: string }): void;\n}\nfunction f({ d }: { d: number }): number {\n  return d;\n}\nfunction g(x: I): number {\n  x({ c: \"c\" });\n  return x.m({ a: 1 }, [2]) + f({ d: 3 });\n}\n";
    let typed_ast = lowered(source);
    let interface = interface_declaration(&typed_ast, "I");
    let params: Vec<Vec<(String, Type)>> = interface
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::Method { params, .. }
            | TypedInterfaceMember::CallSignature { params, .. } => params
                .iter()
                .map(|param| (param.name.name.clone(), param.ty.clone()))
                .collect(),
            other => panic!("{other:?}"),
        })
        .collect();
    let object = |name: &str, ty: Type| Type::Object {
        fields: [(name.to_string(), ObjectField::required(ty))].into(),
        index: None,
        more_indexes: Vec::new(),
    };
    assert_eq!(params.len(), 2);
    assert_eq!(params[0].len(), 2);
    assert_eq!(params[0][0].1, object("a", Type::Number));
    assert_eq!(params[0][1].1, Type::Array(Box::new(Type::Number)));
    assert_eq!(params[1][0].1, object("c", Type::String));
    for name in params.iter().flatten().map(|(name, _)| name) {
        assert!(name.starts_with("#pattern_p_"), "{name}");
    }
    let names: BTreeSet<&str> = params
        .iter()
        .flatten()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names.len(), 3);
    // A function's destructured parameter has the same form of name.
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "f")
        .unwrap();
    assert!(function.params[0].name.name.starts_with("#pattern_p_"));
}

#[test]
fn an_interfaces_method_has_its_generics_optional_and_rest_parameters_and_guard() {
    let source = "interface I {\n  pick<U extends string>(x: U, ...more: U[]): U;\n  maybe?(): void;\n  is(x: unknown): x is number;\n  'quoted name': number;\n}\nfunction f(x: I): I {\n  return x;\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_declaration(&typed_ast, "I");
    let TypedInterfaceMember::Method {
        generics, params, ..
    } = &declaration.members[0]
    else {
        panic!();
    };
    assert_eq!(generics.names, ["U"]);
    assert_eq!(generics.constraints.get("U"), Some(&Type::String));
    assert_eq!(params[0].ty, var("U"));
    assert!(params[1].rest);
    assert_eq!(params[1].ty, array_of(var("U")));
    assert!(matches!(
        &declaration.members[3],
        TypedInterfaceMember::Property { name, ty: Type::Number, .. } if name.name == "quoted name"
    ));
    assert!(declaration.property_names.contains("quoted name"));
    // The entry keeps what the declaration's members drop: an optional
    // method, and a guard.
    let test = typed_ast
        .runtime_type_tests
        .get(&interface("I", Vec::new()))
        .unwrap();
    let FieldNarrowingTest::Interface(test) = test else {
        panic!("{test:#?}");
    };
    assert!(
        test.members
            .get("maybe")
            .is_some_and(|member| member.optional)
    );
    assert!(test.methods.contains("is"));
    // A generic method is a member of the test, of its generic function
    // type (upstream's `method_value_type`, INT-049).
    assert!(
        test.members
            .get("pick")
            .is_some_and(|member| member.ty.is_generic_function()),
        "{test:#?}"
    );
}

#[test]
fn an_alias_of_an_alias_names_that_alias() {
    let source = "type A = { a: number };\ntype B = A;\nfunction f(x: B): void {}\n";
    let typed_ast = lowered(source);
    let a = alias("A", Vec::new(), object(vec![("a", field(Type::Number))]));
    assert_eq!(alias_declaration(&typed_ast, "B").ty, a);
    assert_eq!(parameter_type(&typed_ast, "f"), a);
}

#[test]
fn a_type_declared_in_a_closure_is_lifted_and_one_in_a_refused_function_is_refused_with_it() {
    // A type that a nested function, an arrow function or a function
    // expression declares is lifted as a block's is (INT-021).
    let source = "function f(): number {\n  function g(): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n  const h = (): number => {\n    type M = { m: number };\n    const m: M = { m: 2 };\n    return m.m;\n  };\n  const k = function (): number {\n    enum E {\n      A = 3,\n    }\n    return E.A;\n  };\n  return g() + h() + k();\n}\n";
    let typed_ast = lowered(source);
    let lifted: Vec<String> = typed_ast
        .types
        .iter()
        .map(|declaration| match declaration {
            TypedTypeDecl::Alias(alias) => alias.name.name.clone(),
            TypedTypeDecl::NumberEnum(declared) => declared.name.name.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    // Each under its block's key (`<Name>%<block start>`).
    let names: Vec<&str> = lifted
        .iter()
        .filter_map(|name| name.split_once('%').map(|(name, _)| name))
        .collect();
    assert_eq!(names, ["N", "M", "E"], "{lifted:?}");
    // A function the lowering refuses (a nested function of a parameter of
    // a type outside the subset) is the one error: the type it declares is
    // no second.
    let source = "function f(): number {\n  function g(x: number, s?: symbol): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n  return 1;\n}\n";
    let messages = refused(source);
    assert_eq!(messages, [not_lowered("the type `symbol | undefined`")]);
    // A type a class's method declares is lifted as a function's is
    // (INT-024); one of a class that is refused is refused with it: no
    // type of the tree.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "class C {\n  m(): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n}\nfunction f(): number {\n  return 1;\n}\n",
        FILE,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(
        names.contains(&"C") && names.iter().any(|name| name.starts_with("N%")),
        "{names:?}"
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "class C {\n  [k: string]: unknown;\n  m(): number {\n    type N = number;\n    const n: N = 1;\n    return n;\n  }\n}\nfunction f(): number {\n  return 1;\n}\n",
        FILE,
    );
    assert!(!diagnostics.is_empty());
    assert!(typed_ast.types.is_empty(), "{:#?}", typed_ast.types);
    // One that an object literal's method declares is lifted too (INT-461).
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function f(): number {\n  const o = {\n    m(): number {\n      type N = number;\n      const n: N = 1;\n      return n;\n    },\n  };\n  return 1;\n}\n",
        FILE,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert!(
        matches!(names.as_slice(), [name] if name.starts_with("N%")),
        "{names:?}"
    );
}

#[test]
fn merged_enums_are_one_enum_and_a_refused_enums_reads_are_no_error() {
    // Merged enums are one enum of every declaration's members, in the
    // source's order (INT-072, D-454).
    let source = "enum E {\n  A,\n}\nenum E {\n  B = 1,\n}\nfunction f(): number {\n  const a = E.A;\n  return E.B;\n}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::NumberEnum(e) = declaration(&typed_ast, "E") else {
        panic!("a number enum");
    };
    let members: Vec<(&str, f64)> = e
        .members
        .iter()
        .map(|member| (member.name.name.as_str(), member.value))
        .collect();
    assert_eq!(members, [("A", 0.0), ("B", 1.0)]);
    assert_eq!(typed_ast.types.len(), 1);
    // A part of number members and one of string members: row
    // `enum-forms` (O-66), at the first declaration.
    let source =
        "enum E {\n  A = 1,\n}\nenum E {\n  B = 'b',\n}\nfunction f(): number {\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered("the enum `E` of number and string members")]
    );
    let source =
        "enum E {\n  A = 'x'.length,\n}\nfunction f(): number {\n  const e = E;\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered("the enum member `E.A` computed at run time")]
    );
}

#[test]
fn an_enums_string_named_member_is_its_name() {
    // A member read by an element access of a literal key (INT-019).
    let typed_ast = lowered(
        "enum E {\n  'a-b' = 3,\n}\nfunction f(): number {\n  const x = E['a-b'];\n  return x;\n}\n",
    );
    assert!((0..typed_ast.exprs_len()).any(|index| matches!(
        &typed_ast.try_expr(submilli_front_end::ExprId(u32::try_from(index).unwrap())).unwrap().kind,
        TypedExprKind::NumberEnumMember { variant, value, .. } if variant.name == "a-b" && *value == 3.0
    )));
    let typed_ast = lowered("enum E {\n  'a-b' = 3,\n}\nfunction f(e: E): void {}\n");
    let TypedTypeDecl::NumberEnum(e) = declaration(&typed_ast, "E") else {
        panic!();
    };
    assert_eq!(e.members[0].name.name, "a-b");
}

#[test]
fn an_index_signature_of_a_refused_type_is_no_error_of_its_own() {
    let source = "interface R {\n  a: symbol;\n}\ninterface I {\n  [key: string]: R;\n}\nfunction f(x: I): void {}\n";
    assert_eq!(refused(source), [not_lowered("the type `symbol`")]);
}

#[test]
fn a_synthesized_alias_has_the_type_parameters_its_body_names() {
    // `Partial<Tree<T>>` inside `Tree<T>`: the alias synthesized for the
    // application names `T`, once, and its references pass it.
    let source = "type Tree<T> = { v: T; w: T; kids: Partial<Tree<T>>[] };\nfunction f(x: Tree<number>): void {}\n";
    let typed_ast = lowered(source);
    let synthesized = alias_declaration(&typed_ast, "Partial%u1");
    assert_eq!(synthesized.generics.names, ["T"]);
    let reference = alias_ref("Partial%u1", vec![var("T")]);
    assert_eq!(
        synthesized.ty,
        object(vec![
            ("kids", optional(array_of(reference))),
            ("v", optional(var("T"))),
            ("w", optional(var("T"))),
        ])
    );
    // At `number`, an application of its own, of no type parameter.
    let concrete = alias_declaration(&typed_ast, "Partial%u2");
    assert!(concrete.generics.is_empty());
}

#[test]
fn an_interface_member_is_named_as_the_checker_names_it() {
    let source = "interface I {\n  0: string;\n  1.50: number;\n  ['c']: boolean;\n}\nfunction f(x: I): void {}\n";
    let typed_ast = lowered(source);
    let declaration = interface_declaration(&typed_ast, "I");
    assert_eq!(
        declaration.property_names,
        BTreeSet::from(["0".to_string(), "1.5".to_string(), "c".to_string()])
    );
}

#[test]
fn an_enum_member_is_read_from_the_enums_name() {
    let source =
        "enum E {\n  A = 1,\n}\nfunction f(): number {\n  const a = (E).A;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    assert!(expressions(&typed_ast).iter().any(
        |(kind, _)| matches!(kind, TypedExprKind::NumberEnumMember { value, .. } if *value == 1.0)
    ));
    // From a value that holds the enum's object, which has no value in the
    // contract.
    let source = "enum E {\n  A = 1,\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction f(): number {\n  const a = id(E).A;\n  return 1;\n}\n";
    assert_eq!(refused(source), [not_lowered("the enum `E` as a value")]);
}

// ---------------------------------------------------------------------
// Review round 1
// ---------------------------------------------------------------------

/// Every alias of the script that `ty` refers to.
fn script_aliases(ty: &Type, into: &mut BTreeSet<String>) {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::Alias { name, package, .. } | Type::AliasRef { name, package, .. } = ty
            // `Package` compares equal to any other: its name is compared.
            && package.0 == mangle::USER_PACKAGE
        {
            into.insert(name.clone());
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
}

#[test]
fn an_alias_synthesized_while_the_runtime_tests_are_built_is_declared() {
    // The tests of `Box<string>` and `Box<number>` read `Tree<string[]>`
    // and `Tree<number[]>` from the instances, which no expression has:
    // their applications of `Partial` are met inside themselves only
    // there.
    let source = "interface Box<T> {\n  readonly length: number;\n  v: Tree<T[]>;\n}\ntype Tree<T> = { x: T; kids: Partial<Tree<T>>[] } | null;\nfunction id<U>(x: U): U {\n  return x;\n}\nfunction main(): number {\n  const b = id<Box<string> | string>(\"abc\");\n  const c = id<Box<number> | null>(null);\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let declared: BTreeSet<String> = typed_ast
        .types
        .iter()
        .map(|declaration| declaration_name(declaration).to_string())
        .collect();
    let mut named = BTreeSet::new();
    for (key, test) in &typed_ast.runtime_type_tests {
        script_aliases(key, &mut named);
        if let FieldNarrowingTest::Interface(test) = test {
            for member in test.members.values() {
                script_aliases(&member.ty, &mut named);
            }
        }
    }
    assert!(
        named.iter().any(|name| name.starts_with("Partial%u")),
        "{named:?}"
    );
    assert!(named.is_subset(&declared), "{named:?} {declared:?}");
}

#[test]
fn a_lifted_parameter_that_the_declarations_own_shadows_has_a_name_of_its_own() {
    let source = "function f<T>(x: T): number {\n  type B<T> = (y: T) => T;\n  interface I<T> {\n    (y: T): T;\n  }\n  let b: B<string> | null = null;\n  let i: I<number> | null = null;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let start = source.find("{\n  type").unwrap();
    let alias = alias_declaration(&typed_ast, &format!("B%{start}%1"));
    assert_eq!(alias.generics.names, ["T%0", "T"]);
    assert_eq!(
        alias.ty,
        Type::Function {
            generics: GenericParameters::default(),
            params: vec![var("T")],
            optional: 0,
            ret: Box::new(var("T")),
            predicate: None,
            has_rest: false,
        }
    );
    let interface = interface_declaration(&typed_ast, &format!("I%{start}%1"));
    assert_eq!(interface.generics.names, ["T%0", "T"]);
}

#[test]
fn which_declarations_are_refused_does_not_depend_on_their_order() {
    let a = "interface A {\n  b: B;\n}\n";
    let b = "interface B {\n  new (): number;\n}\n";
    // A use of `A` whose initializer is no construct of the subset: its
    // statement stops at `A`'s type, refused with `B`, in either order.
    let uses = "function f(x: A): number {\n  const a: A = 1 as unknown as A;\n  return 1;\n}\n";
    let first = refused(&format!("{a}{b}{uses}"));
    let second = refused(&format!("{b}{a}{uses}"));
    assert_eq!(first, second);
    assert_eq!(first, [not_lowered("a `ConstructSignature`")]);
}

#[test]
fn many_enums_each_read_once_lower_in_linear_time() {
    // Each read looks its enum and its member up, in the lowering and in
    // the validator: no scan of the tree's declarations.
    let count = 12_000;
    let mut source = String::new();
    for i in 0..count {
        writeln!(source, "enum E{i} {{\n  A = {i},\n}}").unwrap();
    }
    source.push_str("function f(): number {\n");
    for i in 0..count {
        writeln!(source, "  const v{i} = E{i}.A;").unwrap();
    }
    source.push_str("  return 1;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert_eq!(typed_ast.types.len(), count);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

/// The synthesized aliases of `typed_ast` whose key starts with `shown`,
/// with their type parameters and bodies.
fn synthesized_aliases<'t>(typed_ast: &'t TypedAst, shown: &str) -> Vec<&'t TypedTypeAliasDecl> {
    typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Alias(alias) if alias.name.name.starts_with(&format!("{shown}%u")) => {
                Some(alias)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_lifted_alias_is_the_type_it_names_at_its_instantiation() {
    // An alias of a generic function's block that names the function's
    // type parameter: the checker keeps no argument for the parameter in
    // the alias's applications, so a type of it is the type it names at
    // its instantiation, unlabelled, inside the function and outside it,
    // whichever function is lowered first; its recursion refers to an
    // alias synthesized for each instantiation, of the type parameters
    // its body names.
    let source = "function id<U>(x: U): U {\n  return x;\n}\nfunction g(): string {\n  const r = f(true);\n  const s = h(1);\n  return String(id(r));\n}\nfunction f<T extends boolean>(x: T) {\n  type A = T | string;\n  const a: A = id<A>(x);\n  return a;\n}\nfunction h<T>(x: T) {\n  type Chain = { v: T; next: Chain | null };\n  const c: Chain | null = id<Chain | null>(null);\n  return c;\n}\n";
    let typed_ast = lowered(source);
    let types: Vec<Type> = expressions(&typed_ast)
        .into_iter()
        .map(|(_, ty)| ty)
        .collect();
    // `A` at `true`, in `g`; at `T`, in `f`.
    assert!(
        types.contains(&Type::union(vec![Type::BooleanLiteral(true), Type::String])),
        "{types:#?}"
    );
    assert!(
        types.contains(&Type::union(vec![var("T"), Type::String])),
        "{types:#?}"
    );
    // No type of the tree is a label of `A`.
    let mut named = BTreeSet::new();
    for ty in &types {
        script_aliases(ty, &mut named);
    }
    assert!(
        named.iter().all(|name| !name.starts_with("A%")),
        "{named:?}"
    );
    // `Chain` at `T` and at `number`, each recursive through its alias.
    let chains = synthesized_aliases(&typed_ast, "Chain");
    let body_of = |reference: Type, v: Type| {
        object(vec![
            ("next", field(Type::union(vec![Type::Null, reference]))),
            ("v", field(v)),
        ])
    };
    assert!(
        chains.iter().any(|alias| alias.generics.names == ["T"]
            && alias.ty == body_of(alias_ref(&alias.name.name, vec![var("T")]), var("T"))),
        "{chains:#?}"
    );
    assert!(
        chains.iter().any(|alias| alias.generics.is_empty()
            && alias.ty == body_of(alias_ref(&alias.name.name, Vec::new()), Type::Number)),
        "{chains:#?}"
    );
    // Its declaration is the type at the function's parameters.
    let start = source.find("{\n  type Chain").unwrap();
    let declaration = alias_declaration(&typed_ast, &format!("Chain%{start}%1"));
    assert_eq!(declaration.generics.names, ["T"]);
    let start = source.find("{\n  type A").unwrap();
    let a = alias_declaration(&typed_ast, &format!("A%{start}%1"));
    assert_eq!(a.ty, Type::union(vec![var("T"), Type::String]));
    // The bound of a lifted parameter is the function's.
    assert_eq!(a.generics.constraints.get("T"), Some(&Type::Boolean));
}

#[test]
fn a_type_declared_in_a_loop_is_lifted_too() {
    let source = "function f(n: number): number {\n  while (n > 0) {\n    enum E {\n      A = 1,\n    }\n    n = n - E.A;\n  }\n  return n;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(typed_ast.types.len(), 1);
    assert!(declaration_name(&typed_ast.types[0]).starts_with("E%"));
}

#[test]
fn a_renamed_lifted_parameter_is_written_by_its_name_where_the_declaration_names_it() {
    // `I`'s own `T` shadows `run`'s, which `I` names through `A` and `J`:
    // there it is `T%0`, the name `I` gives it.
    let source = "function run<T>(x: T): number {\n  type A = { v: T } | null;\n  interface J {\n    v: T;\n  }\n  interface I<T> {\n    a: A;\n    j: J;\n    t: T;\n  }\n  let i: I<string> | null = null;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let start = source.find("{\n  type A").unwrap();
    let declaration = interface_declaration(&typed_ast, &format!("I%{start}%1"));
    assert_eq!(declaration.generics.names, ["T%0", "T"]);
    let tys: Vec<&Type> = declaration
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::Property { ty, .. } => ty,
            _ => panic!("{member:#?}"),
        })
        .collect();
    assert_eq!(
        tys,
        [
            &Type::union(vec![Type::Null, object(vec![("v", field(var("T%0")))])]),
            &interface(&format!("J%{start}%1"), vec![var("T%0")]),
            &var("T"),
        ]
    );
}

#[test]
fn an_alias_named_with_null_inside_its_own_union_refers_to_itself() {
    // `A | null` and an optional member's `undefined` are unions the
    // checker flattens without the alias: inside `A`'s body they are the
    // alias and the rest.
    for (source, key, body) in [
        (
            "type A = { b: A | null } | string;\nfunction f(x: A): void {}\n",
            "A",
            Type::union(vec![
                Type::String,
                object(vec![(
                    "b",
                    field(Type::union(vec![Type::Null, alias_ref("A", Vec::new())])),
                )]),
            ]),
        ),
        (
            "type Opt = { kids?: Opt } | string;\nfunction f(x: Opt): void {}\n",
            "Opt",
            Type::union(vec![
                Type::String,
                object(vec![("kids", optional(alias_ref("Opt", Vec::new())))]),
            ]),
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(alias_declaration(&typed_ast, key).ty, body, "{source}");
    }
    // Outside its body, `A | null` is the union the source writes, whose
    // alias is in the contract's canonical union flattened into its
    // members; inside them, `A` is the reference to its declaration.
    let typed_ast =
        lowered("type A = { b: A | null } | string;\nfunction g(x: A | null): void {}\n");
    assert_eq!(
        parameter_type(&typed_ast, "g"),
        Type::union(vec![
            Type::String,
            Type::Null,
            object(vec![(
                "b",
                field(Type::union(vec![Type::Null, alias_ref("A", Vec::new())])),
            )]),
        ])
    );
    // Two aliases that name each other so.
    let source = "type A2 = { b: B2 | null } | string;\ntype B2 = { a: A2 | null } | number;\nfunction f(x: A2, y: B2): void {}\n";
    lowered(source);
}

#[test]
fn an_alias_that_names_a_refused_alias_is_no_error_of_its_own() {
    let source = "type F = new () => number;\ntype G = F[];\nfunction f(x: G, y: F): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(text_at(source, diagnostics[0].span), "new () => number");
}

#[test]
fn an_enum_member_read_from_a_value_of_the_enums_type_is_refused() {
    // `x` holds an object of the enum's members, which the contract has no
    // form of: the enum as a value (row `enum-forms`, EXT-001).
    let source = "enum E {\n  A = 1,\n}\nfunction f(x: typeof E): number {\n  return x.A;\n}\n";
    assert_eq!(refused(source), [not_lowered("the enum `E` as a value")]);
}

#[test]
fn a_member_named_at_call_is_a_member_apart_from_the_call_signature() {
    // Since SUB-1524 the contract keeps an interface's call signature
    // apart from its methods (`call`), so a member of any name is a member
    // (I-125): `"@call"` beside a call signature, each called as itself.
    let source = "interface I {\n  (): string;\n  \"@call\"(): number;\n  \"new\"(): boolean;\n}\nfunction f(x: I): boolean {\n  x();\n  return x.new();\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_declaration(&typed_ast, "I");
    let members: Vec<&str> = declaration
        .members
        .iter()
        .map(|member| match member {
            TypedInterfaceMember::CallSignature { .. } => "call",
            TypedInterfaceMember::Method { name, .. } => name.name.as_str(),
            _ => panic!("{member:#?}"),
        })
        .collect();
    assert_eq!(members, ["call", "@call", "new"]);
    let test = interface_test(&typed_ast, &interface("I", Vec::new()));
    assert_eq!(
        test.methods.iter().map(String::as_str).collect::<Vec<_>>(),
        ["@call", "new"]
    );
    assert!(
        matches!(&test.call, Some(Type::Function { ret, .. }) if **ret == Type::String),
        "{test:#?}"
    );
    let calls: Vec<(MemberKeyOwned, Type)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(kind, ty)| match kind {
            TypedExprKind::MethodCall { member, .. } => Some((owned_key(&member), ty)),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            (MemberKeyOwned::Call, Type::String),
            (MemberKeyOwned::Named("new".to_string()), Type::Boolean),
        ]
    );
    // A property of the name too.
    let source = "interface P {\n  \"@call\": number;\n}\nfunction f(x: P): P {\n  return x;\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_declaration(&typed_ast, "P");
    assert!(
        matches!(declaration.members.as_slice(), [TypedInterfaceMember::Property { name, .. }] if name.name == "@call"),
        "{declaration:#?}"
    );
}

/// A call's member without its span.
#[derive(Debug, PartialEq)]
enum MemberKeyOwned {
    Named(String),
    Call,
    Construct,
}

fn owned_key(member: &Member) -> MemberKeyOwned {
    match member.key() {
        MemberKey::Named(name) => MemberKeyOwned::Named(name.to_string()),
        MemberKey::Call => MemberKeyOwned::Call,
        MemberKey::Construct => MemberKeyOwned::Construct,
    }
}

#[test]
fn a_lifted_generic_alias_at_growing_arguments_ends_at_the_type_depth() {
    // The checker keeps no argument for `T` in `G<U[]>`, and every level
    // is a new instantiation: the walk ends at the contract's type depth,
    // where TypeScript accepts the program (I-121's rest, INT-586).
    let source = "function id<U>(x: U): U {\n  return x;\n}\nfunction make<T>(x: T) {\n  type G<U> = { v: T; u: U; n: G<U[]> | null };\n  const g: G<number> | null = id<G<number> | null>(null);\n  return g;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

// ---------------------------------------------------------------------
// Review round 3
// ---------------------------------------------------------------------

#[test]
fn an_application_met_again_in_its_own_labels_arguments_is_its_synthesized_alias() {
    // `Partial<A>` is met again only in the arguments of `Pick`'s label
    // inside its body: its alias is declared, and the label refers to it.
    let source = "type A = { k: number; m: Pick<Partial<A>, \"k\"> };\nfunction f(x: A, y: A | null): void {}\n";
    let typed_ast = lowered(source);
    let mut named = BTreeSet::new();
    for function in &typed_ast.functions {
        for param in &function.params {
            script_aliases(&param.ty, &mut named);
        }
    }
    let declared: BTreeSet<String> = typed_ast
        .types
        .iter()
        .map(|declaration| declaration_name(declaration).to_string())
        .collect();
    assert!(named.is_subset(&declared), "{named:?} {declared:?}");
}

#[test]
fn a_lifted_parameter_that_a_method_shadows_has_a_name_of_its_own() {
    let source = "function f<T>(v: T): number {\n  interface I {\n    v: T;\n    m<T>(x: I, y: T): T;\n  }\n  let i: I | null = null;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let start = source.find("{\n  interface").unwrap();
    let key = format!("I%{start}%1");
    let declaration = interface_declaration(&typed_ast, &key);
    assert_eq!(declaration.generics.names, ["T%0"]);
    let [
        TypedInterfaceMember::Property { ty: v, .. },
        TypedInterfaceMember::Method {
            generics, params, ..
        },
    ] = declaration.members.as_slice()
    else {
        panic!("{:#?}", declaration.members);
    };
    assert_eq!(v, &var("T%0"));
    assert_eq!(generics.names, ["T"]);
    assert_eq!(params[0].ty, interface(&key, vec![var("T%0")]));
    assert_eq!(params[1].ty, var("T"));
}

#[test]
fn an_enum_that_code_before_it_may_read_through_a_function_is_refused_there() {
    // TypeScript's enum is a `var` its declaration initializes: `g()`
    // reads `E.A` before that, and throws; so does `g` through `h`.
    for (source, function) in [
        (
            "function g(): number {\n  return E.A;\n}\nconst x = g();\nenum E {\n  A = 1,\n}\nfunction main(): number {\n  return x;\n}\n",
            "g",
        ),
        (
            "function g(): number {\n  return E.A;\n}\nfunction h(): number {\n  return g();\n}\nconst x = h();\nenum E {\n  A = 1,\n}\n",
            "g",
        ),
    ] {
        assert_eq!(
            refused(source),
            [not_lowered(&format!(
                "the enum member `E.A` read in `{function}` before the enum is declared"
            ))],
            "{source}"
        );
    }
    // A function nothing before the enum names, a `const enum` (TypeScript
    // inlines its members), and a read at the top level after it.
    for source in [
        "console.log(\"start\");\nenum E {\n  A = 1,\n}\nfunction main(): number {\n  return E.A;\n}\n",
        "const n = Math.max(1, 2);\nenum Color {\n  Red = 1,\n}\nfunction main(): number {\n  return Color.Red + n;\n}\n",
        "const n = 1;\nenum E {\n  A = 1,\n}\nfunction g(): number {\n  return E.A;\n}\nconst x = g();\n",
        "function g(): number {\n  return E.A;\n}\nconst x = g();\nconst enum E {\n  A = 1,\n}\n",
        "const y = Math.max(1, 2);\nenum E {\n  A = 1,\n}\nconst x = E.A;\n",
        // Named only inside a type, where nothing runs.
        "function f(): number {\n  return E.A;\n}\nlet k: ReturnType<typeof f> = 3;\nenum E {\n  A = 1,\n}\nfunction main(): number {\n  return f() + k;\n}\n",
    ] {
        lowered(source);
    }
    // The note names the statement that runs the function, and the fix.
    let source =
        "function g(): number {\n  return E.A;\n}\nconst x = g();\nenum E {\n  A = 1,\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{diagnostics:#?}");
    };
    assert_eq!(
        diagnostic.notes[0].1,
        "`const x = g();` runs `g` before `E` is declared, where TypeScript's enum is still `undefined`; declare `E` before that statement, or make it a `const enum`"
    );
}

#[test]
fn a_declarations_own_error_is_reported_whichever_of_a_component_comes_first() {
    // `X` and `Y` name each other; each has an error of its own.
    let x = "interface X {\n  y: Y | null;\n  bad: new () => string;\n}\n";
    let y = "interface Y {\n  x: X | null;\n  new (): number;\n}\n";
    let main = "function main(): number {\n  return 1;\n}\n";
    let first = refused(&format!("{x}{y}{main}"));
    let mut second = refused(&format!("{y}{x}{main}"));
    let mut sorted = first.clone();
    sorted.sort();
    second.sort();
    assert_eq!(sorted, second);
    assert_eq!(first.len(), 2, "{first:#?}");
}

#[test]
fn which_errors_a_refused_alias_gives_does_not_depend_on_the_order() {
    let named = "interface I {\n  l: L;\n  v: number;\n}\n";
    let alias = "type G = L[];\n";
    let refused_alias = "type L = { c: new () => number };\n";
    for others in [named, alias] {
        let first = refused(&format!("{others}{refused_alias}"));
        let second = refused(&format!("{refused_alias}{others}"));
        assert_eq!(first, second, "{others}");
        assert_eq!(first.len(), 1, "{first:#?}");
    }
}

#[test]
fn many_types_of_a_block_after_long_trivia_lower_in_linear_time() {
    let mut source = String::from("function f(): number /*");
    source.push_str(&"x".repeat(1_000_000));
    source.push_str("*/ {\n");
    for i in 0..5_000 {
        writeln!(source, "  type T{i} = number;").unwrap();
    }
    source.push_str("  return 1;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert_eq!(typed_ast.types.len(), 5_000);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_generic_synthesized_alias_is_passed_its_parameters_in_a_labels_arguments() {
    let source =
        "type A<T> = { k: T; m: Pick<Partial<A<T>>, \"k\"> };\nfunction f(x: A<number>): void {}\n";
    let typed_ast = lowered(source);
    // Every reference to a synthesized alias passes one argument per type
    // parameter of the alias.
    let synthesized: std::collections::BTreeMap<&str, usize> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Alias(alias) if alias.name.name.contains("%u") => {
                Some((alias.name.name.as_str(), alias.generics.len()))
            }
            _ => None,
        })
        .collect();
    assert!(!synthesized.is_empty());
    let mut pending: Vec<&Type> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Alias(alias) => Some(&alias.ty),
            _ => None,
        })
        .collect();
    pending.extend(
        typed_ast
            .functions
            .iter()
            .map(|function| &function.params[0].ty),
    );
    let mut checked = 0;
    while let Some(ty) = pending.pop() {
        if let Type::AliasRef { name, args, .. } = ty
            && let Some(count) = synthesized.get(name.as_str())
        {
            assert_eq!(args.len(), *count, "{name}");
            checked += 1;
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    assert!(checked > 0);
}

#[test]
fn declarations_that_name_each_other_and_are_refused_give_one_error() {
    // `I` and `J` name each other, so `I` is built first, at `J`'s stub;
    // `J` is refused, and so is `I` after it. A use of `J` is no error of
    // its own.
    let source = "interface I {\n  j: J | null;\n}\ninterface J {\n  i: I;\n  a: number;\n  new (): number;\n}\nfunction f(x: J): number {\n  return x.a;\n}\nfunction g(y: I): number {\n  return 1;\n}\n";
    assert_eq!(refused(source), [not_lowered("a `ConstructSignature`")]);
}

#[test]
fn a_declaration_that_extends_a_refused_one_is_refused_with_it() {
    // The four name each other: `AnySchema` is built, at its base's stub,
    // before its base `AnySchemaType` is refused for its bound's
    // `symbol`; so `AnySchema` is refused after it, for the base it names,
    // with no error of its own, and the tree, which comes back with the
    // refusal (INT-026), declares no interface that names a refused one.
    // A bound of a written `any` is so too, its errors row `any-ban`'s at
    // each keyword (PRF-015), which root the bound's type as the refusal
    // does.
    let symbols = not_lowered("the type `AbstractSchema<symbol | object, symbol>`");
    for (arguments, expected) in [
        ("object | symbol, symbol", vec![symbols.as_str()]),
        ("any, any", vec![ANY_WRITTEN, ANY_WRITTEN]),
    ] {
        let source = format!(
            "interface AbstractSchema<S, V> {{\n  m2<T>(v: T): SchemaType<S, T>;\n}}\ntype SchemaType<S, V> = S extends object ? AnySchema<V> : never;\ninterface AnySchema<V> extends AnySchemaType<AnySchema<undefined>, V> {{}}\ninterface AnySchemaType<S extends AbstractSchema<{arguments}>, V> extends AbstractSchema<S, V> {{}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            expected,
            "{source}"
        );
        assert_eq!(typed_ast.types, [], "{source}");
        assert_eq!(typed_ast.functions.len(), 1, "{source}");
    }
}

// ---------------------------------------------------------------------
// Review round 4
// ---------------------------------------------------------------------

/// Whether every reference to a synthesized alias in `typed_ast`'s types
/// passes one argument per type parameter of the alias, and each
/// synthesized alias's body names only its own type parameters.
fn synthesized_aliases_are_settled(typed_ast: &TypedAst) {
    let synthesized: std::collections::BTreeMap<&str, &TypedTypeAliasDecl> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Alias(alias) if alias.name.name.contains("%u") => {
                Some((alias.name.name.as_str(), alias))
            }
            _ => None,
        })
        .collect();
    let mut pending: Vec<&Type> = synthesized.values().map(|alias| &alias.ty).collect();
    for id in typed_ast.expr_ids().unwrap() {
        pending.push(&typed_ast.try_expr(id).unwrap().ty);
    }
    while let Some(ty) = pending.pop() {
        if let Type::AliasRef { name, args, .. } = ty
            && let Some(alias) = synthesized.get(name.as_str())
        {
            assert_eq!(args.len(), alias.generics.len(), "{name}: {ty:?}");
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    for alias in synthesized.values() {
        let mut names = Vec::new();
        let mut pending = vec![&alias.ty];
        while let Some(ty) = pending.pop() {
            if let Type::TypeVar(name) = ty {
                names.push(name.clone());
            }
            submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
        }
        assert!(
            names.iter().all(|name| alias.generics.names.contains(name)),
            "{}: {names:?} {:?}",
            alias.name.name,
            alias.generics.names
        );
    }
}

#[test]
fn a_synthesized_alias_completed_inside_anothers_application_is_settled_with_it() {
    for source in [
        // `Readonly<B<T>>` is complete inside `Partial<B<T>>`'s application,
        // which is not yet.
        "function id<U>(x: U): U {\n  return x;\n}\ninterface B<T> {\n  v: T;\n  m(a: Readonly<B<T>>): Partial<B<T>>;\n}\nfunction main(): number {\n  const b = id<B<number> | null>(null);\n  return 0;\n}\n",
        // `Partial<Q<X>>` names `X` only through `Partial<P<X>>`, which is
        // not yet complete where it is.
        "function id<U>(x: U): U {\n  return x;\n}\ntype P<X> = { i: Partial<Q<X>> | null; t: X };\ntype Q<X> = { k: Partial<Q<X>> | null; m: (z: number) => Partial<P<X>> };\nfunction g<X>(p: Partial<P<X>> | null): number {\n  const q = id<Partial<P<X>> | null>(p);\n  return 1;\n}\n",
    ] {
        let typed_ast = lowered(source);
        synthesized_aliases_are_settled(&typed_ast);
    }
}

// ---------------------------------------------------------------------
// Review round 5
// ---------------------------------------------------------------------

#[test]
fn an_enum_member_of_negative_zero_is_zero() {
    // TypeScript writes the member as `0` (`constantExpression` of its
    // emit: `-0 < 0` is false).
    let source = "enum F {\n  Z = -0,\n  N = -1,\n}\nfunction f(): number {\n  const z = F.Z;\n  return 1;\n}\n";
    let typed_ast = lowered(source);
    let TypedTypeDecl::NumberEnum(f) = declaration(&typed_ast, "F") else {
        panic!();
    };
    assert!(f.members[0].value == 0.0 && f.members[0].value.is_sign_positive());
    assert!(expressions(&typed_ast).iter().any(|(kind, _)| matches!(
        kind,
        TypedExprKind::NumberEnumMember { value, .. } if *value == 0.0 && value.is_sign_positive()
    )));
}

#[test]
fn an_enum_that_is_the_body_of_a_statement_is_refused() {
    // Its object is initialized only where the body runs.
    for source in [
        "const x = Math.max(1, 2);\nif (x > 5) enum E { A = 1 }\nfunction main(): number {\n  return E.A;\n}\n",
        "function g(c: boolean): number {\n  if (c) enum E { A = 1 }\n  return 1;\n}\n",
    ] {
        assert_eq!(
            refused(source),
            [not_lowered(
                "the enum `E` declared as the body of a statement"
            )],
            "{source}"
        );
    }
}

#[test]
fn an_overloaded_function_named_before_an_enum_is_its_implementation() {
    // The checker's value declaration of an overloaded function is its
    // first signature, which has no body: the implementation's is read.
    let source = "function f(): number;\nfunction f(x?: number): number {\n  return 1;\n}\nf();\nfunction main(): number {\n  return f();\n}\n";
    // The base's refusal of an overload's signature (row `overloads`), and
    // no internal failure (the implementation's optional parameter lowers
    // since INT-037).
    assert_eq!(
        refused(source),
        ["this compiler cannot lower a `FunctionDeclaration` to the runtime's typed AST yet"]
    );
    // The implementation is the function a statement before an enum
    // runs: its read of the enum, and that of a function it names.
    let signature =
        "this compiler cannot lower a `FunctionDeclaration` to the runtime's typed AST yet";
    for (body, reader) in [
        ("  return E.A;\n}\n", "f"),
        (
            "  return g();\n}\nfunction g(): number {\n  return E.A;\n}\n",
            "g",
        ),
    ] {
        let source = format!(
            "function f(): number;\nfunction f(): number {{\n{body}f();\nenum E {{ A = 1 }}\nfunction main(): number {{\n  return f();\n}}\n"
        );
        assert_eq!(
            refused(&source),
            [
                signature.to_string(),
                not_lowered(&format!(
                    "the enum member `E.A` read in `{reader}` before the enum is declared"
                )),
            ],
            "{source}"
        );
    }
}

#[test]
fn an_alias_applied_where_its_union_was_made_elsewhere_names_no_parameter_of_there() {
    // The checker interns a union by its members, so an application that
    // differs from another only at a parameter the body does not name is
    // the other's type, with the other's arguments: there the argument is
    // `unknown`, which changes nothing of the type.
    for source in [
        "function id<U>(x: U): U {\n  return x;\n}\ntype A<T, X> = { k: A<X, number> } | null;\nfunction main(): number {\n  id<A<string, boolean>>(null);\n  return 0;\n}\n",
        "function id<U>(x: U): U {\n  return x;\n}\ntype L<X, Y> = { k: X } | null;\ntype M<X> = { m: L<number, X> };\nfunction main(): number {\n  id<M<string> | null>(null);\n  return 0;\n}\nfunction f(a: M<string>): void {}\n",
        "type A<X, Y> = { k: Partial<A<Y, string>> } | null;\ntype C = A<number, null>;\nfunction f(c: C): void {}\n",
    ] {
        let typed_ast = lowered(source);
        // No type of a function without type parameters names one.
        for function in &typed_ast.functions {
            if !function.generics.is_empty() {
                continue;
            }
            for param in &function.params {
                let mut pending = vec![&param.ty];
                while let Some(ty) = pending.pop() {
                    assert!(!matches!(ty, Type::TypeVar(_)), "{source}\n{:?}", param.ty);
                    submilli_front_end::type_size::for_each_child(ty, |child| {
                        pending.push(child);
                    });
                }
            }
        }
    }
}

#[test]
fn an_alias_on_a_cycle_whose_body_has_no_lowering_is_the_one_error() {
    let source = "interface C {\n  r: D | null;\n  q: number;\n}\ntype D = { f0: Bad } | number;\ntype Bad = { c: new () => number } | C;\nfunction main(): number {\n  return 1;\n}\n";
    let messages = refused(source);
    assert_eq!(messages.len(), 1, "{messages:#?}");
}

#[test]
fn a_failure_of_an_alias_applied_inside_its_component_is_the_ones_error() {
    // The failure of `C`'s application (a constructor's type as its
    // argument) is met while `I` is built inside `C`'s component, and is
    // `I`'s, at the application, in either order. Before, with `I`
    // first, `I` left the failure to `C` as `C`'s own, and `C`, built
    // with no error, reported nothing: an internal failure.
    let interface = "interface I {\n  p: C<new () => number>;\n}\n";
    let alias = "type C<T> = { k: T; i: I } | null;\n";
    let expected = vec![not_lowered("the type `C<new () => number>`")];
    assert_eq!(refused(&format!("{interface}{alias}")), expected);
    assert_eq!(refused(&format!("{alias}{interface}")), expected);
    // The same in a function's block, where the declarations lift its
    // type parameters' places.
    let block = "function g(): number {\n  interface A<X, Y> {\n    p: { f?: C<{ f: X }, A<string, null>> };\n    m: new () => null;\n  }\n  type C<T, X> = { k: Readonly<A<Partial<X>, { f: T }>> } | null;\n  return 0;\n}\n";
    let messages = refused(block);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        !messages.iter().any(|message| message.contains("internal")),
        "{messages:#?}"
    );
}

// ---------------------------------------------------------------------
// The audit by kind before review round 6
// ---------------------------------------------------------------------

#[test]
fn a_member_that_shares_its_value_with_another_is_read_by_its_own_name() {
    // The checker interns an enum's literal type by its value, so `E.B`
    // has the type whose symbol is `A` (one type in TypeScript too); the
    // read is of `B`, with its value.
    let source = "enum E {\n  A = 1,\n  B = 1,\n}\nfunction main(): number {\n  const b: E.B = E.B;\n  return b;\n}\n";
    let typed_ast = lowered(source);
    let read = expressions(&typed_ast)
        .into_iter()
        .find(|(kind, _)| matches!(kind, TypedExprKind::NumberEnumMember { .. }))
        .unwrap();
    let TypedExprKind::NumberEnumMember {
        enum_mangled,
        variant,
        value,
    } = &read.0
    else {
        unreachable!();
    };
    assert_eq!(
        (enum_mangled, variant.name.as_str(), *value),
        (&main_name("E"), "B", 1.0)
    );
    assert!(
        matches!(&read.1, Type::NumberEnum { mangled, .. } if *mangled == main_name("E")),
        "{:#?}",
        read.1
    );
}

#[test]
fn a_union_written_first_through_another_functions_alias_names_no_alias_elsewhere() {
    // The checker interns a union by its members, so `M`'s union is the
    // one `f` wrote through its block's `L`, whose origin names `L`.
    let source = "function f(): number {\n  type L = number | string;\n  let x: L | null = null;\n  return 0;\n}\nfunction main(): number {\n  type M = { y: number | string | null };\n  let m: M | null = null;\n  return f();\n}\n";
    let typed_ast = lowered(source);
    let m = typed_ast
        .types
        .iter()
        .find(|declaration| declaration_name(declaration).starts_with("M%"))
        .unwrap();
    let TypedTypeDecl::Alias(TypedTypeAliasDecl {
        ty: Type::Object { fields, .. },
        ..
    }) = m
    else {
        panic!("{m:#?}");
    };
    assert_eq!(
        fields["y"].ty,
        Type::Union(vec![Type::Number, Type::String, Type::Null])
    );
}

// ---------------------------------------------------------------------
// The blame of a failure within a component (mutation batch 11)
// ---------------------------------------------------------------------

/// A constructor's type, which no type argument of the contract is (row
/// `class-values`; a generic function type was one before INT-049).
const UNLOWERED: &str = "new () => number";

#[test]
fn aliases_that_fail_at_each_others_application_give_one_error() {
    // Each is refused while the other is not built, and each leaves the
    // failure to the other; the first, built again without leaving it,
    // reports it (and the second's is then the first's).
    let source = format!(
        "type A<T> = {{ k: T; b: B<{UNLOWERED}> }} | null;\ntype B<T> = {{ k: T; a: A<{UNLOWERED}> }} | null;\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    assert_eq!(refused(&source), [not_lowered("the type `A<T>`")]);
}

#[test]
fn a_failure_left_along_a_chain_of_aliases_is_the_last_ones_error() {
    // `X` leaves its failure to `Y`, `Y` to `Z`, and `Z` has its own: the
    // one error, however far down the chain the error is.
    let source = format!(
        "type X = {{ y: Y<{UNLOWERED}> }} | null;\ntype Y<T> = {{ k: T; z: Z<{UNLOWERED}> }} | null;\ntype Z<T> = {{ k: T; bad: new () => number; x: X }} | null;\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    assert_eq!(refused(&source), [not_lowered("the type `Z<T>`")]);
}

#[test]
fn a_failure_at_a_built_aliases_application_in_a_function_is_its_own_error() {
    // After the declarations are built, a failure at an alias's
    // application is the place's own: nothing is left to the alias.
    let expected = [not_lowered(&format!("the type `C<{UNLOWERED}>`"))];
    let alias = "type C<T> = { k: T } | null;\n";
    for function in [
        format!(
            "function id<U>(x: U): U {{\n  return x;\n}}\nfunction main(): number {{\n  id<C<{UNLOWERED}>>(null);\n  return 0;\n}}\n"
        ),
        format!(
            "function f(c: C<{UNLOWERED}>): number {{\n  return 0;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        ),
    ] {
        let source = format!("{alias}{function}");
        assert_eq!(refused(&source), expected, "{source}");
    }
}

#[test]
fn a_failure_left_to_an_alias_is_its_error_where_it_is_met_again() {
    // `B` is refused at its own body; a later place in the component
    // that meets the same failure (`B[]`, `L0B` in a method's return) is
    // no error of its own, whether the type was lowered there first or
    // its reason is asked again (`outside`).
    let top = "interface A<X, Y> {\n  p: B[];\n  m: new () => A<number, B>;\n}\ntype B = { k: Partial<A<B, { f0: null }>> };\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(refused(top), [not_lowered("the type `B`")]);
    let block = "function g0<T, V>(): number {\n  interface L0A<T, X> {\n    p: L0B;\n    m: new () => L0A<{ f0?: number }, { f0?: V }>;\n  }\n  type L0B = { k: L0C<Readonly<L0A<null, null>>, number> };\n  interface L0C<T, X> {\n    p: Partial<L0C<V, string>>;\n  }\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(refused(block), [not_lowered("the type `L0B`")]);
}

// ---------------------------------------------------------------------
// Review round 6
// ---------------------------------------------------------------------

#[test]
fn an_argument_at_a_parameter_the_body_does_not_name_is_not_lowered() {
    // `symbol` has no lowering, but `C`'s body names no `V0`: the label
    // and the back-edge write no argument there, so neither the order of
    // the declarations nor the argument decides whether they lower.
    for source in [
        "type C<V0> = { v: B };\ntype B = { v: C<symbol> };\nfunction main(): number {\n  return 1;\n}\n",
        "type B = { v: C<symbol> };\ntype C<V0> = { v: B };\nfunction main(): number {\n  return 1;\n}\n",
        "type C<V0> = { v: C<symbol> | null; n: number };\nfunction main(): number {\n  return 1;\n}\n",
    ] {
        let typed_ast = lowered(source);
        let TypedTypeDecl::Alias(c) = declaration(&typed_ast, "C") else {
            panic!();
        };
        // `C`'s back-edge (the third) writes `unknown` at `V0`.
        let written = format!("{:?}", c.ty);
        assert!(
            !written.contains("AliasRef") || written.contains("args: [Unknown]"),
            "{written}"
        );
    }
}

#[test]
fn a_label_argument_at_a_parameter_the_body_does_not_name_is_its_bound() {
    // TypeScript would reject `R<unknown, number>` (TS2344): the bound
    // is written, at the other arguments.
    for (alias, argument, bound) in [
        (
            "type R<T extends string, U> = { u: U } | null;\n",
            "\"a\"",
            Type::String,
        ),
        (
            "type R<T extends U[], U> = { u: U } | null;\n",
            "number[]",
            Type::Array(Box::new(Type::Number)),
        ),
        ("type R<T, U> = { u: U } | null;\n", "string", Type::Unknown),
    ] {
        let source = format!(
            "{alias}function f(r: R<{argument}, number>): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let f = typed_ast
            .functions
            .iter()
            .find(|f| f.name.name == "f")
            .unwrap();
        let Type::Alias { args, .. } = &f.params[0].ty else {
            panic!("{:#?}", f.params[0].ty);
        };
        assert_eq!(args, &vec![bound, Type::Number], "{source}");
    }
}

#[test]
fn a_bound_that_names_another_unnamed_parameter_is_written_at_its_bound() {
    // Neither parameter is named by the body: each is its bound, a bound
    // that names the other at the other's, in either order.
    for (alias, expected) in [
        (
            "type R<T extends U, U extends string> = { x: number } | null;\n",
            vec![Type::String, Type::String],
        ),
        (
            "type R<T extends string, U extends T> = { x: number } | null;\n",
            vec![Type::String, Type::String],
        ),
    ] {
        let source = format!(
            "{alias}function f(r: R<\"a\", \"a\">): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let f = typed_ast
            .functions
            .iter()
            .find(|f| f.name.name == "f")
            .unwrap();
        let Type::Alias { args, .. } = &f.params[0].ty else {
            panic!("{:#?}", f.params[0].ty);
        };
        assert_eq!(args, &expected, "{source}");
    }
}

#[test]
fn a_refused_alias_of_another_type_leaves_that_types_uses_their_own() {
    // `C`'s declared type is `number`, which is not `C`'s: `g`'s own
    // error stands beside `C`'s (of its bound).
    let source = "type C<T extends symbol> = number;\nfunction g(x: number): number {\n  const s: symbol | null = null;\n  return x;\n}\nfunction main(): number {\n  return g(1);\n}\n";
    assert_eq!(
        refused(source),
        [
            not_lowered("the type `symbol`"),
            not_lowered("the type `symbol | null`"),
        ]
    );
    // And the errors do not depend on the order of the declarations.
    let c = "type C = symbol;\n";
    let d = "type D = { v: [Partial<{ q: symbol }>, D]; n: number | null };\n";
    let main = "function main(): number {\n  return 1;\n}\n";
    let mut first = refused(&format!("{c}{d}{main}"));
    let mut second = refused(&format!("{d}{c}{main}"));
    first.sort();
    second.sort();
    assert_eq!(first, second);
    assert_eq!(first.len(), 2, "{first:#?}");
}

#[test]
fn the_types_of_a_function_that_is_a_statements_body_are_refused_with_it() {
    let source = "const c = Math.random() > 2;\nif (c) function f<T>(x: T): number {\n  type A = T[];\n  const a: A = [x];\n  return a.length;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        ["this compiler cannot lower a `FunctionDeclaration` to the runtime's typed AST yet"]
    );
}

#[test]
fn a_lifted_parameters_bound_of_no_lowering_is_the_functions_one_error() {
    let source = "function f<T extends symbol>(t: T): number {\n  type A = { t: T };\n  const a: A | null = null;\n  return 1;\n}\nfunction main(): number {\n  return 1;\n}\n";
    assert_eq!(refused(source), [not_lowered("the type `symbol`")]);
}

#[test]
fn a_property_read_through_a_generic_interface_at_a_type_parameter_lowers() {
    // The plain field reads, of the members' types at `U`, which upstream's
    // codegen runs since SUB-2288's fix (row
    // `generic-interface-at-parameter`; parity script 168).
    let source = "interface N<T> {\n  v: T;\n  w: number;\n}\nfunction f<U>(n: N<U>): number {\n  return n.w;\n}\nfunction g<U>(n: N<U>): U {\n  return n.v;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|(kind, _)| matches!(kind, TypedExprKind::FieldAccess { .. }))
        .map(|(_, ty)| ty)
        .collect();
    assert_eq!(reads.len(), 2, "{reads:#?}");
    assert!(reads.contains(&Type::Number) && reads.contains(&Type::TypeVar("U".to_string())));
}

#[test]
fn an_interfaces_test_has_each_of_its_index_signatures() {
    // CD-013: the runtime test of an interface of a `string` and a
    // `number` signature of different values holds both.
    let source = "interface Table {\n  [name: string]: number | string;\n  [index: number]: number;\n}\nfunction f(t: Table): Table {\n  return t;\n}\n";
    let typed_ast = lowered(source);
    let test = interface_test(&typed_ast, &interface("Table", Vec::new()));
    let keys = |test: &InterfaceNarrowingTest| {
        test.index
            .iter()
            .chain(&test.more_indexes)
            .map(|index| ((*index.key).clone(), (*index.value).clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        keys(test),
        [
            (Type::String, Type::Union(vec![Type::Number, Type::String])),
            (Type::Number, Type::Number)
        ]
    );
    let declaration = interface_declaration(&typed_ast, "Table");
    assert_eq!(declaration.more_indexes.len(), 1, "{declaration:#?}");
}

#[test]
fn an_interfaces_declaration_stores_its_index_signatures_as_its_test_does() {
    // An inherited mapped signature (`Record`'s, of no declaration) and an
    // own one: with every one's `keyof` flag the interface's, the
    // declaration stores them in `split_index_signatures`' order, the
    // runtime test's.
    let source = "interface I extends Record<`a${string}`, number> {\n  readonly [k: number]: string;\n}\nfunction f(i: I): I {\n  return i;\n}\n";
    let typed_ast = lowered(source);
    let test = interface_test(&typed_ast, &interface("I", Vec::new()));
    let declaration = interface_declaration(&typed_ast, "I");
    let stored = |index: &Option<IndexSignature>, more: &[IndexSignature]| {
        index.iter().chain(more).cloned().collect::<Vec<_>>()
    };
    let declared = stored(&declaration.index, &declaration.more_indexes);
    assert_eq!(declared.len(), 2, "{declaration:#?}");
    assert!(
        declared
            .iter()
            .all(|index| index.string_keyof_includes_number)
    );
    let (index, more) = submilli_front_end::split_index_signatures(declared.clone());
    assert_eq!(stored(&index, &more), declared);
    assert_eq!(stored(&test.index, &test.more_indexes), declared);
}

#[test]
fn an_instances_index_signatures_are_the_declarations_of_their_keys() {
    // `G<string>`'s test reads each signature of the instance: an own
    // `string` and `readonly number` one and `Record`'s template one,
    // whose `keyof` flags the instance and the declaration store apart.
    // Each keeps its own key, value and `readonly`, whatever the order.
    let source = "interface G<T> extends Record<`a${string}`, T> {\n  [k: string]: unknown;\n  readonly [k: number]: number;\n}\nfunction f(g: G<string>): G<string> {\n  return g;\n}\n";
    let typed_ast = lowered(source);
    let test = interface_test(&typed_ast, &interface("G", vec![Type::String]));
    let mut signatures: Vec<(Type, Type, bool)> = test
        .index
        .iter()
        .chain(&test.more_indexes)
        .map(|index| ((*index.key).clone(), (*index.value).clone(), index.readonly))
        .collect();
    assert_eq!(*test.index.as_ref().unwrap().key, Type::String, "{test:#?}");
    signatures.sort();
    let template = Type::TemplateLiteral {
        parts: vec!["a".to_string(), String::new()],
        substitutions: vec![Type::String],
    };
    assert_eq!(
        signatures,
        [
            (Type::Number, Type::Number, true),
            (Type::String, Type::Unknown, false),
            (template, Type::String, false),
        ]
    );
}

#[test]
fn a_call_signature_inherited_from_an_alias_is_called_through_the_interfaces() {
    // `G extends F`, an alias of a function type: the call is through
    // `G`'s call signature, which its entry holds.
    let source = "type F = (x: number) => number;\ninterface G extends F {}\nfunction k(f: G): number {\n  return f(1);\n}\n";
    let typed_ast = lowered(source);
    let kinds: Vec<TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert!(
        kinds.iter().any(|kind| matches!(
            kind,
            TypedExprKind::MethodCall { iface, member: Member::CallSignature(_), .. }
                if *iface == main_name("G")
        )),
        "{kinds:#?}"
    );
}

#[test]
fn a_member_inherited_from_a_base_that_is_no_interface_is_the_interfaces() {
    // A base that is an alias of an object type, `Pick<…>` or an
    // intersection gives the interface members whose declarations are no
    // interface's: read and called through the interface's own entry,
    // which holds them (CD-005).
    for (source, iface) in [
        (
            "type O = { x: number };\ninterface I extends O {\n  z: boolean;\n}\nfunction f(i: I): number {\n  return i.x;\n}\n",
            "I",
        ),
        (
            "interface A {\n  x: number;\n  y: string;\n}\ninterface I extends Pick<A, \"x\"> {}\nfunction f(i: I): number {\n  return i.x;\n}\n",
            "I",
        ),
        (
            "interface A {\n  x: number;\n}\ninterface B {\n  y: string;\n}\ntype AB = A & B;\ninterface I extends AB {}\nfunction f(i: I): number {\n  return i.x;\n}\n",
            "I",
        ),
    ] {
        let typed_ast = lowered(source);
        let kinds: Vec<TypedExprKind> = expressions(&typed_ast)
            .into_iter()
            .map(|(kind, _)| kind)
            .collect();
        assert!(
            kinds.iter().any(|kind| matches!(
                kind,
                TypedExprKind::FieldAccess { name, .. } if name.name == "x"
            ) || matches!(
                kind,
                TypedExprKind::InterfacePropertyAccess { iface: owner, name, .. }
                    if *owner == main_name(iface) && name.name == "x"
            )),
            "{source}\n{kinds:#?}"
        );
    }
    // A method, and a call signature from a type literal.
    let source = "type M = { m(): number };\ninterface J extends M {}\nfunction f(j: J): number {\n  return j.m();\n}\ntype T1 = { (x: number): number };\ninterface K extends T1 {}\nfunction g(k: K): number {\n  return k(1);\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(String, Member)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(kind, _)| match kind {
            TypedExprKind::MethodCall { iface, member, .. } => {
                Some((iface.as_str().to_string(), member))
            }
            _ => None,
        })
        .collect();
    let [(j, j_member), (k, Member::CallSignature(span))] = calls.as_slice() else {
        panic!("{calls:#?}");
    };
    assert_eq!(
        (
            j.as_str(),
            j_member.as_named().map(|name| name.name.as_str())
        ),
        ("main#J", Some("m"))
    );
    assert_eq!(k, "main#K");
    // A signature's span is the callee's.
    assert_eq!(&source[span.start as usize..span.end as usize], "k");
}

#[test]
fn an_interfaces_string_signature_reads_numbers_too_wherever_it_comes_from() {
    // `keyof I` of an interface with a `string` signature is `string |
    // number`, also when the signature comes from `Record<string, V>`,
    // whose own `keyof` is `string`; the base, which the contract names
    // nowhere (`Record` is the internal file's), is its object type.
    let source = "interface I extends Record<string, number> {\n  a: number;\n}\nfunction f(i: I): I {\n  return i;\n}\n";
    let typed_ast = lowered(source);
    let declaration = interface_declaration(&typed_ast, "I");
    assert!(
        declaration
            .index
            .as_ref()
            .is_some_and(|index| index.string_keyof_includes_number),
        "{declaration:#?}"
    );
    assert!(
        matches!(declaration.extends.as_slice(), [Type::Object { .. }]),
        "{declaration:#?}"
    );
}

#[test]
fn a_generic_call_signature_is_the_interfaces_tests_generic_function_type() {
    // A plain call signature is the test's `call` (SUB-1524), from the
    // checker's instance; a generic one is its generic function type, as
    // a generic method's member is (INT-049, D-240). Beside O-46's error
    // at each (PRF-013).
    let source = "interface P {\n  (x: number): string;\n  n: number;\n}\ninterface G {\n  <T>(x: T): T;\n  n: number;\n}\nfunction f(p: P): P {\n  return p;\n}\nfunction h(g: G): G {\n  return g;\n}\n";
    let typed_ast = lowered_beside(source, &[CALLABLE_WITH_FIELDS, CALLABLE_WITH_FIELDS]);
    let p = interface_test(&typed_ast, &interface("P", Vec::new()));
    assert!(
        matches!(&p.call, Some(Type::Function { generics, params, .. }) if generics.is_empty() && params == &[Type::Number]),
        "{p:#?}"
    );
    let g = interface_test(&typed_ast, &interface("G", Vec::new()));
    assert!(
        g.call.as_ref().is_some_and(Type::is_generic_function),
        "{g:#?}"
    );
    assert_eq!(
        g.members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["n"]
    );
    let [TypedInterfaceMember::CallSignature { generics, .. }, _] =
        interface_declaration(&typed_ast, "G").members.as_slice()
    else {
        panic!("{:#?}", interface_declaration(&typed_ast, "G"));
    };
    assert_eq!(generics.names, ["T"]);
}

#[test]
fn a_second_declaration_of_a_name_that_does_not_merge_has_an_entry_of_its_own() {
    // Two aliases of one name in one scope are two symbols (the pin's
    // error, TS2300): each is a declaration of the tree under its own
    // name, and a type names the one it means, with that one's type
    // arguments. In a generic function, a closure, a nested function, an
    // inner block and at the top level; an interface and an alias too.
    for (source, keys) in [
        (
            "function make<T>(v: T): T[] {\n  type Box = { items: T[] };\n  type Box = { items: T[] };\n  const box: Box = { items: [v, v] };\n  return box.items;\n}\nfunction main(): number { return make(1).length; }",
            2,
        ),
        (
            "function make<T>(v: T): () => T[] {\n  return () => {\n    type Box = { items: T[] };\n    type Box = { items: T[] };\n    const box: Box = { items: [v, v] };\n    return box.items;\n  };\n}\nfunction main(): number { return make(1)().length; }",
            2,
        ),
        (
            "function make<T>(v: T): T[] {\n  function inner(): T[] {\n    type Box = { items: T[] };\n    type Box = { items: T[] };\n    const box: Box = { items: [v, v] };\n    return box.items;\n  }\n  return inner();\n}\nfunction main(): number { return make(1).length; }",
            2,
        ),
        (
            "function make<T>(v: T): T[] {\n  {\n    type Box = { items: T[] };\n    type Box = { items: T[] };\n    const box: Box = { items: [v, v] };\n    return box.items;\n  }\n}\nfunction main(): number { return make(1).length; }",
            2,
        ),
        (
            "function make<T>(v: T): T[] {\n  interface Box { items: T[] }\n  type Box = { items: T[] };\n  const box: Box = { items: [v, v] };\n  return box.items;\n}\nfunction main(): number { return make(1).length; }",
            2,
        ),
        (
            "type A = { x: number };\ntype A = { y: string };\nfunction main(): number { const a: A = { x: 1 }; return a.x; }",
            2,
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            found,
            ["Duplicate identifier 'Box'.", "Duplicate identifier 'Box'."].map(|message| {
                if source.starts_with("type A") {
                    "Duplicate identifier 'A'."
                } else {
                    message
                }
            }),
            "{source}"
        );
        let names: BTreeSet<&str> = typed_ast.types.iter().map(declaration_name).collect();
        assert_eq!(names.len(), keys, "{source}\n{names:?}");
        assert_eq!(typed_ast.types.len(), keys, "{source}");
        assert!(
            names.iter().any(|name| name.contains("%duplicate%")),
            "{names:?}"
        );
    }
    // Three of one name: each after the first has a name of its own.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function make<T>(v: T): T[] {\n  type Box = { items: T[] };\n  type Box = { items: T[] };\n  type Box = { items: T[] };\n  const box: Box = { items: [v, v] };\n  return box.items;\n}\nfunction main(): number { return make(1).length; }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, ["Duplicate identifier 'Box'."; 3]);
    let names: BTreeSet<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    // Declarations that merge stay one name: repeated interfaces are one
    // declaration (INT-025), and so are merged enums (INT-072).
    let typed_ast = lowered(
        "interface I { a: number }\ninterface I { b: number }\nfunction main(): number { return 0; }",
    );
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names, ["I"]);
    let typed_ast =
        lowered("enum E { A }\nenum E { B = 1 }\nfunction main(): number { return 0; }");
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names, ["E"]);
}

#[test]
fn the_types_of_branches_and_of_closures_are_found_in_source_order() {
    // The tree's types are in the order of their declarations: the
    // `if`'s before the `else`'s, and a statement's first closure's
    // before its second's. (The condition is a parameter: under `if
    // (true)` the `else` is unreachable code, TS7027, INT-008.)
    let typed_ast = lowered(
        "function f(c: boolean): number { if (c) { interface A { a: number } const x: A = { a: 1 }; return x.a; } else { interface B { b: number } const y: B = { b: 2 }; return y.b; } }\nfunction main(): number { return f(true); }",
    );
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names.len(), 2);
    assert!(
        names[0].starts_with("A%") && names[1].starts_with("B%"),
        "{names:?}"
    );
    let typed_ast = lowered(
        "function main(): number { const fs = [(): number => { interface A { a: number } const x: A = { a: 1 }; return x.a; }, (): number => { interface B { b: number } const y: B = { b: 2 }; return y.b; }]; return fs[0]() + fs[1](); }",
    );
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names.len(), 2);
    assert!(
        names[0].starts_with("A%") && names[1].starts_with("B%"),
        "{names:?}"
    );
}

#[test]
fn the_types_a_closure_declares_are_found_where_the_lowering_walks() {
    // In a closure that is another's expression body, and in one called
    // where it is written.
    lowered(
        "function main(): number { const f = (): (() => number) => (): number => { type T = number; const t: T = 1; return t; }; const g = (): number => ((): number => { interface I { a: number } const i: I = { a: 2 }; return i.a; })(); return f()() + g(); }",
    );
    // In a closure of a parameter's default too, of a closure and of a
    // function (INT-037).
    for source in [
        "function main(): number { const f = (x = () => { type T = number; const t: T = 1; return t; }): number => x(); return f(); }",
        "function g(x = (): number => { type T = number; const t: T = 2; return t; }): number { return x(); }\nfunction main(): number { return g(); }",
        "function main(): number { const f = function (g = (): number => { type T = number; const t: T = 1; return t; }): number { return g(); }; return f(); }",
    ] {
        let typed_ast = lowered(source);
        let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
        assert_eq!(names.len(), 1, "{source}");
    }
    // In the order of the parameters, before the body's.
    let typed_ast = lowered(
        "function g(a = (): number => { type A = number; const t: A = 1; return t; }, b = (): number => { type B = number; const u: B = 2; return u; }): number { type C = number; const c: C = 3; return a() + b() + c; }\nfunction main(): number { return g(); }",
    );
    let names: Vec<String> = typed_ast
        .types
        .iter()
        .map(|declaration| declaration_name(declaration).to_string())
        .collect();
    assert_eq!(names.len(), 3);
    assert!(
        names[0].contains('A') && names[1].contains('B') && names[2].contains('C'),
        "{names:?}"
    );
    // Not in a class that is refused (an index signature), refused with
    // what it declares: the top level's types of the same names are the
    // tree's.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "class C { [k: string]: unknown; static { type T = number; } f = () => { type U = number; return 1; }; }\ntype T = string; type U = string;\nfunction main(): number { return 0; }",
        FILE,
    );
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names, ["T", "U"]);
    // In a static block of a class that is lowered (INT-066), lifted as a
    // block's.
    let typed_ast = lowered(
        "class C { static s: number = 0; static { type T = number; const t: T = 2; C.s = t; } }\ntype T = string;\nfunction main(): number { return C.s; }",
    );
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(
        names.iter().any(|name| name.starts_with("T%")) && names.contains(&"T"),
        "{names:?}"
    );
    // Not in a class expression, refused with what it declares; in an object's
    // accessor, whose value may hold them where the object is refused for it
    // (HRD-002).
    for (source, declared) in [
        (
            "function main(): number { const c = class { p = (): number => { enum E { A = 1 } return E.A; }; }; return 0; }",
            0,
        ),
        (
            "const o = { get a(): number { enum E { A = 1 } return E.A; } };\nfunction main(): number { return 0; }",
            1,
        ),
        (
            "const o = { set a(v: number) { enum E { A = 1 } } };\nfunction main(): number { return 0; }",
            1,
        ),
    ] {
        let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            typed_ast.types.len(),
            declared,
            "{source}\n{:#?}",
            typed_ast.types
        );
    }
    // Not in a type (a computed name of a type literal, the pin's TS1170).
    // (A function expression's parameter's default is walked since INT-037,
    // above.)
    let source = "function main(): number { const x: { [(() => { enum E { A } return \"a\"; })()]: number } = {}; return 0; }";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert!(
        typed_ast.types.is_empty(),
        "{source}\n{:#?}",
        typed_ast.types
    );
    // Not in a namespace: the top level's types keep their names.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "namespace N { export type T = number; export interface I { a: number } }\ntype T = string;\ninterface I { b: string }\nconst a: T = \"a\";\nconst b: I = { b: \"b\" };\nfunction main(): number { return a.length + b.b.length; }",
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let names: Vec<&str> = typed_ast.types.iter().map(declaration_name).collect();
    assert_eq!(names, ["T", "I"]);
}

#[test]
fn a_read_of_a_merged_enums_later_member_before_its_declaration_is_refused() {
    // (INT-072, D-454.) A later declaration's members are set when it
    // runs: a read that may run before it is refused (EXT-001 owns the
    // enum's variable), with the repair.
    let before = |name: &str, member: &str| {
        not_lowered(&format!(
            "the enum member `{name}.{member}` read before the declaration of `{name}` that declares it"
        ))
    };
    // A read of the top level before the part, a closure created before
    // it, a nested function its block creates where it starts.
    for source in [
        "enum E { A }\nconst early = E.B;\nenum E { B = 1 }\nfunction main(): number { return E.B; }\n",
        "enum E { A }\nconst f = (): number => E.B;\nenum E { B = 1 }\nfunction main(): number { return f(); }\n",
    ] {
        assert_eq!(refused(source), [before("E", "B")], "{source}");
    }
    let source = "function main(): number {\n  enum L { A = 2 }\n  function g(): number { return L.B; }\n  enum L { B = 3 }\n  return g();\n}\n";
    assert_eq!(refused(source), [before("L", "B")]);
    // A function a top-level statement runs before the part.
    let source = "enum E { A }\nfunction g(): number { return E.B; }\nconst before = g();\nenum E { B = 1 }\nfunction main(): number { return E.B; }\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            "the enum member `E.B` read in `g` before its declaration"
        )]
    );
    // After the part, or the first declaration's members, or in a function
    // run after the part, or a `const enum`'s anywhere: their values.
    for source in [
        "enum E { A }\nconst a = E.A;\nenum E { B = 1 }\nconst b = E.B;\nfunction main(): number { return a + b; }\n",
        "enum E { A }\nfunction g(): number { return E.B; }\nenum E { B = 1 }\nconst after = g();\nfunction main(): number { return after; }\n",
        "enum E { A }\nconst f = (): number => E.A;\nenum E { B = 1 }\nfunction main(): number { return f(); }\n",
        "const enum C { A = 1 }\nconst early = C.B;\nconst enum C { B = 2 }\nfunction main(): number { return early; }\n",
        "function main(): number {\n  enum L { A = 2 }\n  enum L { B = 3 }\n  const f = (): number => L.B;\n  return L.A * f();\n}\n",
    ] {
        lowered(source);
    }
    // Three declarations: the third's member before the third, after the
    // second.
    let source = "enum E { A }\nenum E { B = 1 }\nconst early = E.C;\nenum E { C = 2 }\nfunction main(): number { return early; }\n";
    assert_eq!(refused(source), [before("E", "C")]);
}

#[test]
fn merged_enums_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): a second declaration whose
    // first member omits its initializer (TS2432) and an error elsewhere.
    let source =
        "enum E { A }\nenum E { B }\nfunction main(): number { return E.A + E.B + missing; }\n";
    let found = refused(source);
    assert!(
        found
            .iter()
            .all(|message| !message.starts_with("this compiler")),
        "{found:#?}"
    );
}

#[test]
fn an_enums_member_read_in_a_class_member_run_early_is_refused() {
    // (INT-072, review round 2.) A top-level statement that names a class
    // may run any of its members: a read in a method, a field's
    // initializer, a static method's call of a function, before a merged
    // enum's later part or before an enum's one declaration, is refused.
    for (source, construct) in [
        (
            "enum E { A = 1 }\nclass C { m(): number { return E.B; } }\nconst early: number = new C().m();\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `m` before its declaration",
        ),
        (
            "enum E { A = 1 }\nclass C { v: number = E.B; }\nconst early: number = new C().v;\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `v` before its declaration",
        ),
        (
            "enum E { A = 1 }\nclass C { w: number; constructor() { this.w = E.B; } }\nconst early: number = new C().w;\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `constructor` before its declaration",
        ),
        (
            "enum E { A = 1 }\nfunction read(): number { return E.B; }\nclass C { static m(): number { return read(); } }\nconst early: number = C.m();\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `read` before its declaration",
        ),
        (
            "class C { m(): number { return E.A; } }\nlet early = 0;\ntry { early = new C().m(); } catch (e) { early = -1; }\nenum E { A = 1 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.A` read in `m` before the enum is declared",
        ),
        // A static block runs where its class is declared.
        (
            "enum E { A = 1 }\nfunction g(): number { return E.B; }\nclass C { static w: number = 0; static { C.w = g(); } }\nenum E { B = 2 }\nfunction main(): string { return String(C.w); }\n",
            "the enum member `E.B` read in `g` before its declaration",
        ),
        // A member a named subclass inherits: its base runs with it.
        (
            "enum E { A = 1 }\nclass C { m(): number { return E.B; } }\nclass D extends C {}\nconst early: number = new D().m();\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `m` before its declaration",
        ),
        (
            "enum E { A = 1 }\nclass C { w: number = E.B; }\nclass D extends C {}\nconst early: number = new D().w;\nenum E { B = 2 }\nfunction main(): string { return String(early); }\n",
            "the enum member `E.B` read in `w` before its declaration",
        ),
    ] {
        assert_eq!(refused(source), [not_lowered(construct)], "{source}");
    }
    // A class named after the part runs its members after it.
    lowered(
        "enum E { A = 1 }\nclass C { m(): number { return E.B; } }\nenum E { B = 2 }\nconst after: number = new C().m();\nfunction main(): string { return String(after); }\n",
    );
}
