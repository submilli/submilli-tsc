//! The check of a caller's declarations on what the API tests cannot
//! reach (`tests/malformed_declarations.rs` holds each form through
//! inference): the runtime's own declarations, a test's modules, and the
//! bounds of the walks.

use std::time::{Duration, Instant};

use submilli_front_end::compiler_limits::MAX_TYPE_DEPTH;
use submilli_front_end::{
    DefaultValue, FileId, GenericParameters, MangledName, ModulePath, PackageDeclaration, Param,
    Span, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol, mangle,
};

use super::check_well_formed;
use crate::global_scope::RuntimeDeclarations;
use crate::typechecker::infer::check_declaration_types;

const KIT: &str = "@acme/kit";

fn function(name: &str, mangled_name: MangledName, params: Vec<Param>) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params,
            ret: Type::Number,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    }
}

fn alias(name: &str, ty: Type) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangle::package_symbol(KIT, name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Alias {
            generics: GenericParameters::default(),
            ty,
            doc: None,
        },
        type_only: false,
    }
}

fn malformed(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!(
            "malformed package declaration: {message}{}",
            " (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)"
        ),
    }
}

#[test]
fn the_runtimes_declarations_are_well_formed() {
    // As the API's `compile` entry points and the command line infer
    // with them, and as type-only packages of a package's compile.
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    assert_eq!(check_well_formed("main", &packages, &[], &[]), Ok(()));
    assert_eq!(
        check_well_formed("@acme/app", &packages[..1], &packages[1..], &[]),
        Ok(())
    );
}

#[test]
fn a_tests_modules_may_share_a_declaration_and_not_a_name() {
    // The modules `util` and `a/b` of the owner `@acme/kit`, the first
    // re-exporting the second's `inner` (a module's export keeps its
    // declaration's mangled name).
    let inner = |params| {
        function(
            "inner",
            mangle::package_module_symbol(KIT, "a/b", "inner"),
            params,
        )
    };
    let module = |params| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .values
            .insert("inner".to_string(), inner(params));
        declaration
    };
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let (util, nested) = (ModulePath::from("util"), ModulePath::from("a/b"));
    let shared = (module(Vec::new()), module(Vec::new()));
    assert_eq!(
        check_well_formed(
            "main",
            &packages,
            &[],
            &[(&nested, &shared.0), (&util, &shared.1)]
        ),
        Ok(())
    );
    let apart = (
        module(Vec::new()),
        module(vec![Param::new("n", Type::Number)]),
    );
    assert_eq!(
        check_well_formed(
            "main",
            &packages,
            &[],
            &[(&nested, &apart.0), (&util, &apart.1)]
        ),
        Err(malformed(
            "the value `inner` of `@acme/kit`'s module `a/b` and the value `inner` of `@acme/kit`'s module `util` are two declarations of one mangled name, `mod:@acme/kit#a/b#inner`"
        ))
    );
    // A test's module is checked against the compiled package's names too.
    let mut taking = module(Vec::new());
    taking
        .runtime_generics
        .insert(mangle::package_symbol("main", "f"));
    assert_eq!(
        check_well_formed("main", &packages, &[], &[(&util, &taking)]),
        Err(malformed(
            "`@acme/kit`'s module `util` lists `main#f` in its `runtime_generics`, a name of the package being compiled (`main`)"
        ))
    );
}

#[test]
fn a_scope_of_many_declarations_is_checked_in_linear_time() {
    // 40,000 functions (each with a NaN default, which the derived
    // equality finds unequal to itself), each under a second key with
    // the same declaration, and 40,000 aliases that each name the next
    // and are copied into `runtime_types`: every comparison and walk is
    // over one declaration.
    const COUNT: usize = 40_000;
    let mut declaration = PackageDeclaration::with_package(KIT);
    let mut omitted = Param::new("n", Type::Number);
    omitted.optional = true;
    omitted.default = Some(DefaultValue::OmittedNumber {
        omitted: 0.0,
        undefined: f64::NAN,
    });
    for index in 0..COUNT {
        let name = format!("f{index}");
        let value = function(
            &name,
            mangle::package_symbol(KIT, &name),
            vec![omitted.clone()],
        );
        declaration.values.insert(name.clone(), value.clone());
        declaration.values.insert(format!("again{index}"), value);
        let next = format!("A{}", index.saturating_add(1));
        let symbol = alias(
            &format!("A{index}"),
            Type::AliasRef {
                mangled: mangle::package_symbol(KIT, &next),
                package: submilli_front_end::Package(KIT.to_string()),
                name: next,
                args: Vec::new(),
            },
        );
        declaration
            .runtime_types
            .insert(symbol.mangled_name.to_string(), symbol.clone());
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    check_declaration_types([&declaration]).unwrap();
    let started = Instant::now();
    assert_eq!(check_well_formed("main", &[&declaration], &[], &[]), Ok(()));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
}

#[test]
fn a_duplicate_as_deep_as_the_type_limits_is_compared_on_the_compile_stack() {
    // One alias of an array type as deep as a type may be, under two keys:
    // the same declaration, and then one whose deepest element differs,
    // which the derived equality and the `Debug` forms walk whole.
    let deep = |leaf: Type| {
        let depth = usize::try_from(MAX_TYPE_DEPTH).unwrap().saturating_sub(1);
        (0..depth).fold(leaf, |inner, _| Type::Array(Box::new(inner)))
    };
    let declaration = |second_leaf: Type| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .types
            .insert("D".to_string(), alias("D", deep(Type::Number)));
        let mut again = alias("D", deep(second_leaf));
        again.name = "E".to_string();
        declaration.types.insert("E".to_string(), again);
        declaration
    };
    let (same, apart) = (declaration(Type::Number), declaration(Type::String));
    let results = crate::compile_thread::run("submilli-tsc-test", || {
        check_declaration_types([&same, &apart]).unwrap();
        (
            check_well_formed("main", &[&same], &[], &[]),
            check_well_formed("main", &[&apart], &[], &[]),
        )
    })
    .unwrap();
    assert_eq!(results.0, Ok(()));
    assert_eq!(
        results.1,
        Err(malformed(
            "the type `D` of `@acme/kit` and the type `E` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#D`"
        ))
    );
}

/// `InterfaceRef` of `@acme/kit#Num`, an alias: a reference of the wrong
/// kind.
fn wrong() -> Type {
    Type::InterfaceRef {
        mangled: mangle::package_symbol(KIT, "Num"),
        package: submilli_front_end::Package(KIT.to_string()),
        name: "Num".to_string(),
        args: Vec::new(),
    }
}

fn generics_holding(ty: Type, default: bool) -> GenericParameters {
    let mut generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    if default {
        generics.defaults.insert("T".to_string(), ty);
    } else {
        generics.constraints.insert("T".to_string(), ty);
    }
    generics
}

fn predicate(ty: Type) -> Option<submilli_front_end::TypePredicate> {
    Some(submilli_front_end::TypePredicate {
        parameter_index: 0,
        asserted_type: ty,
        kind: submilli_front_end::PredicateKind::Guard,
        subject: submilli_front_end::PredicateSubject::Parameter,
    })
}

fn method(params: Vec<Param>, ret: Type) -> submilli_front_end::MethodSig {
    submilli_front_end::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    }
}

