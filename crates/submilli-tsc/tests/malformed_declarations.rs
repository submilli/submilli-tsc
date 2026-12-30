//! A caller's malformed declarations (INT-133, D-752): the global scope
//! built from a caller's `PackageDeclaration`s rejects, with an internal
//! failure that names them, declarations that give one mangled name to two
//! declarations or take a name of the package being compiled (I-081), and
//! a reference of the wrong kind (I-120). Each form has its well-formed
//! neighbour, which still compiles. A refinement is no malformation
//! (I-111): the parity crate loads every form I-111 named
//! (`callers.rs`) and runs a package this compiler writes with one
//! (`packages/modules/refinements_across_packages`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::{runtime, runtime_groups};
use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::{
    ClassExtends, DefaultValue, Dispatch, FieldSig, FileId, FrontEnd, GenericParameters,
    MangledName, MethodSig, ModulePath, NamespaceSymbol, Package, PackageDeclaration,
    PackageModule, PackageRequest, PackageSurface, Param, PropertySig, Sources, Span, Type,
    TypeKind, TypeSymbol, ValueKind, ValueSymbol, Visibility,
};
use submilli_tsc::typechecker::infer::infer_with_transitive_checked;
use submilli_tsc::{SyntaxTree, TscFrontEnd};

const FILE: FileId = FileId(3);
const KIT: &str = "@acme/kit";

/// `source`, a script of the package `main`, inferred with the runtime's
/// declarations and `packages`: its error messages, or the failure.
fn infer_with(
    source: &str,
    packages: Vec<PackageDeclaration>,
) -> Result<Vec<String>, CompileError> {
    let (tree, parse) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(parse, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain(packages).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_transitive_checked(source, "main", &tree, &refs, &[]).map(|(_, diagnostics)| {
        diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .filter(|message| !message.starts_with("this compiler cannot lower "))
            .collect()
    })
}

/// The failure that names a malformed declaration.
fn malformed(message: &str) -> CompileError {
    CompileError::from(CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "malformed package declaration: {message}{}",
            " (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)"
        ),
    })
}

fn mangled(package: &str, name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol(package, name)
}

fn function(name: &str, mangled_name: MangledName, params: Vec<Param>, ret: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params,
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    }
}

fn constant(name: &str, mangled_name: MangledName, ty: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Const { ty, doc: None },
        type_only: false,
    }
}

fn type_symbol(name: &str, mangled_name: MangledName, kind: TypeKind) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind,
        type_only: false,
    }
}

fn interface(properties: &[(&str, Type)]) -> TypeKind {
    TypeKind::Interface {
        call: None,
        construct: None,
        extends: Vec::new(),
        more_indexes: Vec::new(),
        generics: GenericParameters::default(),
        methods: BTreeMap::new(),
        properties: properties
            .iter()
            .map(|(field, ty)| {
                (
                    (*field).to_string(),
                    PropertySig {
                        ty: ty.clone(),
                        readonly: true,
                        optional: false,
                        intrinsic: false,
                        doc: None,
                    },
                )
            })
            .collect(),
        index: None,
        dispatch: Dispatch::VTable,
        doc: None,
    }
}

fn alias(ty: Type) -> TypeKind {
    TypeKind::Alias {
        generics: GenericParameters::default(),
        ty,
        doc: None,
    }
}

/// A class of one field `x: number` and, with `statics`, a static
/// method `make(): number`.
fn class(statics: bool) -> TypeKind {
    let field = FieldSig {
        ty: Type::Number,
        optional: false,
        readonly: false,
        visibility: Visibility::Public,
        method: false,
        private_name: false,
        abstract_property: false,
        over_prototype: false,
        inherited_from: None,
        doc: None,
    };
    let make = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret: Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    TypeKind::Class {
        abstract_class: false,
        generics: GenericParameters::default(),
        fields: BTreeMap::from([("x".to_string(), field)]),
        narrowing_checks: BTreeMap::new(),
        methods: BTreeMap::new(),
        method_visibility: BTreeMap::new(),
        accessors: Vec::new(),
        constructor: Vec::new(),
        constructor_visibility: Visibility::Public,
        statics: if statics {
            BTreeMap::from([("make".to_string(), make)])
        } else {
            BTreeMap::new()
        },
        static_visibility: BTreeMap::new(),
        static_fields: BTreeMap::new(),
        static_accessors: Vec::new(),
        extends: None::<ClassExtends>,
        implements: Vec::new(),
        doc: None,
    }
}

