// The calls of a virtual package's functions (MCP servers and `@tools`,
// INT-008, D-764): each form a program reaches them by, compiled through both
// front ends as a package that depends on them, the engine's capability
// derivation and authority analysis compared (`harness`), and the sink each
// gives held to its capability. Ours alone (upstream's tests of these forms
// are its emitter's, which read no front end's output, but the one ported in
// `authority`).

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::*;

    fn function(package: &str, name: &str, params: Vec<Param>, ret: Type) -> ValueSymbol {
        ValueSymbol {
            name: name.to_string(),
            mangled_name: crate::mangle::package_symbol(package, name),
            declaration_span: Span::at(crate::FileId::MCP),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: Default::default(),
                params,
                ret,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        }
    }

    /// `@mcp/issues`: `create(title)` of an `unknown` result, `count(title)`
    /// of a number, and `tag(label?)`.
    fn issues() -> PackageDeclaration {
        let mut mcp = PackageDeclaration::with_package("@mcp/issues");
        mcp.virtual_dispatch = Some(VirtualDispatch::Mcp {
            server: "issues".to_string(),
        });
        for (name, ret) in [("create", Type::Unknown), ("count", Type::Number)] {
            mcp.values.insert(
                name.to_string(),
                function(
                    "@mcp/issues",
                    name,
                    vec![Param::new("title", Type::String)],
                    ret,
                ),
            );
        }
        // (The back end passes one argument at most, the catalog's
        // arguments object: `emit_virtual_call`.)
        let mut label = Param::new("label", Type::Union(vec![Type::String, Type::Undefined]));
        label.optional = true;
        // `find(args = {})`, as the catalog writes a tool whose schema
        // requires nothing.
        let args = Type::Object {
            index: None,
            more_indexes: Vec::new(),
            fields: BTreeMap::from([(
                "state".to_string(),
                ObjectField {
                    optional: true,
                    ..ObjectField::required(Type::String)
                },
            )]),
        };
        mcp.values.insert(
            "find".to_string(),
            function(
                "@mcp/issues",
                "find",
                vec![Param::with_default("args", args, DefaultValue::EmptyObject)],
                Type::Unknown,
            ),
        );
        mcp.values.insert(
            "tag".to_string(),
            function("@mcp/issues", "tag", vec![label], Type::Unknown),
        );
        mcp
    }

    /// `@tools` with `echo(args: { msg: string }): { reply: string }`, as the
    /// catalog mapper builds it.
    fn tools() -> PackageDeclaration {
        let package = crate::runtime::tools::TOOLS_PACKAGE;
        let mut tools = PackageDeclaration::with_package(package);
        tools.virtual_dispatch = Some(VirtualDispatch::Tools);
        let object = |field: &str| Type::Object {
            index: None,
            more_indexes: Vec::new(),
            fields: BTreeMap::from([(field.to_string(), ObjectField::required(Type::String))]),
        };
        let (args, ret) = (object("msg"), object("reply"));
        tools.shapes.push(Shape::from_type(&args).unwrap());
        tools.shapes.push(Shape::from_type(&ret).unwrap());
        tools.values.insert(
            "echo".to_string(),
            function(package, "echo", vec![Param::new("args", args)], ret),
        );
        tools
    }

    /// The capabilities of the effects the route of `callable` reaches.
    fn route_capabilities(map: &AuthorityMap, callable: &str) -> Vec<String> {
        let route = map
            .routes
            .iter()
            .find(|route| route.callable.ends_with(callable))
            .unwrap_or_else(|| panic!("no route {callable}: {map:#?}"));
        let mut capabilities: Vec<String> = route
            .effects
            .iter()
            .filter_map(|effect| effect.effect.capability.clone())
            .collect();
        capabilities.sort();
        capabilities.dedup();
        capabilities
    }

    fn compiled(source: &str) -> CompiledPackage {
        let issues = issues();
        let tools = tools();
        compile_package(
            "@test/virtual",
            ModulePath::from("lib"),
            &[PackageSourceModule {
                path: ModulePath::from("lib"),
                source,
            }],
            &[&issues, &tools],
        )
        .unwrap_or_else(|diagnostics| panic!("compile failed: {diagnostics:#?}"))
    }

    #[test]
    fn each_form_of_a_call_reaches_the_servers_capability() {
        let compiled = compiled(
            r#"
            import { create, count, find } from "@mcp/issues";
            import * as all from "@mcp/issues";
            import issues from "@mcp/issues";
            /** Named. */
            export function named(): void { create("bug"); }
            /** Through the namespace. */
            export function namespaced(): void { all.create("bug"); }
            /** Through the default import. */
            export function defaulted(): void { issues.create("bug"); }
            /** A typed result. @returns One more. */
            export function typed(): number { return count("x") + 1; }
            /** A defaulted argument left out and given. */
            export function found(): void { find(); find({ state: "open" }); }
            "#,
        );
        let map = &compiled.authority_map;
        for callable in ["named", "namespaced", "defaulted", "typed", "found"] {
            assert_eq!(
                route_capabilities(map, callable),
                ["mcp.issues"],
                "{callable}"
            );
        }
        assert!(
            compiled
                .required_capabilities
                .iter()
                .any(|capability| capability.capability == "mcp.issues"),
            "{:#?}",
            compiled.required_capabilities
        );
    }

    #[test]
    fn a_function_read_as_a_value_reaches_it_through_its_adapter() {
        let compiled = compiled(
            r#"
            import { create, tag } from "@mcp/issues";
            /** Each title. @param titles The titles. */
            export function each(titles: string[]): void { titles.forEach(create); }
            /** A held one. */
            export function held(): void { const f = create; f("x"); }
            /** An optional parameter, called and held. */
            export function tagged(): void { const g = tag; g(); g("a"); tag(); }
            "#,
        );
        let map = &compiled.authority_map;
        // The adapter is one callable however often it is read, whose body
        // is the call; the analysis follows no held function value, on
        // either front end's tree.
        let adapters: Vec<&AuthorityCallable> = map
            .callables
            .iter()
            .filter(|callable| callable.name == "@mcp/issues.create")
            .collect();
        assert_eq!(adapters.len(), 1, "{map:#?}");
        assert_eq!(
            route_capabilities(map, "tagged"),
            ["mcp.issues"],
            "{map:#?}"
        );
        assert!(
            adapters[0]
                .direct_effects
                .iter()
                .any(|effect| effect.capability.as_deref() == Some("mcp.issues")),
            "{map:#?}"
        );
        let held = map
            .routes
            .iter()
            .find(|route| route.callable.ends_with("#held"))
            .unwrap_or_else(|| panic!("no route held: {map:#?}"));
        assert!(
            held.effects.iter().any(|effect| effect.effect.unresolved
                && effect.effect.reason.as_deref() == Some("dynamic closure target")),
            "{map:#?}"
        );
    }

    #[test]
    fn a_tool_call_reaches_the_tools_capability() {
        let compiled = compiled(
            r#"
            import { echo } from "@tools";
            /** Echoes. @returns The reply. */
            export function run(): string { return echo({ msg: "hi" }).reply; }
            "#,
        );
        assert_eq!(
            route_capabilities(&compiled.authority_map, "run"),
            [crate::runtime::tools::TOOLS_CAPABILITY]
        );
    }
}