/// Every place of a value's declaration that holds a type.
fn value_holders() -> Vec<(&'static str, ValueKind)> {
    let function = |generics, params, ret, type_predicate, overloads| ValueKind::Function {
        overloads,
        generics,
        params,
        ret,
        type_predicate,
        doc: None,
    };
    let none = GenericParameters::default;
    let overload = |generics, params, ret, predicate| submilli_front_end::MethodOverload {
        generics,
        params,
        ret,
        predicate,
    };
    vec![
        (
            "a parameter",
            function(
                none(),
                vec![Param::new("x", wrong())],
                Type::Void,
                None,
                Vec::new(),
            ),
        ),
        (
            "a result",
            function(none(), Vec::new(), wrong(), None, Vec::new()),
        ),
        (
            "a predicate",
            function(
                none(),
                vec![Param::new("x", Type::Unknown)],
                Type::Boolean,
                predicate(wrong()),
                Vec::new(),
            ),
        ),
        (
            "a bound",
            function(
                generics_holding(wrong(), false),
                Vec::new(),
                Type::Void,
                None,
                Vec::new(),
            ),
        ),
        (
            "a default",
            function(
                generics_holding(wrong(), true),
                Vec::new(),
                Type::Void,
                None,
                Vec::new(),
            ),
        ),
        (
            "an overload's bound",
            function(
                none(),
                Vec::new(),
                Type::Void,
                None,
                vec![overload(
                    generics_holding(wrong(), false),
                    Vec::new(),
                    Type::Void,
                    None,
                )],
            ),
        ),
        (
            "an overload's parameter",
            function(
                none(),
                Vec::new(),
                Type::Void,
                None,
                vec![overload(
                    none(),
                    vec![Param::new("x", wrong())],
                    Type::Void,
                    None,
                )],
            ),
        ),
        (
            "an overload's result",
            function(
                none(),
                Vec::new(),
                Type::Void,
                None,
                vec![overload(none(), Vec::new(), wrong(), None)],
            ),
        ),
        (
            "an overload's predicate",
            function(
                none(),
                Vec::new(),
                Type::Void,
                None,
                vec![overload(
                    none(),
                    vec![Param::new("x", Type::Unknown)],
                    Type::Boolean,
                    predicate(wrong()),
                )],
            ),
        ),
        (
            "a variable",
            ValueKind::Let {
                ty: wrong(),
                doc: None,
            },
        ),
        (
            "a constant",
            ValueKind::Const {
                ty: wrong(),
                doc: None,
            },
        ),
    ]
}

/// Every place of a type's declaration that holds a type.
fn type_holders() -> Vec<(&'static str, TypeKind)> {
    use submilli_front_end::{
        AccessorSig, ClassExtends, Dispatch, FieldSig, IndexSignature, PropertySig,
        StaticAccessorSig, Visibility,
    };
    let interface = |change: &dyn Fn(&mut TypeKind)| {
        let mut kind = TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: std::collections::BTreeMap::new(),
            properties: std::collections::BTreeMap::new(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        };
        change(&mut kind);
        kind
    };
    let class = |change: &dyn Fn(&mut TypeKind)| {
        let mut kind = TypeKind::Class {
            abstract_class: false,
            generics: GenericParameters::default(),
            fields: std::collections::BTreeMap::new(),
            narrowing_checks: std::collections::BTreeMap::new(),
            methods: std::collections::BTreeMap::new(),
            method_visibility: std::collections::BTreeMap::new(),
            accessors: Vec::new(),
            constructor: Vec::new(),
            constructor_visibility: Visibility::Public,
            statics: std::collections::BTreeMap::new(),
            static_visibility: std::collections::BTreeMap::new(),
            static_fields: std::collections::BTreeMap::new(),
            static_accessors: Vec::new(),
            extends: None,
            implements: Vec::new(),
            doc: None,
        };
        change(&mut kind);
        kind
    };
    let index = |key: Type, value: Type| IndexSignature {
        string_keyof_includes_number: false,
        key: Box::new(key),
        value: Box::new(value),
        readonly: false,
    };
    let field = || FieldSig {
        ty: wrong(),
        visibility: Visibility::Public,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        private_name: false,
        inherited_from: None,
        doc: None,
    };
    let getter = || AccessorSig::Getter {
        name: "g".to_string(),
        ret_ty: wrong(),
        private_name: false,
        abstract_member: false,
    };
    let setter = || AccessorSig::Setter {
        name: "s".to_string(),
        param: Param::new("v", wrong()),
        private_name: false,
        abstract_member: false,
    };
    let named = |name: &str| name.to_string();
    vec![
        (
            "an interface's bound",
            interface(&|kind| {
                if let TypeKind::Interface { generics, .. } = kind {
                    *generics = generics_holding(wrong(), false)
                }
            }),
        ),
        (
            "an interface's base",
            interface(&|kind| {
                if let TypeKind::Interface { extends, .. } = kind {
                    extends.push(wrong())
                }
            }),
        ),
        (
            "a method",
            interface(&|kind| {
                if let TypeKind::Interface { methods, .. } = kind {
                    methods.insert(named("m"), method(Vec::new(), wrong()));
                }
            }),
        ),
        (
            "a call signature",
            interface(&|kind| {
                if let TypeKind::Interface { call, .. } = kind {
                    *call = Some(method(Vec::new(), wrong()))
                }
            }),
        ),
        (
            "a construct signature",
            interface(&|kind| {
                if let TypeKind::Interface { construct, .. } = kind {
                    *construct = Some(method(vec![Param::new("x", wrong())], Type::Void))
                }
            }),
        ),
        (
            "a property",
            interface(&|kind| {
                if let TypeKind::Interface { properties, .. } = kind {
                    properties.insert(
                        named("p"),
                        PropertySig {
                            ty: wrong(),
                            readonly: false,
                            optional: false,
                            intrinsic: false,
                            doc: None,
                        },
                    );
                }
            }),
        ),
        (
            "an index's key",
            interface(&|kind| {
                if let TypeKind::Interface { index: slot, .. } = kind {
                    *slot = Some(index(wrong(), Type::Number))
                }
            }),
        ),
        (
            "an index's value",
            interface(&|kind| {
                if let TypeKind::Interface { index: slot, .. } = kind {
                    *slot = Some(index(Type::String, wrong()))
                }
            }),
        ),
        (
            "another index",
            interface(&|kind| {
                if let TypeKind::Interface { more_indexes, .. } = kind {
                    more_indexes.push(index(Type::Number, wrong()))
                }
            }),
        ),
        (
            "an alias's body",
            TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: wrong(),
                doc: None,
            },
        ),
        (
            "an alias's bound",
            TypeKind::Alias {
                generics: generics_holding(wrong(), false),
                ty: Type::Number,
                doc: None,
            },
        ),
        (
            "a class's bound",
            class(&|kind| {
                if let TypeKind::Class { generics, .. } = kind {
                    *generics = generics_holding(wrong(), true)
                }
            }),
        ),
        (
            "a field",
            class(&|kind| {
                if let TypeKind::Class { fields, .. } = kind {
                    fields.insert(named("f"), field());
                }
            }),
        ),
        (
            "a static field",
            class(&|kind| {
                if let TypeKind::Class { static_fields, .. } = kind {
                    static_fields.insert(named("f"), field());
                }
            }),
        ),
        (
            "a class's method",
            class(&|kind| {
                if let TypeKind::Class { methods, .. } = kind {
                    methods.insert(named("m"), method(Vec::new(), wrong()));
                }
            }),
        ),
        (
            "a static method",
            class(&|kind| {
                if let TypeKind::Class { statics, .. } = kind {
                    statics.insert(named("m"), method(Vec::new(), wrong()));
                }
            }),
        ),
        (
            "a getter",
            class(&|kind| {
                if let TypeKind::Class { accessors, .. } = kind {
                    accessors.push(getter())
                }
            }),
        ),
        (
            "a setter",
            class(&|kind| {
                if let TypeKind::Class { accessors, .. } = kind {
                    accessors.push(setter())
                }
            }),
        ),
        (
            "a static accessor",
            class(&|kind| {
                if let TypeKind::Class {
                    static_accessors, ..
                } = kind
                {
                    static_accessors.push(StaticAccessorSig {
                        accessor: setter(),
                        function: mangle::package_symbol(KIT, "C#static#@set:s"),
                        visibility: Visibility::Public,
                        inherited_from: None,
                        reads_this: false,
                        doc: None,
                    });
                }
            }),
        ),
        (
            "a constructor's parameter",
            class(&|kind| {
                if let TypeKind::Class { constructor, .. } = kind {
                    constructor.push(Param::new("x", wrong()))
                }
            }),
        ),
        (
            "a base's argument",
            class(&|kind| {
                if let TypeKind::Class { extends, .. } = kind {
                    *extends = Some(ClassExtends {
                        parent: mangle::package_symbol(KIT, "Base"),
                        args: vec![wrong()],
                    });
                }
            }),
        ),
    ]
}