fn reference(kind: fn(MangledName, Package, String, Vec<Type>) -> Type, name: &str) -> Type {
    kind(
        mangled(KIT, name),
        Package(KIT.to_string()),
        name.to_string(),
        Vec::new(),
    )
}

fn interface_ref(mangled: MangledName, package: Package, name: String, args: Vec<Type>) -> Type {
    Type::InterfaceRef {
        mangled,
        package,
        name,
        args,
    }
}

fn class_ref(mangled: MangledName, package: Package, name: String, args: Vec<Type>) -> Type {
    Type::ClassRef {
        mangled,
        package,
        name,
        args,
    }
}

fn alias_ref(mangled: MangledName, package: Package, name: String, args: Vec<Type>) -> Type {
    Type::AliasRef {
        mangled,
        package,
        name,
        args,
    }
}

/// `@acme/kit` of `values` and `types`, each under its name.
fn kit(values: Vec<ValueSymbol>, types: Vec<TypeSymbol>) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    for value in values {
        declaration.values.insert(value.name.clone(), value);
    }
    for symbol in types {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    declaration
}

const USES_F_AND_G: &str = "import * as kit from \"@acme/kit\";\nconst x: number = kit.f(1);\nconst y: number = kit.g();\nconsole.log(x, y);\n";

#[test]
fn two_values_of_one_mangled_name_are_rejected_and_two_names_compile() {
    // I-081's repro: `f(n)` and `g()`, both `@acme/kit#f`.
    let f = function(
        "f",
        mangled(KIT, "f"),
        vec![Param::new("n", Type::Number)],
        Type::Number,
    );
    let g = |mangled_name| function("g", mangled_name, Vec::new(), Type::Number);
    assert_eq!(
        infer_with(
            USES_F_AND_G,
            vec![kit(vec![f.clone(), g(mangled(KIT, "f"))], Vec::new())]
        ),
        Err(malformed(
            "the value `f` of `@acme/kit` and the value `g` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#f`"
        ))
    );
    assert_eq!(
        infer_with(
            USES_F_AND_G,
            vec![kit(vec![f, g(mangled(KIT, "g"))], Vec::new())]
        ),
        Ok(Vec::new())
    );
}

#[test]
fn one_declaration_under_two_names_or_copied_is_one_declaration() {
    let point =
        |key: &str, x: Type| type_symbol(key, mangled(KIT, "Point"), interface(&[("x", x)]));
    let widget = |statics| type_symbol("Widget", mangled(KIT, "Widget"), class(statics));
    let source = "import type { Point, Pt, Widget } from \"@acme/kit\";\nconst p: Point = { x: 1 };\nconst q: Pt = p;\nconst w: Widget | undefined = undefined;\nconsole.log(q.x, w);\n";
    // A type re-exported under another name (`export { Point as Pt }`) and
    // a class with its copy in `runtime_types`, without its statics.
    let well_formed = || {
        let mut declaration = kit(
            Vec::new(),
            vec![
                point("Point", Type::Number),
                point("Pt", Type::Number),
                widget(true),
            ],
        );
        declaration
            .runtime_types
            .insert(mangled(KIT, "Widget").to_string(), widget(false));
        declaration.runtime_types.insert(
            mangled(KIT, "Point").to_string(),
            point("Point", Type::Number),
        );
        declaration
    };
    assert_eq!(infer_with(source, vec![well_formed()]), Ok(Vec::new()));
    // The same keys holding two declarations.
    let mut renamed_apart = well_formed();
    renamed_apart
        .types
        .insert("Pt".to_string(), point("Pt", Type::String));
    assert_eq!(
        infer_with(source, vec![renamed_apart]),
        Err(malformed(
            "the type `Point` of `@acme/kit` and the type `Pt` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#Point`"
        ))
    );
    let mut copied_apart = well_formed();
    let mut other = widget(false);
    if let TypeKind::Class { fields, .. } = &mut other.kind {
        fields.clear();
    }
    copied_apart
        .runtime_types
        .insert(mangled(KIT, "Widget").to_string(), other);
    assert_eq!(
        infer_with(source, vec![copied_apart]),
        Err(malformed(
            "the type `Widget` of `@acme/kit` and the runtime type `Widget` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#Widget`"
        ))
    );
}

