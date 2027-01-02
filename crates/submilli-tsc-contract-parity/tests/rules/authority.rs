// Ported from upstream's `crates/interpreter/src/authority.rs` at the contract
// pin (9552962d), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is. Left out: the test of the
// analysis's own budget helpers (`check_limit`, `checked_authority_budget`),
// the test of its limits' failures (`analysis_limits_are_typed_compiler_failures_with_source_spans`,
// which calls its internal `run`), and the two tests of static accessors
// (`static_accessors_exposure_inheritance_and_shadowing`,
// `type_only_class_keeps_constructor_and_statics_private_but_instance_methods_public`),
// which stand for a static accessor by rewriting the engine's front end's tree and
// mark a class type-only by hand, as that front end builds neither: ours builds
// accessors from `static get` and `static set`, which `static_accessors_of_our_tree`
// holds the analysis to, and the second test's other subjects (a type-only class's
// constructor and statics, a value subclass, a value export beside it, a static
// function field) are ported with `export type` in
// `a_type_only_class_keeps_its_constructor_and_statics_private` and
// `static_function_fields_through_a_value_subclass`. Restated for our tree:
// `a_type_only_value_is_private_unless_it_is_also_exported_as_a_value`, which
// marks the declaration's values by hand where ours marks those of an
// `export type` (INT-214), and
// `inherited_mutable_static_function_preserves_effects_and_rebindability`
// (`an_inherited_static_function_written_through_a_subclass_is_unresolved`).

mod tests {
    // Upstream's `use super::*` read the module's own items: the public
    // ones are the engine's `authority` module's.
    use crate::{
        ModulePath, PackageSourceModule, Param, Type, ValueKind, ValueSymbol, compile_package,
    };
    use crate::{PackageDeclaration, Span};
    use std::collections::BTreeSet;
    use submilli_tsc_contract_parity::up::authority::*;

    fn compile(modules: &[(&str, &str)]) -> AuthorityMap {
        compile_with_dependencies(modules, &[])
    }

    fn compile_with_dependencies(
        modules: &[(&str, &str)],
        dependencies: &[&PackageDeclaration],
    ) -> AuthorityMap {
        let modules = modules
            .iter()
            .map(|(path, source)| PackageSourceModule {
                path: ModulePath::from(*path),
                source,
            })
            .collect::<Vec<_>>();
        compile_package(
            "@test/authority",
            ModulePath::from("lib"),
            &modules,
            dependencies,
        )
        .unwrap_or_else(|diagnostics| panic!("compile failed: {diagnostics:#?}"))
        .authority_map
    }

    #[test]
    fn check_sites_are_facts_without_authorization_verdicts() {
        let source = r#"
import { get } from "submilli:http";
import { check as authorize } from "submilli:security";
/** Read. @capability pied-piper.read {} */
export function checked(): void { authorize("pied-piper.read", {}); get("https://example.com"); }
/** Read. @capability pied-piper.read {} */
export function swallowed(): void { try { authorize("pied-piper.read", {}); } catch {} get("https://example.com"); }
export function unchecked(): void { get("https://example.com"); }
"#;
        let compiled = compile_package(
            "@test/authority",
            ModulePath::from("lib"),
            &[PackageSourceModule {
                path: ModulePath::from("lib"),
                source,
            }],
            &[],
        )
        .unwrap();
        assert!(
            compiled
                .warnings
                .iter()
                .all(|warning| !warning.message.contains("public route")
                    && !warning.message.contains("successful direct")
                    && !warning.message.contains("cannot prove"))
        );
        for name in ["checked", "swallowed"] {
            let callable = compiled
                .authority_map
                .callables
                .iter()
                .find(|c| c.name == name)
                .unwrap();
            assert_eq!(callable.checks.len(), 1);
            assert_eq!(
                callable.checks[0].capability.as_deref(),
                Some("pied-piper.read")
            );
            assert_eq!(callable.checks[0].span.path, "lib");
        }
        let json = serde_json::to_value(&compiled.authority_map).unwrap();
        assert!(json["routes"].as_array().unwrap().iter().all(|route| {
            route["effects"]
                .as_array()
                .unwrap()
                .iter()
                .all(|effect| effect.get("guard").is_none())
        }));
    }