#[test]
fn a_wrong_reference_is_found_wherever_a_declaration_holds_a_type() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let with = |change: &dyn Fn(&mut PackageDeclaration)| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .types
            .insert("Num".to_string(), alias("Num", Type::Number));
        change(&mut declaration);
        declaration
    };
    let check = |declaration: &PackageDeclaration| {
        let mut all = packages.clone();
        all.push(declaration);
        check_well_formed("main", &all, &[], &[])
    };
    let names =
        "names `@acme/kit#Num` as an interface, but the type `Num` of `@acme/kit` is an alias";
    for (place, kind) in value_holders() {
        let declaration = with(&|declaration| {
            declaration.values.insert(
                "v".to_string(),
                ValueSymbol {
                    kind: kind.clone(),
                    ..function("v", mangle::package_symbol(KIT, "v"), Vec::new())
                },
            );
        });
        assert_eq!(
            check(&declaration),
            Err(malformed(&format!("the value `v` of `@acme/kit` {names}"))),
            "{place}"
        );
    }
    for (place, kind) in type_holders() {
        let declaration = with(&|declaration| {
            declaration.types.insert(
                "H".to_string(),
                TypeSymbol {
                    kind: kind.clone(),
                    ..alias("H", Type::Number)
                },
            );
        });
        assert_eq!(
            check(&declaration),
            Err(malformed(&format!("the type `H` of `@acme/kit` {names}"))),
            "{place}"
        );
    }
    // Within a namespace's namespace: a type and a value, by their path.
    let nested = |inner_types: Vec<(&str, TypeSymbol)>, inner_values: Vec<(&str, ValueSymbol)>| {
        let namespace =
            |name: &str, namespaces, types, values| submilli_front_end::NamespaceSymbol {
                name: name.to_string(),
                mangled_prefix: mangle::package_symbol(KIT, name),
                declaration_span: Span::at(FileId(0)),
                values,
                types,
                namespaces,
                doc: None,
            };
        let inner = namespace(
            "Inner",
            std::collections::BTreeMap::new(),
            inner_types
                .into_iter()
                .map(|(key, symbol)| (key.to_string(), symbol))
                .collect(),
            inner_values
                .into_iter()
                .map(|(key, symbol)| (key.to_string(), symbol))
                .collect(),
        );
        let outer = namespace(
            "Outer",
            std::collections::BTreeMap::from([("Inner".to_string(), inner)]),
            std::collections::BTreeMap::new(),
            std::collections::BTreeMap::new(),
        );
        with(&|declaration| {
            declaration
                .namespaces
                .insert("Outer".to_string(), outer.clone());
        })
    };
    assert_eq!(
        check(&nested(vec![("T", alias("T", wrong()))], Vec::new())),
        Err(malformed(&format!(
            "the type `Outer.Inner.T` of `@acme/kit` {names}"
        )))
    );
    // A nested type under the alias's own mangled name, declared otherwise.
    assert_eq!(
        check(&nested(
            vec![("Num", alias("Num", Type::String))],
            Vec::new()
        )),
        Err(malformed(
            "the type `Num` of `@acme/kit` and the type `Outer.Inner.Num` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#Num`"
        ))
    );
    // The same declaration mirrored there is one.
    assert_eq!(
        check(&nested(
            vec![("Num", alias("Num", Type::Number))],
            Vec::new()
        )),
        Ok(())
    );
    let value = constant_of("v", wrong());
    assert_eq!(
        check(&nested(Vec::new(), vec![("v", value)])),
        Err(malformed(&format!(
            "the value `Outer.Inner.v` of `@acme/kit` {names}"
        )))
    );
}

fn constant_of(name: &str, ty: Type) -> ValueSymbol {
    ValueSymbol {
        kind: ValueKind::Const { ty, doc: None },
        ..function(name, mangle::package_symbol(KIT, name), Vec::new())
    }
}

#[test]
fn no_runtime_table_or_namespace_takes_a_name_of_the_compiled_package() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let taken = mangle::package_symbol("main", "f");
    let check = |declaration: &PackageDeclaration| {
        let mut all = packages.clone();
        all.push(declaration);
        check_well_formed("main", &all, &[], &[])
    };
    let message = |table: &str| {
        malformed(&format!(
            "`@acme/kit` lists `main#f` in its `{table}`, a name of the package being compiled (`main`)"
        ))
    };
    let runtime_function = submilli_front_end::package_declaration::RuntimeFunction {
        params: Vec::new(),
        ret: Type::Void,
        has_rest: false,
        generic_count: 0,
    };
    let mut functions = PackageDeclaration::with_package(KIT);
    functions
        .runtime_functions
        .insert(taken.clone(), runtime_function.clone());
    assert_eq!(check(&functions), Err(message("runtime_functions")));
    let mut globals = PackageDeclaration::with_package(KIT);
    globals.runtime_globals.insert(taken.clone(), Type::Number);
    assert_eq!(check(&globals), Err(message("runtime_globals")));
    let mut generics = PackageDeclaration::with_package(KIT);
    generics.runtime_generics.insert(taken.clone());
    assert_eq!(check(&generics), Err(message("runtime_generics")));
    let mut caches = PackageDeclaration::with_package(KIT);
    caches.closure_caches.insert(taken);
    assert_eq!(check(&caches), Err(message("closure_caches")));
    // Each table under the package's own names.
    let own = mangle::package_symbol(KIT, "f");
    let mut well_formed = PackageDeclaration::with_package(KIT);
    well_formed
        .runtime_functions
        .insert(own.clone(), runtime_function);
    well_formed
        .runtime_globals
        .insert(own.clone(), Type::Number);
    well_formed.runtime_generics.insert(own.clone());
    well_formed.closure_caches.insert(own);
    assert_eq!(check(&well_formed), Ok(()));
    // A namespace's namespace under a name of the compiled package.
    let namespace =
        |name: &str, prefix: MangledName, namespaces| submilli_front_end::NamespaceSymbol {
            name: name.to_string(),
            mangled_prefix: prefix,
            declaration_span: Span::at(FileId(0)),
            values: std::collections::BTreeMap::new(),
            types: std::collections::BTreeMap::new(),
            namespaces,
            doc: None,
        };
    let mut spaced = PackageDeclaration::with_package(KIT);
    spaced.namespaces.insert(
        "Outer".to_string(),
        namespace(
            "Outer",
            mangle::package_symbol(KIT, "Outer"),
            std::collections::BTreeMap::from([(
                "Inner".to_string(),
                namespace(
                    "Inner",
                    mangle::package_module_symbol("main", "m", "Inner"),
                    std::collections::BTreeMap::new(),
                ),
            )]),
        ),
    );
    assert_eq!(
        check(&spaced),
        Err(malformed(
            "`@acme/kit` declares the namespace `Inner` under `mod:main#m#Inner`, a name of the package being compiled (`main`)"
        ))
    );
}

/// The type `name` of `package`, of the kind `kind`.
fn type_of(package: &str, name: &str, kind: TypeKind) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangle::package_symbol(package, name),
        declaration_span: Span::at(FileId(0)),
        kind,
        type_only: false,
    }
}