#[test]
fn two_packages_declaring_one_mangled_name_must_declare_one_declaration() {
    // Two packages that both hold `@acme/shared#Secret` (each names the
    // type of a module they share) and both hold one function under one
    // name, whose omitted default is NaN, which the derived equality does
    // not find equal to itself.
    let secret = |code: Type| {
        type_symbol(
            "Secret",
            mangled("@acme/shared", "Secret"),
            interface(&[("code", code)]),
        )
    };
    let mut parse = Param::new("n", Type::Number);
    parse.optional = true;
    parse.default = Some(DefaultValue::OmittedNumber {
        omitted: 0.0,
        undefined: f64::NAN,
    });
    let shared_parse = function(
        "parse",
        mangled("@acme/shared", "parse"),
        vec![parse],
        Type::Number,
    );
    let package = |name: &str, code: Type| {
        let mut declaration = PackageDeclaration::with_package(name);
        declaration
            .runtime_types
            .insert(mangled("@acme/shared", "Secret").to_string(), secret(code));
        declaration
            .values
            .insert("parse".to_string(), shared_parse.clone());
        declaration
    };
    let source = "import { parse } from \"@acme/one\";\nconsole.log(parse());\n";
    assert_eq!(
        infer_with(
            source,
            vec![
                package("@acme/one", Type::Number),
                package("@acme/two", Type::Number)
            ]
        ),
        Ok(Vec::new())
    );
    assert_eq!(
        infer_with(
            source,
            vec![
                package("@acme/one", Type::Number),
                package("@acme/two", Type::String)
            ]
        ),
        Err(malformed(
            "the runtime type `Secret` of `@acme/one` and the runtime type `Secret` of `@acme/two` are two declarations of one mangled name, `@acme/shared#Secret`"
        ))
    );
    // A value and a type of one mangled name are of two spaces, as the
    // prelude's `Map` and its constructor binding.
    let both = kit(
        vec![constant("Point", mangled(KIT, "Point"), Type::Number)],
        vec![type_symbol(
            "Point",
            mangled(KIT, "Point"),
            interface(&[("x", Type::Number)]),
        )],
    );
    assert_eq!(
        infer_with(
            "import { Point } from \"@acme/kit\";\nconst p: Point = { x: Point };\nconsole.log(p.x);\n",
            vec![both]
        ),
        Ok(Vec::new())
    );
}