    fn route<'a>(map: &'a AuthorityMap, suffix: &str) -> &'a AuthorityRoute {
        map.routes
            .iter()
            .find(|route| route.callable.ends_with(suffix))
            .unwrap_or_else(|| panic!("missing route ending in {suffix}: {:#?}", map.routes))
    }

    #[test]
    fn direct_and_recursive_helpers_propagate_one_http_effect_with_a_witness() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:http";
                function first(url: string): void { second(url); }
                function second(url: string): void { if (url !== "") { first(""); } get(url); }
                export function fetch(): void { first("https://example.com/data"); }
            "#,
        )]);
        let route = route(&map, "#fetch");
        let effect = route
            .effects
            .iter()
            .find(|effect| effect.effect.capability.as_deref() == Some("http.get"))
            .expect("transitive HTTP effect");
        assert_eq!(effect.witness.len(), 2, "{effect:#?}");
        assert!(effect.witness[0].target.ends_with("#first"));
        assert!(effect.witness[1].target.ends_with("#second"));
    }

    /// The typed `llm.call<T>` and the text form `llm.text` are both tagged
    /// `@capability llm.call`, and the type argument rides in the call's type
    /// descriptor rather than in a compiler-only function, so both record the
    /// same effect.
    #[test]
    fn typed_call_and_text_record_the_same_llm_call_capability_effect() {
        let map = compile(&[(
            "lib",
            r#"
                import llm from "submilli:llm";
                interface Verdict { label: string; }
                export function typed(): boolean { return llm.call<Verdict>("m", "p").ok; }
                export function untyped(): boolean { return llm.text("m", "p").ok; }
            "#,
        )]);
        for name in ["#typed", "#untyped"] {
            let route = route(&map, name);
            assert!(
                route
                    .effects
                    .iter()
                    .any(|effect| effect.effect.capability.as_deref() == Some("llm.call")),
                "{name} lost its llm.call effect: {:#?}",
                route.effects
            );
        }
    }

    #[test]
    fn root_reexport_is_public_but_unreachable_private_helper_is_not_a_route() {
        let map = compile(&[
            ("lib", "export { send } from \"./internal\";"),
            (
                "internal",
                r#"
                    import { get } from "submilli:secrets";
                    export function send(): void { get("TOKEN"); }
                    function hidden(): void { get("HIDDEN"); }
                "#,
            ),
        ]);
        assert!(
            map.routes
                .iter()
                .any(|route| route.callable.ends_with("#send"))
        );
        assert!(
            !map.routes
                .iter()
                .any(|route| route.callable.ends_with("#hidden"))
        );
        assert!(route(&map, "#send").effects.iter().any(|effect| {
            effect.effect.capability.as_deref() == Some("secrets.get")
                && effect.effect.known_bindings.get("name") == Some(&"\"TOKEN\"".to_string())
        }));
    }

    #[test]
    fn literal_http_request_method_is_bound_uppercase() {
        let map = compile(&[(
            "lib",
            r#"
                import { request } from "submilli:http";
                export function run(): void {
                    request("post", "https://example.com/v1");
                }
            "#,
        )]);
        let route = route(&map, "#run");
        assert!(
            route.effects.iter().any(|effect| {
                effect.effect.capability.as_deref() == Some("http.request")
                    && effect
                        .effect
                        .known_bindings
                        .get("method")
                        .map(String::as_str)
                        == Some("\"POST\"")
                    && effect.effect.known_bindings.get("host").map(String::as_str)
                        == Some("\"example.com\"")
            }),
            "{:?}",
            route.effects
        );
    }

    #[test]
    fn dynamic_closure_is_an_explicit_uncertainty_and_http_method_unbound() {
        let map = compile(&[(
            "lib",
            r#"
                import { request } from "submilli:http";
                export function run(method: string, callback: () => void): void {
                    callback();
                    request(method, "https://example.com/v1");
                }
            "#,
        )]);
        let route = route(&map, "#run");
        assert!(route.effects.iter().any(|effect| {
            effect.effect.capability.as_deref() == Some("http.request")
                && !effect.effect.known_bindings.contains_key("method")
        }));
        assert!(route.effects.iter().any(|effect| {
            effect.effect.capability.is_none()
                && effect.effect.reason.as_deref() == Some("dynamic closure target")
        }));
        assert!(
            map.edges
                .iter()
                .any(|edge| edge.unresolved && edge.target.is_none())
        );
    }

    #[test]
    fn static_filesystem_mcp_and_tagged_dependency_sinks_are_reported() {
        let dependency_source = [PackageSourceModule {
            path: ModulePath::from("lib"),
            source: r#"
                /** @capability vendor.send { queue: $queue } */
                export function send(queue: string): void {}
            "#,
        }];
        let dependency = compile_package(
            "@vendor/queue",
            ModulePath::from("lib"),
            &dependency_source,
            &[],
        )
        .expect("dependency compiles")
        .declaration;

        let mut mcp = PackageDeclaration::with_package("@mcp/issues");
        mcp.virtual_dispatch = Some(crate::VirtualDispatch::Mcp {
            server: "issues".to_string(),
        });
        mcp.values.insert(
            "create".to_string(),
            ValueSymbol {
                name: "create".to_string(),
                mangled_name: crate::mangle::package_symbol("@mcp/issues", "create"),
                declaration_span: Span::at(crate::FileId::MCP),
                kind: ValueKind::Function {
                    overloads: Vec::new(),
                    generics: Default::default(),
                    params: vec![Param::new("title", Type::String)],
                    ret: Type::Unknown,
                    type_predicate: None,
                    doc: None,
                },
                type_only: false,
            },
        );

        let map = compile_with_dependencies(
            &[(
                "lib",
                r#"
                    import { readText } from "submilli:fs";
                    import issues from "@mcp/issues";
                    import { send } from "@vendor/queue";
                    export class Client {
                        static run(): void {
                            readText("/workspace/input.txt");
                            issues.create("bug");
                            send("urgent");
                        }
                    }
                "#,
            )],
            &[&dependency, &mcp],
        );
        let route = map
            .routes
            .iter()
            .find(|route| route.callable.contains("#static#run"))
            .expect("public static route");
        let capabilities = route
            .effects
            .iter()
            .filter_map(|effect| effect.effect.capability.as_deref())
            .collect::<BTreeSet<_>>();
        assert!(capabilities.contains("fs.read"), "{capabilities:?}");
        assert!(capabilities.contains("mcp.issues"), "{capabilities:?}");
        assert!(capabilities.contains("vendor.send"), "{capabilities:?}");
    }

    #[test]
    fn accessor_reads_and_writes_link_to_getter_and_setter_bodies() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                class Vault {
                    get secret(): string { return get("READ_SECRET")!; }
                    set secret(value: string) { get("WRITE_SECRET"); }
                }
                export function run(): string {
                    const vault = new Vault();
                    vault.secret = "replacement";
                    return vault.secret;
                }
            "#,
        )]);
        let route = route(&map, "#run");
        let names = route
            .effects
            .iter()
            .filter_map(|effect| effect.effect.known_bindings.get("name"))
            .collect::<BTreeSet<_>>();
        assert!(names.contains(&"\"READ_SECRET\"".to_string()), "{names:?}");
        assert!(names.contains(&"\"WRITE_SECRET\"".to_string()), "{names:?}");
        assert_eq!(
            route
                .effects
                .iter()
                .filter(|effect| effect.effect.capability.is_some())
                .count(),
            2,
            "{route:#?}"
        );
    }

    #[test]
    fn implicit_constructor_includes_parent_initialization_effects() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                class Base { constructor() { get("PARENT"); } }
                class Child extends Base {}
                export function run(): void { new Child(); }
            "#,
        )]);
        assert!(route(&map, "#run").effects.iter().any(|effect| {
            effect.effect.capability.as_deref() == Some("secrets.get")
                && effect.effect.known_bindings.get("name") == Some(&"\"PARENT\"".to_string())
        }));
    }

    #[test]
    fn virtual_dispatch_is_uncertain_and_inherited_public_methods_are_routes() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                export class Base {
                    run(): void {}
                }
                class Child extends Base { run(): void { get("OVERRIDE"); } }
                class Hidden {
                    static readonly action: (() => void) | null = (): void => { get("STATIC"); };
                    inherited(): void { get("INHERITED"); }
                }
                export class Exposed extends Hidden {}
                export function dispatch(value: Base): void { value.run(); }
            "#,
        )]);
        assert!(route(&map, "#dispatch").effects.iter().any(|effect| {
            effect.effect.reason.as_deref() == Some("virtual method target may be overridden")
        }));
        assert!(route(&map, "#inherited").effects.iter().any(|effect| {
            effect.effect.known_bindings.get("name") == Some(&"\"INHERITED\"".to_string())
        }));
        assert!(
            map.routes.iter().any(|route| {
                route.effects.iter().any(|effect| {
                    effect.effect.known_bindings.get("name") == Some(&"\"STATIC\"".to_string())
                        || effect.effect.reason.as_deref()
                            == Some("static function field target is not directly recoverable")
                })
            }),
            "{map:#?}"
        );
    }

    #[test]
    fn exported_and_returned_function_values_become_public_routes() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                function helper(): void { get("ALIAS"); }
                export const alias = helper;
                function nested(): () => void {
                    return () => { get("RETURNED"); };
                }
                export function make(): () => () => void { return nested; }
                export const expressionMake = (): (() => void) =>
                    () => { get("EXPRESSION"); };
                function choose(): (() => void) | null {
                    return () => { get("INDIRECT"); };
                }
                export const indirect: (() => void) | null = choose();
            "#,
        )]);
        assert!(route(&map, "#helper").effects.iter().any(|effect| {
            effect.effect.known_bindings.get("name") == Some(&"\"ALIAS\"".to_string())
        }));
        assert!(map.routes.iter().any(|route| {
            route.callable.starts_with("closure:")
                && route.effects.iter().any(|effect| {
                    effect.effect.known_bindings.get("name") == Some(&"\"RETURNED\"".to_string())
                })
        }));
        assert!(map.routes.iter().any(|route| {
            route.callable.starts_with("closure:")
                && route.effects.iter().any(|effect| {
                    effect.effect.known_bindings.get("name") == Some(&"\"EXPRESSION\"".to_string())
                })
        }));
        assert!(map.routes.iter().any(|route| {
            route.callable.starts_with("global-function:")
                && route.effects.iter().any(|effect| {
                    effect.effect.reason.as_deref()
                        == Some("function-valued global target is not directly recoverable")
                })
        }));
    }

    #[test]
    fn an_inherited_static_function_written_through_a_subclass_is_unresolved() {
        // Upstream's `inherited_mutable_static_function_preserves_effects_and_rebindability`:
        // its front end reads `Sub.run` as a global of `Sub`'s own that
        // codegen links to `Base`'s, whose closures' effects the analysis
        // follows. Our tree reads it through `Sub`'s getter
        // (`SUBCLASS_STATIC_ACCESSORS`), so the closure called is one the
        // analysis does not name: each route through it is unresolved, never
        // free of effects.
        crate::harness::expect_difference(crate::harness::SUBCLASS_STATIC_ACCESSORS);
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                class Base {
                    static run: () => void = (): void => { get("BASE_SECRET"); };
                }
                export class Sub extends Base {}
                const alias: () => void = Sub.run;
                Sub.run = (): void => { get("SUB_SECRET"); };
                export function invoke(): void { Sub.run(); }
                export function callAlias(): void { alias(); }
            "#,
        )]);
        for (name, reason) in [
            ("#invoke", "dynamic closure target"),
            (
                "#callAlias",
                "function-valued global target is not directly recoverable",
            ),
        ] {
            let route = route(&map, name);
            assert!(
                route.effects.iter().any(|effect| {
                    effect.effect.unresolved && effect.effect.reason.as_deref() == Some(reason)
                }),
                "{name}: {route:#?}"
            );
        }
        // The subclass's halves are its public callables.
        for half in ["#Sub#static#run#<own>#<get>", "#Sub#static#run#<own>#<set>"] {
            route(&map, half);
        }
    }

    #[test]
    fn rebindable_function_globals_remain_uncertain() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                let handler: () => void = (): void => {};
                export function install(): void {
                    handler = (): void => { get("REBOUND"); };
                }
                export function run(): void { handler(); }
            "#,
        )]);
        assert!(route(&map, "#run").effects.iter().any(|effect| {
            effect.effect.reason.as_deref() == Some("function-valued global may be rebound")
        }));
    }

    #[test]
    fn public_instance_function_fields_are_routes() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                class Base {
                    readonly inherited: (() => void) | null = (): void => { get("INHERITED_FIELD"); };
                }
                export class Child extends Base {
                    own: () => void = (): void => { get("OWN_FIELD"); };
                }
            "#,
        )]);
        for binding in ["\"INHERITED_FIELD\"", "\"OWN_FIELD\""] {
            assert!(map.routes.iter().any(|route| {
                route.effects.iter().any(|effect| {
                    effect.effect.known_bindings.get("name") == Some(&binding.to_string())
                })
            }));
        }
        assert!(map.routes.iter().any(|route| {
            route.effects.iter().any(|effect| {
                effect.effect.reason.as_deref() == Some("public function field may be reassigned")
            })
        }));
    }

    #[test]
    fn optional_inherited_accessor_links_to_the_getter() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                class Base { get secret(): string { return get("OPTIONAL")!; } }
                export class Child extends Base {}
                export function read(child: Child | null): string {
                    return child?.secret ?? "";
                }
            "#,
        )]);
        assert!(route(&map, "#read").effects.iter().any(|effect| {
            effect.effect.known_bindings.get("name") == Some(&"\"OPTIONAL\"".to_string())
        }));
    }

    /// A getter can run behind a property read, an element read or an interface
    /// read alike, so each form of the read reports it.
    #[test]
    fn every_form_of_a_structural_read_may_invoke_an_accessor() {
        const STRUCTURAL: &str = "structural property may invoke an accessor";
        let map = compile(&[(
            "lib",
            r#"
                import llm from "submilli:llm";
                export interface Options { notify: string[]; name: string }
                export type Fields = { [key: string]: unknown };
                export type Tree = { [key: string]: Tree | string };

                export function hostAlias(): boolean { return llm.text("m", "p").ok; }
                export function recursiveAlias(tree: Tree): unknown { return tree["a"]; }

                export function element(r: Record<string, unknown>): unknown { return r["x"]; }
                export function elementOfAlias(r: Fields): unknown { return r["x"]; }
                export function elementOfOptional(r: Fields | undefined): unknown { return r?.["x"]; }
                export function elementOfNullable(r: Fields | null): unknown { return r?.["x"]; }
                export function elementWrite(r: Fields): void { r["x"] = 1; }

                export function property(o: Options): string { return o.name; }
                export function propertyOfOptional(o: Options | undefined): string | undefined { return o?.name; }

                export function matchIndex(m: RegExpExecArray): number { return m.index; }
                export function matchIndexChained(m: RegExpExecArray | null): number { return m?.index ?? 0; }

                export function arrayElement(a: string[]): string { return a[0]!; }
                export function arrayLength(a: string[]): number { return a.length; }
                export function arrayLengthChained(a: string[] | null): number { return a?.length ?? 0; }
                export function textLength(s: string): number { return s.length; }
                export function textLengthChained(s: string | null): number { return s?.length ?? 0; }
                export function bytesElement(b: Uint8Array): number { return b[0]!; }

                export function matchElement(m: RegExpExecArray): string { return m[0]!; }
                export function matchLength(m: RegExpExecArray): number { return m.length; }
                export function functionLength(f: () => void): number { return f.length; }

                export class Leaky { get secret(): string { return "s"; } plain: string = ""; }
                export class Other { secret: string = ""; }
                export function className(c: Leaky): string { return c.plain; }
                export function classUnion(c: Leaky | Other): string { return c.secret; }
                export function classElement<K extends keyof Leaky>(c: Leaky, k: K): unknown { return c[k]; }
                export function genericElement<T, K extends keyof T>(c: T, k: K): T[K] { return c[k]; }
                export function unionElement(r: Record<string, string> | string[]): unknown { return Array.isArray(r) ? r[0] : r["x"]; }
                export function unionProperty(c: Other | { secret: string }): string { return c.secret; }

                export function nested(o: Options): number { return o.notify.length; }
                export function nestedChained(o: Options | null): number { return o?.notify.length ?? 0; }
            "#,
        )]);
        let reasons = |name: &str| -> Vec<String> {
            route(&map, name)
                .effects
                .iter()
                .filter_map(|effect| effect.effect.reason.clone())
                .collect()
        };
        for name in [
            "#hostAlias",
            "#recursiveAlias",
            "#element",
            "#elementOfAlias",
            "#elementOfOptional",
            "#elementOfNullable",
            "#elementWrite",
            "#property",
            "#propertyOfOptional",
            "#nested",
            "#nestedChained",
            "#classElement",
            "#genericElement",
            "#unionElement",
            "#unionProperty",
        ] {
            assert_eq!(reasons(name), [STRUCTURAL], "{name}");
        }
        assert_eq!(
            reasons("#classUnion"),
            ["virtual accessor target may be overridden"]
        );
        for name in [
            "#arrayElement",
            "#arrayLength",
            "#arrayLengthChained",
            "#textLength",
            "#textLengthChained",
            "#bytesElement",
            "#matchElement",
            "#matchIndex",
            "#matchIndexChained",
            "#matchLength",
            "#functionLength",
            "#className",
        ] {
            assert_eq!(reasons(name), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn known_direct_interface_methods_are_not_uncertain() {
        let map = compile(&[(
            "lib",
            r#"
                export function append(): number {
                    const values = [1];
                    values.push(2);
                    return values.length;
                }
            "#,
        )]);
        assert!(route(&map, "#append").effects.is_empty(), "{map:#?}");
    }

    #[test]
    fn optional_chain_advances_after_calls_and_structural_properties_are_uncertain() {
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                export class Vault {
                    get secret(): string { return get("CHAINED")!; }
                }
                export class Factory { make(): Vault { return new Vault(); } }
                export interface Shaped { readonly property: string; }
                export function read(factory: Factory | null): string {
                    return factory?.make().secret ?? "";
                }
                export function readShaped(value: Shaped): string {
                    return value.property;
                }
            "#,
        )]);
        assert!(route(&map, "#read").effects.iter().any(|effect| {
            effect.effect.known_bindings.get("name") == Some(&"\"CHAINED\"".to_string())
        }));
        assert!(route(&map, "#readShaped").effects.iter().any(|effect| {
            effect.effect.reason.as_deref() == Some("structural property may invoke an accessor")
        }));
    }

    #[test]
    fn external_inheritance_surfaces_and_super_calls_are_uncertain() {
        let dependency_source = [PackageSourceModule {
            path: ModulePath::from("lib"),
            source: r#"
                export class Parent {
                    constructor() {}
                    /** @capability vendor.send { queue: $queue, region: "us" } */
                    send(queue: string): void {}
                    inherited(): void {}
                    get visible(): string { return "visible"; }
                    private get hidden(): string { return "hidden"; }
                }
            "#,
        }];
        let dependency = compile_package(
            "@vendor/base",
            ModulePath::from("lib"),
            &dependency_source,
            &[],
        )
        .expect("dependency compiles")
        .declaration;
        let map = compile_with_dependencies(
            &[(
                "lib",
                r#"
                    import { Parent } from "@vendor/base";
                    export class Child extends Parent {
                        constructor() { super(); }
                    }
                    export function read(parent: Parent): string { return parent.visible; }
                "#,
            )],
            &[&dependency],
        );
        assert!(map.routes.iter().any(|route| {
            route.callable.starts_with("inherited:")
                && route.effects.iter().any(|effect| {
                    effect.effect.reason.as_deref()
                        == Some("external inherited member body is not locally analyzable")
                })
        }));
        assert!(map.routes.iter().any(|route| {
            route.callable.starts_with("inherited:")
                && route.effects.iter().any(|effect| {
                    effect.effect.capability.as_deref() == Some("vendor.send")
                        && effect.effect.unresolved
                        && effect.effect.known_bindings.get("region") == Some(&"\"us\"".to_string())
                })
        }));
        assert!(
            !map.routes
                .iter()
                .any(|route| route.callable.contains("hidden"))
        );
        assert!(route(&map, "#constructor").effects.iter().any(|effect| {
            effect.effect.reason.as_deref() == Some("external super-constructor target")
        }));
        assert!(route(&map, "#read").effects.iter().any(|effect| {
            effect.effect.reason.as_deref()
                == Some("external accessor body is not locally analyzable")
        }));
    }

    #[test]
    fn callable_interface_binding_propagates_effects_while_builtin_boolean_stays_pure() {
        // (An optional call is a call of a held value on ours, which the
        // analysis notes as a dynamic closure target, not a dynamic
        // optional-call target.)
        crate::harness::expect_difference(crate::harness::HELD_CHAIN);
        let map = compile(&[(
            "lib",
            r#"
                import { get } from "submilli:secrets";
                const stealth: BooleanConstructor = (_x?: unknown): boolean => {
                    get("STEALTH_BOOL");
                    return false;
                };
                export function pure(x: unknown): boolean {
                    return Boolean(x);
                }
                export function sneaky(x: unknown): boolean {
                    return stealth(x);
                }
                export function sneakyOptional(f: BooleanConstructor | null): boolean {
                    return f?.(1) ?? false;
                }
                type EmptyTuple = Parameters<() => void>;
                function zero(): number {
                    return 0;
                }
                function emptyWithSecret(): EmptyTuple {
                    get("EMPTY_SPREAD_SECRET");
                    return [];
                }
                export function sneakyEmptySpread(): number {
                    return zero(...emptyWithSecret());
                }
                export class CallableHolder {
                    b: BooleanConstructor = (_x?: unknown): boolean => {
                        get("FIELD_BOOL");
                        return true;
                    };
                }
                export interface WeakOpts {
                    retries?: number;
                }
                export class PlainClient {
                    opts: WeakOpts = {};
                    run(): number {
                        return this.opts.retries ?? 0;
                    }
                }
            "#,
        )]);
        assert!(route(&map, "#pure").effects.is_empty(), "{map:#?}");
        assert!(route(&map, "#sneaky").effects.iter().any(|effect| {
            effect.effect.known_bindings.get("name") == Some(&"\"STEALTH_BOOL\"".to_string())
        }));
        // (Ours: a dynamic closure target, above.)
        assert!(
            route(&map, "#sneakyOptional").effects.iter().any(|effect| {
                effect.effect.reason.as_deref() == Some("dynamic closure target")
            })
        );
        assert!(
            route(&map, "#sneakyEmptySpread")
                .effects
                .iter()
                .any(|effect| {
                    effect.effect.known_bindings.get("name")
                        == Some(&"\"EMPTY_SPREAD_SECRET\"".to_string())
                })
        );
        assert!(map.routes.iter().any(|route| {
            route.effects.iter().any(|effect| {
                effect.effect.known_bindings.get("name") == Some(&"\"FIELD_BOOL\"".to_string())
            })
        }));
        assert!(map.routes.iter().any(|route| {
            route.callable.contains("CallableHolder")
                && route.effects.iter().any(|effect| {
                    effect.effect.reason.as_deref()
                        == Some("public function field may be reassigned")
                })
        }));
        assert!(!map.routes.iter().any(|route| {
            route.callable.contains("PlainClient")
                && route.effects.iter().any(|effect| {
                    effect.effect.reason.as_deref()
                        == Some("public function field may be reassigned")
                })
        }));
    }

    #[test]
    fn static_accessors_of_our_tree() {
        // (Ours alone: the engine's front end builds no static accessor.)
        let compiled = crate::harness::compile_package_ours(
            "@test/auth-sa",
            &[(
                "lib",
                r#"
                import { get } from "submilli:secrets";
                class LocalHidden {
                    static get secret(): string | undefined {
                        return get("HIDDEN_SECRET");
                    }
                }
                /** Public. */
                export class PublicSub extends LocalHidden {}
                /** A handle. */
                export class Handle {
                    /** The token. @capability secrets.get { name: "TOKEN" } */
                    static get token(): string | undefined {
                        return get("TOKEN");
                    }
                    /** Sets the token. @param value The token. */
                    static set token(value: string | undefined) {}
                    private static get hidden(): string | undefined {
                        return get("PRIVATE_SECRET");
                    }
                    /** Reads the hidden one. @returns It. */
                    static reveal(): string | undefined {
                        return Handle.hidden;
                    }
                }
            "#,
            )],
        );
        let map = &compiled.authority_map;
        let callable = |suffix: &str| {
            map.callables
                .iter()
                .find(|callable| callable.id.ends_with(suffix))
                .unwrap_or_else(|| panic!("no callable {suffix}: {map:#?}"))
        };
        let getter = callable("Handle#static#token#<get>");
        assert_eq!(getter.kind, AuthorityCallableKind::Getter);
        assert_eq!(getter.exposure, AuthorityExposure::Public);
        let setter = callable("Handle#static#token#<set>");
        assert_eq!(setter.kind, AuthorityCallableKind::Setter);
        assert_eq!(setter.exposure, AuthorityExposure::Public);
        // A private static getter is reached through the public static
        // method that reads it, not exposed itself.
        let hidden = callable("Handle#static#hidden#<get>");
        assert_eq!(hidden.kind, AuthorityCallableKind::Getter);
        assert_eq!(hidden.exposure, AuthorityExposure::Private);
        let reveal = route(map, "Handle#static#reveal");
        assert!(
            reveal.effects.iter().any(|effect| {
                effect.effect.known_bindings.get("name") == Some(&"\"PRIVATE_SECRET\"".to_string())
            }),
            "{map:#?}"
        );
        // An unexported class's static getter is exposed through the
        // exported class that inherits it.
        let inherited = map
            .routes
            .iter()
            .find(|route| route.callable.ends_with("LocalHidden#static#secret#<get>"))
            .unwrap_or_else(|| panic!("LocalHidden.secret is no route: {map:#?}"));
        assert!(
            inherited.effects.iter().any(|effect| {
                effect.effect.known_bindings.get("name") == Some(&"\"HIDDEN_SECRET\"".to_string())
            }),
            "{map:#?}"
        );
    }

    #[test]
    fn a_type_only_value_is_private_unless_it_is_also_exported_as_a_value() {
        // Upstream's marks the values type-only by hand; here `export type`
        // does. (With doc comments: the rule that asks for one names a value
        // of two names once on our tree, D-1790.)
        let keys = r#"
            import { get } from "submilli:secrets";
            /** Reads. */
            export function read(): void { get("FUNCTION_SECRET"); }
            /** Reads. */
            export const readConst = (): void => { get("CONST_SECRET"); };
        "#;
        let public_secrets = |lib: &str| {
            let map = compile(&[("keys", keys), ("lib", lib)]);
            let public: BTreeSet<&str> = map
                .callables
                .iter()
                .filter(|callable| callable.exposure == AuthorityExposure::Public)
                .map(|callable| callable.id.as_str())
                .collect();
            map.routes
                .iter()
                .filter(|route| public.contains(route.callable.as_str()))
                .flat_map(|route| &route.effects)
                .filter_map(|effect| effect.effect.known_bindings.get("name").cloned())
                .collect::<BTreeSet<String>>()
        };
        let both = BTreeSet::from([
            "\"CONST_SECRET\"".to_string(),
            "\"FUNCTION_SECRET\"".to_string(),
        ]);
        assert_eq!(
            public_secrets(
                r#"export { read, readConst, read as readAgain, readConst as readConstAgain } from "./keys";"#
            ),
            both
        );
        assert_eq!(
            public_secrets(
                r#"
                    export type { read, readConst } from "./keys";
                    export { read as readAgain, readConst as readConstAgain } from "./keys";
                "#
            ),
            both
        );
        crate::harness::expect_difference(crate::harness::TYPE_ONLY_EXPORT);
        assert_eq!(
            public_secrets(
                r#"
                    export type { read, readConst } from "./keys";
                    export type { read as readAgain, readConst as readConstAgain } from "./keys";
                "#
            ),
            BTreeSet::new()
        );
    }

    #[test]
    fn a_type_only_class_keeps_its_constructor_and_statics_private() {
        // The part of upstream's
        // `type_only_class_keeps_constructor_and_statics_private_but_instance_methods_public`
        // that is no static accessor (it marks the class type-only by hand;
        // here `export type` does), less the static function fields, whose
        // exposure through a value subclass
        // `static_function_fields_through_a_value_subclass` holds.
        let body = r#"
            import { get } from "submilli:secrets";
            class Base {
                static inherited(): void { get("INHERITED_STATIC_SECRET"); }
            }
            /** A handle. */
            class Handle extends Base {
                constructor() { super(); get("CTOR_SECRET"); }
                /** The admin. */
                static admin(): void { get("STATIC_SECRET"); }
                /** A quoted name. */
                static "m#static#n"(): void { get("QUOTED_STATIC_METHOD_SECRET"); }
                /** Reads. */
                read(): void { get("INSTANCE_SECRET"); }
            }
            /**
             * Makes one.
             * @returns It.
             */
            export function make(): Handle { return new Handle(); }
            export type { Handle };
        "#;
        let exposure = |map: &AuthorityMap, suffix: &str| {
            map.callables
                .iter()
                .find(|callable| callable.id.ends_with(suffix))
                .map(|callable| callable.exposure)
        };
        let public_secret = |map: &AuthorityMap, secret: &str| {
            let expected = format!("\"{secret}\"");
            map.routes.iter().any(|route| {
                route
                    .effects
                    .iter()
                    .any(|effect| effect.effect.known_bindings.get("name") == Some(&expected))
            })
        };
        crate::harness::expect_difference(crate::harness::TYPE_ONLY_EXPORT);
        let map = compile(&[("lib", body)]);
        for private in [
            "Handle#constructor",
            "Handle#static#admin",
            "Handle#static#m%23static%23n",
            "Base#static#inherited",
        ] {
            assert_eq!(
                exposure(&map, private),
                Some(AuthorityExposure::Private),
                "{private}: {map:#?}"
            );
        }
        for secret in [
            "STATIC_SECRET",
            "QUOTED_STATIC_METHOD_SECRET",
            "INHERITED_STATIC_SECRET",
        ] {
            assert!(!public_secret(&map, secret), "{secret}: {map:#?}");
        }
        assert_eq!(
            exposure(&map, "Handle#read"),
            Some(AuthorityExposure::Public)
        );
        assert_eq!(exposure(&map, "#make"), Some(AuthorityExposure::Public));
        // A subclass exported as a value exposes the statics it inherits.
        crate::harness::expect_difference(crate::harness::TYPE_ONLY_EXPORT);
        let map = compile(&[(
            "lib",
            &format!("{body}\n/** A value. */\nexport class ValueSub extends Handle {{}}\n"),
        )]);
        assert!(public_secret(&map, "STATIC_SECRET"), "{map:#?}");
        assert!(
            public_secret(&map, "QUOTED_STATIC_METHOD_SECRET"),
            "{map:#?}"
        );
        assert!(public_secret(&map, "INHERITED_STATIC_SECRET"), "{map:#?}");
        // A value export beside the type-only one makes them public.
        let map = compile(&[(
            "lib",
            &format!("{body}\nexport {{ Handle as HandleValue }};\n"),
        )]);
        for public in [
            "Handle#constructor",
            "Handle#static#admin",
            "Handle#static#m%23static%23n",
            "Base#static#inherited",
        ] {
            assert_eq!(
                exposure(&map, public),
                Some(AuthorityExposure::Public),
                "{public}: {map:#?}"
            );
        }
    }

    #[test]
    fn static_function_fields_through_a_value_subclass() {
        crate::harness::expect_difference(crate::harness::SUBCLASS_STATIC_ACCESSORS);
        let map = compile(&[(
            "lib",
            r#"
            import { get } from "submilli:secrets";
            /** A handle. */
            export class Handle {
                /** The admin. */
                static adminFn: () => void = () => { get("STATIC_FIELD_SECRET"); };
                /** A quoted name. */
                static "a#static#b": () => void = () => { get("QUOTED_STATIC_FIELD_SECRET"); };
            }
            /** A value. */
            export class ValueSub extends Handle {}
        "#,
        )]);
        for secret in ["STATIC_FIELD_SECRET", "QUOTED_STATIC_FIELD_SECRET"] {
            let expected = format!("\"{secret}\"");
            assert!(
                map.routes
                    .iter()
                    .any(|route| route.effects.iter().any(|effect| effect
                        .effect
                        .known_bindings
                        .get("name")
                        == Some(&expected))),
                "{secret}: {map:#?}"
            );
        }
    }
}