/// A class of no member but `change`'s.
fn class_kind(change: &dyn Fn(&mut TypeKind)) -> TypeKind {
    let mut kind = TypeKind::Class {
        abstract_class: false,
        generics: GenericParameters::default(),
        fields: std::collections::BTreeMap::new(),
        narrowing_checks: std::collections::BTreeMap::new(),
        methods: std::collections::BTreeMap::new(),
        method_visibility: std::collections::BTreeMap::new(),
        accessors: Vec::new(),
        constructor: Vec::new(),
        constructor_visibility: submilli_front_end::Visibility::Public,
        statics: std::collections::BTreeMap::new(),
        static_visibility: std::collections::BTreeMap::new(),
        static_fields: std::collections::BTreeMap::new(),
        static_accessors: Vec::new(),
        extends: None,
        implements: Vec::new(),
        doc: None,
    };
    change(&mut kind);
    kind
}

/// A class of the static method `name`.
fn class_with_static(name: &str) -> TypeKind {
    class_kind(&|kind| {
        if let TypeKind::Class { statics, .. } = kind {
            statics.insert(name.to_string(), method(Vec::new(), Type::Void));
        }
    })
}

/// Checks the runtime's packages and `declarations` for a compile of
/// `main`.
fn check_beside_runtime(
    declarations: &[&PackageDeclaration],
) -> Result<(), submilli_front_end::compiler_error::CompilerFailure> {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend_from_slice(declarations);
    check_well_formed("main", &packages, &[], &[])
}

#[test]
fn a_runtime_copy_met_first_leaves_the_full_declarations_compared_in_whole() {
    let shared = "@acme/shared";
    let with = |package: &str, kind: TypeKind, runtime: bool| {
        let mut declaration = PackageDeclaration::with_package(package);
        let mut symbol = type_of(shared, "W", kind);
        symbol.name = "W".to_string();
        if runtime {
            declaration
                .runtime_types
                .insert(symbol.mangled_name.as_str().to_string(), symbol);
        } else {
            declaration.types.insert("W".to_string(), symbol);
        }
        declaration
    };
    let copy = with("@acme/a", class_kind(&|_| {}), true);
    // Two full declarations of other statics, after a copy without any.
    let make = with("@acme/b", class_with_static("make"), false);
    let build = with("@acme/c", class_with_static("build"), false);
    assert_eq!(
        check_beside_runtime(&[&copy, &make, &build]),
        Err(malformed(
            "the type `W` of `@acme/b` and the type `W` of `@acme/c` are two declarations of one mangled name, `@acme/shared#W`"
        ))
    );
    // The same statics: one declaration, and its copy.
    let made = with("@acme/c", class_with_static("make"), false);
    assert_eq!(check_beside_runtime(&[&copy, &make, &made]), Ok(()));
    // A copy of another instance, before or after the full declaration.
    let other = with(
        "@acme/a",
        class_kind(&|kind| {
            if let TypeKind::Class { constructor, .. } = kind {
                constructor.push(Param::new("x", Type::Number));
            }
        }),
        true,
    );
    assert_eq!(
        check_beside_runtime(&[&other, &make]),
        Err(malformed(
            "the runtime type `W` of `@acme/a` and the type `W` of `@acme/b` are two declarations of one mangled name, `@acme/shared#W`"
        ))
    );
    let later = with(
        "@acme/z",
        class_kind(&|kind| {
            if let TypeKind::Class { constructor, .. } = kind {
                constructor.push(Param::new("x", Type::Number));
            }
        }),
        true,
    );
    assert_eq!(
        check_beside_runtime(&[&make, &later]),
        Err(malformed(
            "the type `W` of `@acme/b` and the runtime type `W` of `@acme/z` are two declarations of one mangled name, `@acme/shared#W`"
        ))
    );
    // A copy that differs in being abstract alone.
    let is_abstract = with(
        "@acme/a",
        class_kind(&|kind| {
            if let TypeKind::Class { abstract_class, .. } = kind {
                *abstract_class = true;
            }
        }),
        true,
    );
    assert_eq!(
        check_beside_runtime(&[&is_abstract, &make]),
        Err(malformed(
            "the runtime type `W` of `@acme/a` and the type `W` of `@acme/b` are two declarations of one mangled name, `@acme/shared#W`"
        ))
    );
    // Two copies of other instances.
    assert_eq!(
        check_beside_runtime(&[&copy, &later]),
        Err(malformed(
            "the runtime type `W` of `@acme/a` and the runtime type `W` of `@acme/z` are two declarations of one mangled name, `@acme/shared#W`"
        ))
    );
}

#[test]
fn the_check_reads_the_packages_the_scope_reads() {
    // `bad` gives `f`'s mangled name to `g` of other parameters.
    let bad = || {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let f = mangle::package_symbol(KIT, "f");
        declaration
            .values
            .insert("f".to_string(), function("f", f.clone(), Vec::new()));
        declaration.values.insert(
            "g".to_string(),
            function("g", f, vec![Param::new("x", Type::Number)]),
        );
        declaration
    };
    let good = PackageDeclaration::with_package(KIT);
    let rejected = Err(malformed(
        "the value `f` of `@acme/kit` and the value `g` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#f`",
    ));
    let runtime = RuntimeDeclarations::read().unwrap();
    let with = |direct: &[&PackageDeclaration], transitive: &[&PackageDeclaration]| {
        let mut packages = runtime.packages();
        packages.extend_from_slice(direct);
        check_well_formed("main", &packages, transitive, &[])
    };
    let bad = bad();
    // A later package of one name replaces an earlier one.
    assert_eq!(with(&[&bad, &good], &[]), Ok(()));
    assert_eq!(with(&[&good, &bad], &[]), rejected);
    // A transitive package of a direct one's name is not read; one of
    // another name is, type-only.
    assert_eq!(with(&[&good], &[&bad]), Ok(()));
    assert_eq!(with(&[], &[&bad]), rejected);
}

#[test]
fn a_classs_parent_and_interfaces_are_names_of_the_scope() {
    let with = |change: &dyn Fn(&mut TypeKind)| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .types
            .insert("Num".to_string(), alias("Num", Type::Number));
        declaration.types.insert(
            "Base".to_string(),
            type_of(KIT, "Base", class_kind(&|_| {})),
        );
        declaration
            .types
            .insert("K".to_string(), type_of(KIT, "K", class_kind(change)));
        declaration
    };
    let parent = |name: MangledName| {
        move |kind: &mut TypeKind| {
            if let TypeKind::Class { extends, .. } = kind {
                *extends = Some(submilli_front_end::ClassExtends {
                    parent: name.clone(),
                    args: Vec::new(),
                });
            }
        }
    };
    let implementing = |name: MangledName| {
        move |kind: &mut TypeKind| {
            if let TypeKind::Class { implements, .. } = kind {
                implements.push(name.clone());
            }
        }
    };
    let check = |change: &dyn Fn(&mut TypeKind)| check_beside_runtime(&[&with(change)]);
    // A class of the scope, or one no package declares (upstream's
    // failure where its metadata is recorded, I-048).
    assert_eq!(check(&parent(mangle::package_symbol(KIT, "Base"))), Ok(()));
    assert_eq!(check(&parent(mangle::prelude("Map"))), Ok(()));
    assert_eq!(check(&parent(mangle::package_symbol(KIT, "Gone"))), Ok(()));
    assert_eq!(
        check(&parent(mangle::package_symbol(KIT, "Num"))),
        Err(malformed(
            "the type `K` of `@acme/kit` names `@acme/kit#Num` as a class, but the type `Num` of `@acme/kit` is an alias"
        ))
    );
    assert_eq!(
        check(&parent(mangle::prelude("Console"))),
        Err(malformed(
            "the type `K` of `@acme/kit` names `submilli:prelude#Console` as a class, but the type `Console` of `submilli:prelude` is an interface"
        ))
    );
    for taken in [
        mangle::package_symbol("main", "A"),
        mangle::package_module_symbol("main", "m", "A"),
    ] {
        assert_eq!(
            check(&parent(taken.clone())),
            Err(malformed(&format!(
                "the type `K` of `@acme/kit` names `{}`, a type of the package being compiled (`main`)",
                taken.as_str()
            )))
        );
        assert_eq!(
            check(&implementing(taken.clone())),
            Err(malformed(&format!(
                "the type `K` of `@acme/kit` names `{}`, a type of the package being compiled (`main`)",
                taken.as_str()
            )))
        );
    }
    // TypeScript lets a class implement an interface or a class.
    for implemented in [
        mangle::prelude("Console"),
        mangle::package_symbol(KIT, "Base"),
        mangle::package_symbol(KIT, "Gone"),
    ] {
        assert_eq!(check(&implementing(implemented)), Ok(()));
    }
}