#[test]
fn a_declaration_may_not_take_a_name_of_the_package_being_compiled() {
    // I-081's second repro: a caller's `g()` declared as `main#f`, beside
    // the script's own `function f(a: number): number`.
    let source = "import * as kit from \"@acme/kit\";\nfunction f(a: number): number {\n  return a;\n}\nconsole.log(f(1), kit.g());\n";
    let g = |mangled_name| function("g", mangled_name, Vec::new(), Type::Number);
    assert_eq!(
        infer_with(source, vec![kit(vec![g(mangled("main", "f"))], Vec::new())]),
        Err(malformed(
            "the value `g` of `@acme/kit` is declared under `main#f`, a name of the package being compiled (`main`)"
        ))
    );
    // A module's name of the package (`mod:main#…`) too.
    let module_name = submilli_front_end::mangle::package_module_symbol("main", "util", "f");
    assert_eq!(
        infer_with(source, vec![kit(vec![g(module_name)], Vec::new())]),
        Err(malformed(
            "the value `g` of `@acme/kit` is declared under `mod:main#util#f`, a name of the package being compiled (`main`)"
        ))
    );
    // A package whose name begins with the compiled one's takes none of
    // its names.
    for neighbour in [
        mangled(KIT, "g"),
        mangled("mainly", "g"),
        mangled("main2", "f"),
    ] {
        assert_eq!(
            infer_with(source, vec![kit(vec![g(neighbour.clone())], Vec::new())]),
            Ok(Vec::new()),
            "{neighbour}"
        );
    }
    // A type, a reference to a type, a runtime table's key and a
    // namespace's prefix.
    let well_formed = || kit(vec![g(mangled(KIT, "g"))], Vec::new());
    let mut typed = well_formed();
    typed.types.insert(
        "T".to_string(),
        type_symbol("T", mangled("main", "T"), interface(&[])),
    );
    assert_eq!(
        infer_with(source, vec![typed]),
        Err(malformed(
            "the type `T` of `@acme/kit` is declared under `main#T`, a name of the package being compiled (`main`)"
        ))
    );
    let mut referring = well_formed();
    referring.values.insert(
        "v".to_string(),
        constant(
            "v",
            mangled(KIT, "v"),
            Type::InterfaceRef {
                mangled: mangled("main", "T"),
                package: Package("main".to_string()),
                name: "T".to_string(),
                args: Vec::new(),
            },
        ),
    );
    assert_eq!(
        infer_with(source, vec![referring]),
        Err(malformed(
            "the value `v` of `@acme/kit` names `main#T`, a type of the package being compiled (`main`)"
        ))
    );
    let mut listed = well_formed();
    listed.runtime_generics.insert(mangled("main", "f"));
    assert_eq!(
        infer_with(source, vec![listed]),
        Err(malformed(
            "`@acme/kit` lists `main#f` in its `runtime_generics`, a name of the package being compiled (`main`)"
        ))
    );
    let mut spaced = well_formed();
    spaced.namespaces.insert(
        "N".to_string(),
        NamespaceSymbol {
            name: "N".to_string(),
            mangled_prefix: mangled("main", "N"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::new(),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    assert_eq!(
        infer_with(source, vec![spaced]),
        Err(malformed(
            "`@acme/kit` declares the namespace `N` under `main#N`, a name of the package being compiled (`main`)"
        ))
    );
}

/// The check of the package `name` of one root module `source` against
/// the runtime's declarations and `dependencies`.
fn check_package(
    name: &str,
    source: &str,
    dependencies: &[&PackageDeclaration],
) -> Result<Vec<String>, CompileError> {
    let mut sources = Sources::new();
    let root = ModulePath::from("lib");
    let file = sources.add("lib", source).unwrap();
    let modules = [PackageModule { path: &root, file }];
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    TscFrontEnd
        .check_package(&PackageRequest {
            name,
            root_module: &root,
            modules: &modules,
            sources: &sources,
            prelude: &prelude,
            host: &host,
            stdlib: &stdlib,
            dependencies,
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        })
        .map(|checked| {
            checked
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect()
        })
}

#[test]
fn a_dependency_may_not_take_a_name_of_the_package_it_is_compiled_for() {
    let source =
        "import { g } from \"@acme/kit\";\nexport function f(): number {\n  return g();\n}\n";
    let dependency = |mangled_name| {
        kit(
            vec![function("g", mangled_name, Vec::new(), Type::Number)],
            Vec::new(),
        )
    };
    assert_eq!(
        check_package(
            "@acme/app",
            source,
            &[&dependency(mangled("@acme/app", "f"))]
        ),
        Err(malformed(
            "the value `g` of `@acme/kit` is declared under `@acme/app#f`, a name of the package being compiled (`@acme/app`)"
        ))
    );
    assert_eq!(
        check_package("@acme/app", source, &[&dependency(mangled(KIT, "g"))]),
        Ok(Vec::new())
    );
}

#[test]
fn a_package_whose_name_holds_the_separator_owns_its_names() {
    // The contract escapes a package's name in its mangled names
    // (SUB-2639): `@acme/a#b`'s `f` is `@acme/a%23b#f`, which a dependency
    // may not take, and `@acme/a`'s own is not one of them. The package's
    // own function is lowered and exported under it.
    let source =
        "import { g } from \"@acme/kit\";\nexport function f(): number {\n  return g();\n}\n";
    let dependency = |mangled_name| {
        kit(
            vec![function("g", mangled_name, Vec::new(), Type::Number)],
            Vec::new(),
        )
    };
    assert_eq!(
        check_package(
            "@acme/a#b",
            source,
            &[&dependency(mangled("@acme/a#b", "f"))]
        ),
        Err(malformed(
            "the value `g` of `@acme/kit` is declared under `@acme/a%23b#f`, a name of the package being compiled (`@acme/a#b`)"
        ))
    );
    assert_eq!(
        check_package("@acme/a#b", source, &[&dependency(mangled("@acme/a", "b"))]),
        Ok(Vec::new())
    );
}

#[test]
fn a_reference_of_the_wrong_kind_is_rejected() {
    // I-120's repro: `type Num = number`, and an alias whose body names
    // `Num` as an interface.
    let num = type_symbol("Num", mangled(KIT, "Num"), alias(Type::Number));
    let source = "import * as kit from \"@acme/kit\";\nconst n: number = kit.b;\nconsole.log(n);\n";
    let with_box = |body: Type| {
        kit(
            vec![constant(
                "b",
                mangled(KIT, "b"),
                reference(alias_ref, "Box"),
            )],
            vec![
                num.clone(),
                type_symbol("Box", mangled(KIT, "Box"), alias(body)),
            ],
        )
    };
    assert_eq!(
        infer_with(source, vec![with_box(reference(interface_ref, "Num"))]),
        Err(malformed(
            "the type `Box` of `@acme/kit` names `@acme/kit#Num` as an interface, but the type `Num` of `@acme/kit` is an alias"
        ))
    );
    assert_eq!(
        infer_with(source, vec![with_box(reference(alias_ref, "Num"))]),
        Ok(Vec::new())
    );
    // A reference no package declares, or of another number of type
    // arguments, is the unsupplied type's (I-048), not a malformation.
    let mut wrong_arity = reference(alias_ref, "Num");
    if let Type::AliasRef { args, .. } = &mut wrong_arity {
        args.push(Type::Number);
    }
    for unsupplied in [reference(interface_ref, "Missing"), wrong_arity] {
        assert!(
            infer_with(source, vec![with_box(unsupplied.clone())]).is_ok(),
            "{unsupplied:?}"
        );
    }
}

#[test]
fn each_kind_a_reference_names_must_be_the_declarations_kind() {
    // Each kind a reference names, held within a value's type.
    let shape = type_symbol(
        "Shape",
        mangled(KIT, "Shape"),
        interface(&[("x", Type::Number)]),
    );
    let widget = type_symbol("Widget", mangled(KIT, "Widget"), class(false));
    let colors = type_symbol(
        "Colors",
        mangled(KIT, "Colors"),
        TypeKind::StringEnum {
            variants: vec![("Red".to_string(), "red".to_string())],
            doc: None,
        },
    );
    let string_enum = Type::StringEnum {
        mangled: mangled(KIT, "Colors"),
        package: Package(KIT.to_string()),
        name: "Colors".to_string(),
        member: None,
    };
    let number_enum = Type::NumberEnum {
        mangled: mangled(KIT, "Colors"),
        package: Package(KIT.to_string()),
        name: "Colors".to_string(),
        member: None,
    };
    let labelled = Type::Alias {
        mangled: mangled(KIT, "Shape"),
        package: Package(KIT.to_string()),
        name: "Shape".to_string(),
        args: Vec::new(),
        ty: Box::new(Type::Number),
    };
    for (ty, wrong) in [
        (reference(interface_ref, "Shape"), None),
        (reference(class_ref, "Widget"), None),
        (string_enum, None),
        (
            reference(class_ref, "Shape"),
            Some(
                "names `@acme/kit#Shape` as a class, but the type `Shape` of `@acme/kit` is an interface",
            ),
        ),
        (
            reference(interface_ref, "Widget"),
            Some(
                "names `@acme/kit#Widget` as an interface, but the type `Widget` of `@acme/kit` is a class",
            ),
        ),
        (
            reference(alias_ref, "Shape"),
            Some(
                "names `@acme/kit#Shape` as an alias, but the type `Shape` of `@acme/kit` is an interface",
            ),
        ),
        (
            labelled,
            Some(
                "names `@acme/kit#Shape` as an alias, but the type `Shape` of `@acme/kit` is an interface",
            ),
        ),
        (
            number_enum,
            Some(
                "names `@acme/kit#Colors` as a numeric enum, but the type `Colors` of `@acme/kit` is a string enum",
            ),
        ),
        (
            reference(interface_ref, "Colors"),
            Some(
                "names `@acme/kit#Colors` as an interface, but the type `Colors` of `@acme/kit` is a string enum",
            ),
        ),
    ] {
        // `(Shape | X)[]`: the reference within a value's type.
        let held = Type::Array(Box::new(Type::union(vec![Type::String, ty.clone()])));
        let declaration = kit(
            vec![constant("v", mangled(KIT, "v"), held)],
            vec![shape.clone(), widget.clone(), colors.clone()],
        );
        let found = infer_with(
            "import * as kit from \"@acme/kit\";\nconsole.log(kit.v);\n",
            vec![declaration],
        );
        match wrong {
            None => assert!(found.is_ok(), "{ty:?}: {found:?}"),
            Some(message) => assert_eq!(
                found,
                Err(malformed(&format!(
                    "the value `v` of `@acme/kit` {message}"
                ))),
                "{ty:?}"
            ),
        }
    }
}

#[test]
fn a_wrong_reference_in_a_namespace_or_a_method_is_found_too() {
    let num = type_symbol("Num", mangled(KIT, "Num"), alias(Type::Number));
    let method = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: vec![Param::new("n", reference(interface_ref, "Num"))],
        ret: Type::Void,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut takes = interface(&[]);
    if let TypeKind::Interface { methods, .. } = &mut takes {
        methods.insert("take".to_string(), method);
    }
    let declaration = kit(
        Vec::new(),
        vec![
            num.clone(),
            type_symbol("Taker", mangled(KIT, "Taker"), takes),
        ],
    );
    assert_eq!(
        infer_with("console.log(1);\n", vec![declaration]),
        Err(malformed(
            "the type `Taker` of `@acme/kit` names `@acme/kit#Num` as an interface, but the type `Num` of `@acme/kit` is an alias"
        ))
    );
    let mut spaced = kit(Vec::new(), vec![num]);
    spaced.namespaces.insert(
        "Outer".to_string(),
        NamespaceSymbol {
            name: "Outer".to_string(),
            mangled_prefix: mangled(KIT, "Outer"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::from([(
                "v".to_string(),
                constant("v", mangled(KIT, "Outer#v"), reference(class_ref, "Num")),
            )]),
            types: BTreeMap::new(),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    assert_eq!(
        infer_with("console.log(1);\n", vec![spaced]),
        Err(malformed(
            "the value `Outer.v` of `@acme/kit` names `@acme/kit#Num` as a class, but the type `Num` of `@acme/kit` is an alias"
        ))
    );
}

#[test]
fn a_classs_parent_may_not_be_a_class_of_the_package_being_compiled() {
    // A dependency's class `K` whose parent is `main#A`, the name the
    // script's own class `A` takes: the lowering would find the script's
    // class as `K`'s base (I-081).
    let with_parent = |parent: MangledName| {
        let mut k = class(false);
        if let TypeKind::Class { extends, .. } = &mut k {
            *extends = Some(submilli_front_end::ClassExtends {
                parent,
                args: Vec::new(),
            });
        }
        kit(
            Vec::new(),
            vec![
                type_symbol("Base", mangled(KIT, "Base"), class(false)),
                type_symbol("K", mangled(KIT, "K"), k),
            ],
        )
    };
    let source = "import { K } from \"@acme/kit\";\nclass A { a = 1; }\nclass B extends K {}\nconsole.log(new B().x, new A().a);\n";
    assert_eq!(
        infer_with(source, vec![with_parent(mangled("main", "A"))]),
        Err(malformed(
            "the type `K` of `@acme/kit` names `main#A`, a type of the package being compiled (`main`)"
        ))
    );
    assert_eq!(
        infer_with(source, vec![with_parent(mangled(KIT, "Base"))]),
        Ok(Vec::new())
    );
}