#[test]
fn a_defaults_constant_or_enum_member_is_a_name_of_the_scope() {
    let enums = |declaration: &mut PackageDeclaration| {
        declaration.types.insert(
            "Level".to_string(),
            type_of(
                KIT,
                "Level",
                TypeKind::NumberEnum {
                    variants: vec![("Low".to_string(), 0.0)],
                    doc: None,
                },
            ),
        );
        declaration.values.insert(
            "limit".to_string(),
            ValueSymbol {
                kind: ValueKind::Const {
                    ty: Type::Number,
                    doc: None,
                },
                ..function("limit", mangle::package_symbol(KIT, "limit"), Vec::new())
            },
        );
        declaration.values.insert(
            "count".to_string(),
            function("count", mangle::package_symbol(KIT, "count"), Vec::new()),
        );
    };
    let with_default = |default: DefaultValue| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        enums(&mut declaration);
        declaration.values.insert(
            "f".to_string(),
            function(
                "f",
                mangle::package_symbol(KIT, "f"),
                vec![Param::with_default("x", Type::Number, default)],
            ),
        );
        declaration
    };
    let check = |default: DefaultValue| check_beside_runtime(&[&with_default(default)]);
    let constant = |mangled: MangledName| DefaultValue::GlobalConst(mangled);
    let member = |mangled: MangledName, value| DefaultValue::EnumVariant {
        enum_mangled: mangled,
        variant: "Low".to_string(),
        value,
    };
    let number = || submilli_front_end::EnumVariantValue::Number(0.0);
    let text = || submilli_front_end::EnumVariantValue::String("low".to_string());
    assert_eq!(
        check(constant(mangle::package_symbol(KIT, "limit"))),
        Ok(())
    );
    assert_eq!(check(constant(mangle::package_symbol(KIT, "gone"))), Ok(()));
    assert_eq!(
        check(constant(mangle::package_symbol(KIT, "count"))),
        Err(malformed(
            "the value `f` of `@acme/kit` names `@acme/kit#count` as a constant, but the value `count` of `@acme/kit` is not one"
        ))
    );
    assert_eq!(
        check(constant(mangle::package_symbol("main", "limit"))),
        Err(malformed(
            "the value `f` of `@acme/kit` names `main#limit`, a value of the package being compiled (`main`)"
        ))
    );
    assert_eq!(
        check(member(mangle::package_symbol(KIT, "Level"), number())),
        Ok(())
    );
    assert_eq!(
        check(member(mangle::package_symbol(KIT, "Gone"), text())),
        Ok(())
    );
    assert_eq!(
        check(member(mangle::package_symbol(KIT, "Level"), text())),
        Err(malformed(
            "the value `f` of `@acme/kit` names `@acme/kit#Level` as a string enum, but the type `Level` of `@acme/kit` is a numeric enum"
        ))
    );
    assert_eq!(
        check(member(mangle::package_symbol("main", "E"), number())),
        Err(malformed(
            "the value `f` of `@acme/kit` names `main#E`, a type of the package being compiled (`main`)"
        ))
    );
}

#[test]
fn a_default_is_found_wherever_a_declaration_holds_a_parameter() {
    use submilli_front_end::{AccessorSig, MethodOverload, StaticAccessorSig, Visibility};
    let taken = || {
        Param::with_default(
            "x",
            Type::Number,
            DefaultValue::GlobalConst(mangle::package_symbol("main", "limit")),
        )
    };
    let overload = || MethodOverload {
        generics: GenericParameters::default(),
        params: vec![taken()],
        ret: Type::Void,
        predicate: None,
    };
    let with_overload = || {
        let mut signature = method(Vec::new(), Type::Void);
        signature.overloads.push(overload());
        signature
    };
    let interface = |change: &dyn Fn(&mut TypeKind)| {
        let mut kind = TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: std::collections::BTreeMap::new(),
            properties: std::collections::BTreeMap::new(),
            index: None,
            dispatch: submilli_front_end::Dispatch::VTable,
            doc: None,
        };
        change(&mut kind);
        kind
    };
    let setter = || AccessorSig::Setter {
        name: "s".to_string(),
        param: taken(),
        private_name: false,
        abstract_member: false,
    };
    let message = |what: &str| {
        malformed(&format!(
            "the {what} of `@acme/kit` names `main#limit`, a value of the package being compiled (`main`)"
        ))
    };
    let values = [
        ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: vec![taken()],
            ret: Type::Void,
            type_predicate: None,
            doc: None,
        },
        ValueKind::Function {
            overloads: vec![overload()],
            generics: GenericParameters::default(),
            params: Vec::new(),
            ret: Type::Void,
            type_predicate: None,
            doc: None,
        },
    ];
    for (place, kind) in values.into_iter().enumerate() {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration.values.insert(
            "v".to_string(),
            ValueSymbol {
                kind,
                ..function("v", mangle::package_symbol(KIT, "v"), Vec::new())
            },
        );
        assert_eq!(
            check_beside_runtime(&[&declaration]),
            Err(message("value `v`")),
            "{place}"
        );
    }
    let types = [
        (
            "a method",
            interface(&|kind| {
                if let TypeKind::Interface { methods, .. } = kind {
                    methods.insert("m".to_string(), method(vec![taken()], Type::Void));
                }
            }),
        ),
        (
            "a method's overload",
            interface(&|kind| {
                if let TypeKind::Interface { methods, .. } = kind {
                    methods.insert("m".to_string(), with_overload());
                }
            }),
        ),
        (
            "a call signature",
            interface(&|kind| {
                if let TypeKind::Interface { call, .. } = kind {
                    *call = Some(method(vec![taken()], Type::Void));
                }
            }),
        ),
        (
            "a construct signature",
            interface(&|kind| {
                if let TypeKind::Interface { construct, .. } = kind {
                    *construct = Some(with_overload());
                }
            }),
        ),
        (
            "a class's method",
            class_kind(&|kind| {
                if let TypeKind::Class { methods, .. } = kind {
                    methods.insert("m".to_string(), method(vec![taken()], Type::Void));
                }
            }),
        ),
        (
            "a static method",
            class_kind(&|kind| {
                if let TypeKind::Class { statics, .. } = kind {
                    statics.insert("m".to_string(), with_overload());
                }
            }),
        ),
        (
            "a setter",
            class_kind(&|kind| {
                if let TypeKind::Class { accessors, .. } = kind {
                    accessors.push(setter());
                }
            }),
        ),
        (
            "a static setter",
            class_kind(&|kind| {
                if let TypeKind::Class {
                    static_accessors, ..
                } = kind
                {
                    static_accessors.push(StaticAccessorSig {
                        accessor: setter(),
                        function: mangle::static_member(
                            &mangle::package_symbol(KIT, "H"),
                            "@set:s",
                        ),
                        visibility: Visibility::Public,
                        inherited_from: None,
                        reads_this: false,
                        doc: None,
                    });
                }
            }),
        ),
        (
            "a constructor",
            class_kind(&|kind| {
                if let TypeKind::Class { constructor, .. } = kind {
                    constructor.push(taken());
                }
            }),
        ),
    ];
    for (place, kind) in types {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .types
            .insert("H".to_string(), type_of(KIT, "H", kind));
        assert_eq!(
            check_beside_runtime(&[&declaration]),
            Err(message("type `H`")),
            "{place}"
        );
    }
}

#[test]
fn a_static_accessors_half_is_one_of_its_classs_statics() {
    use submilli_front_end::{AccessorSig, StaticAccessorSig, Visibility};
    let class = |function: MangledName, private_name: bool| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration.types.insert(
            "C".to_string(),
            type_of(
                KIT,
                "C",
                class_kind(&|kind| {
                    if let TypeKind::Class {
                        static_accessors, ..
                    } = kind
                    {
                        static_accessors.push(StaticAccessorSig {
                            accessor: AccessorSig::Getter {
                                name: "x".to_string(),
                                ret_ty: Type::Number,
                                private_name,
                                abstract_member: false,
                            },
                            function: function.clone(),
                            visibility: Visibility::Public,
                            inherited_from: None,
                            reads_this: false,
                            doc: None,
                        });
                    }
                }),
            ),
        );
        declaration
    };
    let own = mangle::static_member(&mangle::package_symbol(KIT, "C"), "@get:x");
    assert_eq!(check_beside_runtime(&[&class(own, false)]), Ok(()));
    let elsewhere = mangle::package_symbol(KIT, "x");
    assert_eq!(
        check_beside_runtime(&[&class(elsewhere.clone(), false)]),
        Err(malformed(
            "the type `C` of `@acme/kit` declares a half of its static accessor `x` as the function `@acme/kit#x`, which is none of its statics (`@acme/kit#C#static#…`)"
        ))
    );
    // A private name's half, which no consumer calls, is not read.
    assert_eq!(check_beside_runtime(&[&class(elsewhere, true)]), Ok(()));
}

#[test]
fn a_number_is_compared_by_the_contracts_equality_and_nan_alike() {
    // Two declarations of one name whose defaults are `0` and `-0`: the
    // contract's derived equality takes them as one (D-752); `NaN` is one
    // declaration with itself; `1` and `2` are two.
    let with = |defaults: [f64; 2]| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let f = mangle::package_symbol(KIT, "f");
        for (key, default) in ["f", "g"].into_iter().zip(defaults) {
            declaration.values.insert(
                key.to_string(),
                function(
                    key,
                    f.clone(),
                    vec![Param::with_default(
                        "x",
                        Type::Number,
                        DefaultValue::Number(default),
                    )],
                ),
            );
        }
        declaration
    };
    assert_eq!(check_beside_runtime(&[&with([0.0, -0.0])]), Ok(()));
    assert_eq!(check_beside_runtime(&[&with([f64::NAN, f64::NAN])]), Ok(()));
    assert_eq!(
        check_beside_runtime(&[&with([1.0, 2.0])]),
        Err(malformed(
            "the value `f` of `@acme/kit` and the value `g` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#f`"
        ))
    );
}

/// An interface of one index signature of the key `key`.
fn interface_keyed(key: Type) -> TypeKind {
    TypeKind::Interface {
        call: None,
        construct: None,
        extends: Vec::new(),
        more_indexes: Vec::new(),
        generics: GenericParameters::default(),
        methods: std::collections::BTreeMap::new(),
        properties: std::collections::BTreeMap::new(),
        index: Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(key),
            value: Box::new(Type::Number),
            readonly: false,
        }),
        dispatch: submilli_front_end::Dispatch::VTable,
        doc: None,
    }
}

/// `depth` arrays around `leaf`, built without recursion.
fn nested_arrays(depth: usize, leaf: Type) -> Type {
    (0..depth).fold(leaf, |inner, _| Type::Array(Box::new(inner)))
}

/// Takes `ty`'s nest of arrays apart without recursion (a deep `Box`
/// chain's drop recurses once per level).
fn unnest(mut ty: Type) {
    while let Type::Array(inner) = ty {
        ty = *inner;
    }
}

/// Takes apart the index keys of `declaration`'s interfaces.
fn unnest_keys(mut declaration: PackageDeclaration) {
    for symbol in declaration.types.values_mut() {
        if let TypeKind::Interface {
            index: Some(index), ..
        } = &mut symbol.kind
        {
            unnest(std::mem::replace(&mut *index.key, Type::Number));
        }
    }
}

#[test]
fn twins_whose_index_keys_are_beyond_the_type_limits_meet_the_limit_on_a_small_stack() {
    // Two declarations of one name are compared by recursion, so a key
    // beyond the limits under two keys is the preflight's limit failure
    // before the comparison (which upstream's walk measures since
    // submilli-front-end 0.8, SUB-2678). On a stack of 16 MB, which a comparison of
    // keys 200,000 deep overflows.
    let depth = 200_000;
    let limit = submilli_front_end::compiler_error::CompilerFailure::Limit {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!(
            "package `{KIT}` declares a type beyond a compiler limit: {}",
            submilli_front_end::type_size::TypeTooLarge::Depth
        ),
        help: vec!["rebuild the package with a compiler that enforces the same limits".into()],
    };
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let results = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn_scoped(scope, || {
                let twins = |leaves: [Type; 2]| {
                    let mut declaration = PackageDeclaration::with_package(KIT);
                    for (key, leaf) in ["I", "J"].into_iter().zip(leaves) {
                        let mut symbol = alias("I", Type::Number);
                        symbol.kind = interface_keyed(nested_arrays(depth, leaf));
                        declaration.types.insert(key.to_string(), symbol);
                    }
                    declaration
                };
                let check = |declaration: &PackageDeclaration| {
                    let mut all = packages.clone();
                    all.push(declaration);
                    check_declaration_types(all.iter().copied())?;
                    check_well_formed("main", &all, &[], &[])
                };
                let mut results = Vec::new();
                for leaves in [[Type::Number, Type::String], [Type::Number, Type::Number]] {
                    let declaration = twins(leaves);
                    results.push(check(&declaration));
                    unnest_keys(declaration);
                }
                // Within the limits, twins of other keys are two declarations.
                let mut shallow = PackageDeclaration::with_package(KIT);
                for (key, leaf) in [("I", Type::Number), ("J", Type::String)] {
                    let mut symbol = alias("I", Type::Number);
                    symbol.kind = interface_keyed(nested_arrays(8, leaf));
                    shallow.types.insert(key.to_string(), symbol);
                }
                results.push(check(&shallow));
                results
            })
            .unwrap()
            .join()
            .unwrap()
    });
    assert_eq!(
        results,
        [
            Err(limit.clone()),
            Err(limit),
            Err(malformed(
                "the type `I` of `@acme/kit` and the type `J` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#I`"
            )),
        ]
    );
}

#[test]
fn a_type_declared_only_as_a_runtime_copy_is_named_by_its_kind() {
    // `Secret` is in `runtime_types` alone: a reference to it is checked
    // against the copy.
    let with = |reference: Type| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let secret = alias("Secret", Type::Number);
        declaration
            .runtime_types
            .insert(secret.mangled_name.as_str().to_string(), secret);
        declaration.values.insert(
            "c".to_string(),
            ValueSymbol {
                kind: ValueKind::Const {
                    ty: reference,
                    doc: None,
                },
                ..function("c", mangle::package_symbol(KIT, "c"), Vec::new())
            },
        );
        declaration
    };
    let named = |interface: bool| {
        let (mangled, package, name, args) = (
            mangle::package_symbol(KIT, "Secret"),
            submilli_front_end::Package(KIT.to_string()),
            "Secret".to_string(),
            Vec::new(),
        );
        if interface {
            Type::InterfaceRef {
                mangled,
                package,
                name,
                args,
            }
        } else {
            Type::AliasRef {
                mangled,
                package,
                name,
                args,
            }
        }
    };
    assert_eq!(check_beside_runtime(&[&with(named(false))]), Ok(()));
    assert_eq!(
        check_beside_runtime(&[&with(named(true))]),
        Err(malformed(
            "the value `c` of `@acme/kit` names `@acme/kit#Secret` as an interface, but the runtime type `Secret` of `@acme/kit` is an alias"
        ))
    );
}

#[test]
fn the_type_of_a_hidden_classs_static_field_is_read_as_an_entrys() {
    // D-1368: the scope gives `Hidden` the field `s` at its global's type,
    // where no package exports the class.
    let with = |named: MangledName, is_exported: bool| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let secret = alias("Secret", Type::Number);
        let mut hidden = alias("Hidden", Type::Number);
        hidden.kind = class_kind(&|_| {});
        for symbol in [&secret, &hidden] {
            declaration
                .runtime_types
                .insert(symbol.mangled_name.as_str().to_string(), symbol.clone());
        }
        declaration.runtime_globals.insert(
            mangle::static_member(&hidden.mangled_name, "s"),
            Type::Array(Box::new(Type::InterfaceRef {
                mangled: named,
                package: submilli_front_end::Package(KIT.to_string()),
                name: "Secret".to_string(),
                args: Vec::new(),
            })),
        );
        if is_exported {
            declaration.types.insert("Hidden".to_string(), hidden);
        }
        declaration
    };
    let secret = mangle::package_symbol(KIT, "Secret");
    assert_eq!(
        check_beside_runtime(&[&with(secret.clone(), false)]),
        Err(malformed(
            "the global of the static field `s` of `@acme/kit#Hidden` of `@acme/kit` names `@acme/kit#Secret` as an interface, but the runtime type `Secret` of `@acme/kit` is an alias"
        ))
    );
    assert_eq!(
        check_beside_runtime(&[&with(mangle::package_symbol("main", "Q"), false)]),
        Err(malformed(
            "the global of the static field `s` of `@acme/kit#Hidden` of `@acme/kit` names `main#Q`, a type of the package being compiled (`main`)"
        ))
    );
    // A name no package declares is no malformation, and an exported class's
    // field is its entry's.
    assert_eq!(
        check_beside_runtime(&[&with(mangle::package_symbol(KIT, "Gone"), false)]),
        Ok(())
    );
    assert_eq!(check_beside_runtime(&[&with(secret, true)]), Ok(()));
}

// A variable's type, and a static field's, stand in no scope of a type
// parameter: one that names a parameter of its own (a generic function
// type's, a mapped type's key) is well formed, and one that names any other
// is found here, not by the typed AST's validator (I-1948).
#[test]
fn a_type_that_names_a_type_parameter_nothing_declares_is_malformed() {
    let named = |name: &str| Type::Array(Box::new(Type::TypeVar(name.to_string())));
    let generics = || GenericParameters {
        names: vec!["T".to_string()],
        ..GenericParameters::default()
    };
    let bound = Type::Function {
        generics: generics(),
        params: vec![named("T")],
        optional: 0,
        ret: Box::new(Type::TypeVar("T".to_string())),
        predicate: None,
        has_rest: false,
    };
    let missing = |what: &str| {
        Err(malformed(&format!(
            "{what} names the type parameter `T`, which nothing around it declares"
        )))
    };
    let constant = |ty: Type| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        declaration
            .values
            .insert("limit".to_string(), constant_of("limit", ty));
        declaration
    };
    assert_eq!(
        check_beside_runtime(&[&constant(named("T"))]),
        missing("the value `limit` of `@acme/kit`")
    );
    assert_eq!(check_beside_runtime(&[&constant(bound.clone())]), Ok(()));
    // A class's static field, whose class may declare the name (the field is
    // then `unknown`, as TypeScript has it), and a hidden class's global.
    let classed = |ty: &Type, own: bool, is_hidden: bool| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let mut class = alias("Base", Type::Number);
        class.kind = class_kind(&|kind| {
            let TypeKind::Class {
                generics: declared,
                static_fields,
                ..
            } = kind
            else {
                return;
            };
            if own {
                *declared = generics();
            }
            if !is_hidden {
                let field = submilli_front_end::FieldSig {
                    ty: ty.clone(),
                    visibility: submilli_front_end::Visibility::Public,
                    readonly: true,
                    optional: false,
                    method: false,
                    over_prototype: false,
                    abstract_property: false,
                    private_name: false,
                    inherited_from: None,
                    doc: None,
                };
                static_fields.insert("s".to_string(), field);
            }
        });
        if is_hidden {
            declaration
                .runtime_globals
                .insert(mangle::static_member(&class.mangled_name, "s"), ty.clone());
            declaration
                .runtime_types
                .insert(class.mangled_name.as_str().to_string(), class);
        } else {
            declaration.types.insert("Base".to_string(), class);
        }
        declaration
    };
    for (is_hidden, what) in [
        (false, "the type `Base` of `@acme/kit`"),
        (
            true,
            "the global of the static field `s` of `@acme/kit#Base` of `@acme/kit`",
        ),
    ] {
        let check = |ty: &Type, own: bool| check_beside_runtime(&[&classed(ty, own, is_hidden)]);
        assert_eq!(check(&named("T"), false), missing(what));
        assert_eq!(check(&named("T"), true), Ok(()), "{what}");
        assert_eq!(check(&bound, false), Ok(()), "{what}");
    }
}

#[test]
fn a_runtime_copy_of_what_is_no_class_is_the_whole_declaration() {
    // A copy of an interface or an alias is compared in whole with its
    // full declaration (a class's alone leaves out its statics).
    let with = |full: TypeKind, copy: TypeKind| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let mut symbol = alias("T", Type::Number);
        symbol.kind = full;
        declaration.types.insert("T".to_string(), symbol.clone());
        symbol.kind = copy;
        declaration
            .runtime_types
            .insert(symbol.mangled_name.as_str().to_string(), symbol);
        declaration
    };
    let keyed = |key| interface_keyed(key);
    let rejected = Err(malformed(
        "the type `T` of `@acme/kit` and the runtime type `T` of `@acme/kit` are two declarations of one mangled name, `@acme/kit#T`",
    ));
    assert_eq!(
        check_beside_runtime(&[&with(keyed(Type::String), keyed(Type::String))]),
        Ok(())
    );
    assert_eq!(
        check_beside_runtime(&[&with(keyed(Type::String), keyed(Type::Number))]),
        rejected
    );
    let aliased = |ty| TypeKind::Alias {
        generics: GenericParameters::default(),
        ty,
        doc: None,
    };
    assert_eq!(
        check_beside_runtime(&[&with(keyed(Type::String), aliased(Type::String))]),
        rejected
    );
    assert_eq!(
        check_beside_runtime(&[&with(aliased(Type::String), aliased(Type::Number))]),
        rejected
    );
}

#[test]
fn a_value_may_not_take_the_name_of_a_classs_static_or_a_closure_cache() {
    use submilli_front_end::{AccessorSig, FieldSig, StaticAccessorSig, Visibility};
    let class = mangle::package_symbol(KIT, "C");
    let accessor_half = mangle::static_member(&class, "@get:x");
    let with = |value: MangledName| {
        let mut declaration = PackageDeclaration::with_package(KIT);
        let kind = class_kind(&|kind| {
            if let TypeKind::Class {
                statics,
                static_fields,
                static_accessors,
                ..
            } = kind
            {
                statics.insert("s".to_string(), method(Vec::new(), Type::Void));
                static_fields.insert(
                    "n".to_string(),
                    FieldSig {
                        ty: Type::Number,
                        visibility: Visibility::Public,
                        readonly: false,
                        optional: false,
                        method: false,
                        over_prototype: false,
                        abstract_property: false,
                        private_name: false,
                        inherited_from: None,
                        doc: None,
                    },
                );
                static_accessors.push(StaticAccessorSig {
                    accessor: AccessorSig::Getter {
                        name: "x".to_string(),
                        ret_ty: Type::Number,
                        private_name: false,
                        abstract_member: false,
                    },
                    function: accessor_half.clone(),
                    visibility: Visibility::Public,
                    inherited_from: None,
                    reads_this: false,
                    doc: None,
                });
            }
        });
        // The class under two keys gives its names once.
        for key in ["C", "D"] {
            declaration
                .types
                .insert(key.to_string(), type_of(KIT, "C", kind.clone()));
        }
        declaration
            .closure_caches
            .insert(mangle::package_symbol(KIT, "a"));
        declaration
            .values
            .insert("g".to_string(), function("g", value, Vec::new()));
        declaration
    };
    let check = |value: MangledName| check_beside_runtime(&[&with(value)]);
    for (value, named) in [
        (
            mangle::static_member(&class, "s"),
            "the static `s` of the type `C` of `@acme/kit`",
        ),
        (
            mangle::static_member(&class, "n"),
            "the static `n` of the type `C` of `@acme/kit`",
        ),
        (
            accessor_half.clone(),
            "a half of the static accessor `x` of the type `C` of `@acme/kit`",
        ),
        (
            mangle::closure_cache(&mangle::package_symbol(KIT, "a")),
            "the closure cache of `@acme/kit#a`, which `@acme/kit` lists",
        ),
    ] {
        assert_eq!(
            check(value.clone()),
            Err(malformed(&format!(
                "the value `g` of `@acme/kit` is declared under `{}`, the name of {named}",
                value.as_str()
            )))
        );
    }
    // Names beside them.
    for value in [
        mangle::static_member(&class, "t"),
        mangle::package_symbol(KIT, "s"),
        mangle::package_symbol(KIT, "a"),
    ] {
        assert_eq!(check(value), Ok(()));
    }
}

/// A class whose one narrowing test is of an interface of the index key
/// `key` (moved in: a deep key's clone recurses).
fn class_narrowing_keyed(key: Type) -> TypeKind {
    let test = submilli_front_end::InterfaceNarrowingTest {
        index: Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(key),
            value: Box::new(Type::Number),
            readonly: false,
        }),
        more_indexes: Vec::new(),
        members: std::collections::BTreeMap::new(),
        methods: std::collections::BTreeSet::new(),
        call: None,
        non_shape_carriers: std::collections::BTreeSet::new(),
        shape_allowed: true,
        nullable: false,
        undefined: false,
    };
    let mut kind = class_kind(&|_| {});
    if let TypeKind::Class {
        narrowing_checks, ..
    } = &mut kind
    {
        narrowing_checks.insert(
            "f".to_string(),
            submilli_front_end::FieldNarrowingCheck {
                declaration: None,
                test: submilli_front_end::FieldNarrowingTest::Interface(test),
                minimal_test_target: None,
                message: String::new(),
            },
        );
    }
    kind
}

/// Takes apart every index key of `declaration`'s types and runtime types
/// (an interface's, a class's narrowing tests').
fn unnest_all_keys(mut declaration: PackageDeclaration) {
    let symbols = declaration
        .types
        .values_mut()
        .chain(declaration.runtime_types.values_mut());
    for symbol in symbols {
        match &mut symbol.kind {
            TypeKind::Interface {
                index: Some(index), ..
            } => unnest(std::mem::replace(&mut *index.key, Type::Number)),
            TypeKind::Class {
                narrowing_checks, ..
            } => {
                for check in narrowing_checks.values_mut() {
                    if let submilli_front_end::FieldNarrowingTest::Interface(
                        submilli_front_end::InterfaceNarrowingTest {
                            index: Some(index), ..
                        },
                    ) = &mut check.test
                    {
                        unnest(std::mem::replace(&mut *index.key, Type::Number));
                    }
                }
            }
            _ => {}
        }
    }
}

/// One declaration of twins under `@acme/kit#T`: the key `T`'s and the key
/// `U`'s, each of `shape` around a key nested `depth` deep, in
/// `runtime_types` where `copy`.
struct Twins {
    shape: fn(Type) -> TypeKind,
    first: (usize, bool),
    second: (usize, bool),
    /// The failure, else the twins are compared: the message of the two
    /// declarations.
    limited: bool,
    two: &'static str,
}

#[test]
fn every_comparison_of_twins_measures_both_keys_first_on_a_small_stack() {
    // Each comparison the check makes, of a key 200,000 levels deep that a
    // comparison by recursion overflows a 16 MB stack with, meets the
    // preflight's limit; the same twins of shallow keys are compared. A
    // package's types come before its runtime types.
    let deep = 200_000;
    let limit = Err(submilli_front_end::compiler_error::CompilerFailure::Limit {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!(
            "package `{KIT}` declares a type beyond a compiler limit: {}",
            submilli_front_end::type_size::TypeTooLarge::Depth
        ),
        help: vec!["rebuild the package with a compiler that enforces the same limits".into()],
    });
    let (full, copy) = (false, true);
    let both = "the type `T` of `@acme/kit` and the type `U` of `@acme/kit`";
    let full_first = "the type `T` of `@acme/kit` and the runtime type `U` of `@acme/kit`";
    let copy_first = "the type `U` of `@acme/kit` and the runtime type `T` of `@acme/kit`";
    let cases = [
        // A class's narrowing tests' keys.
        Twins {
            shape: class_narrowing_keyed,
            first: (deep, full),
            second: (deep, full),
            limited: true,
            two: both,
        },
        Twins {
            shape: class_narrowing_keyed,
            first: (8, full),
            second: (8, full),
            limited: false,
            two: both,
        },
        // A full declaration and a runtime copy (the other table's first).
        Twins {
            shape: interface_keyed,
            first: (deep, copy),
            second: (deep, full),
            limited: true,
            two: copy_first,
        },
        Twins {
            shape: interface_keyed,
            first: (8, copy),
            second: (8, full),
            limited: false,
            two: copy_first,
        },
        Twins {
            shape: interface_keyed,
            first: (1, full),
            second: (deep, copy),
            limited: true,
            two: full_first,
        },
        // The first's key deep, the second's shallow (the `Debug` form of
        // the first would be written in whole).
        Twins {
            shape: interface_keyed,
            first: (deep, full),
            second: (1, full),
            limited: true,
            two: both,
        },
        Twins {
            shape: interface_keyed,
            first: (8, full),
            second: (1, full),
            limited: false,
            two: both,
        },
        Twins {
            shape: interface_keyed,
            first: (deep, copy),
            second: (1, full),
            limited: true,
            two: copy_first,
        },
    ];
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let results = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn_scoped(scope, || {
                let mut results = Vec::new();
                for twins in &cases {
                    let mut declaration = PackageDeclaration::with_package(KIT);
                    for (key, (depth, copy), leaf) in [
                        ("T", twins.first, Type::Number),
                        ("U", twins.second, Type::String),
                    ] {
                        let mut symbol = alias("T", Type::Number);
                        symbol.name = key.to_string();
                        symbol.kind = (twins.shape)(nested_arrays(depth, leaf));
                        if copy {
                            declaration.runtime_types.insert(key.to_string(), symbol);
                        } else {
                            declaration.types.insert(key.to_string(), symbol);
                        }
                    }
                    let mut all = packages.clone();
                    all.push(&declaration);
                    // (As every caller of the check does, the preflight first.)
                    results.push(
                        check_declaration_types(all.iter().copied())
                            .and_then(|()| check_well_formed("main", &all, &[], &[])),
                    );
                    unnest_all_keys(declaration);
                }
                results
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let expected: Vec<_> = cases
        .iter()
        .map(|twins| {
            if twins.limited {
                limit.clone()
            } else {
                Err(malformed(&format!(
                    "{} are two declarations of one mangled name, `@acme/kit#T`",
                    twins.two
                )))
            }
        })
        .collect();
    assert_eq!(results, expected);
}
