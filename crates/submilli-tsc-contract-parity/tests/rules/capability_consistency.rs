// Ported from upstream's `crates/interpreter/src/typechecker/rules/capability_consistency.rs` at the contract
// pin (19268bf9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::harness::{infer_script, run_package};
    use crate::{Diagnostic, PackageDeclaration};

    fn diagnostics(source: &str) -> Vec<Diagnostic> {
        let (ta, mut diags) = infer_script(source);
        diags.extend(crate::check(&ta).unwrap());
        diags
    }

    fn messages(source: &str) -> Vec<String> {
        diagnostics(source)
            .into_iter()
            .map(|diag| diag.message)
            .collect()
    }

    fn package_messages(
        modules: &[(&str, &str)],
        dependencies: &[PackageDeclaration],
    ) -> Vec<String> {
        let (_, _, diags) = run_package("@test/package", modules, dependencies);
        diags.into_iter().map(|diag| diag.message).collect()
    }

    fn capability_messages(messages: Vec<String>) -> Vec<String> {
        messages
            .into_iter()
            .filter(|m| m.contains("@capability") || m.contains("capability string"))
            .collect()
    }

    #[test]
    fn package_payload_properties_resolve_imported_inherited_optional_fields() {
        let (_, dependency, _) = run_package(
            "@test/context",
            &[(
                "lib",
                r#"
            export interface Base { inherited?: number }
            export interface Context extends Base { own: string }
        "#,
            )],
            &[],
        );
        let source = r#"
            import { check } from "submilli:security";
            import { Context } from "@test/context";
            /** @capability x/op { own: string } */
            export function f(context: Context): void { check("x/op", context); }
        "#;
        let (_, _, diags) = run_package("@test/package", &[("lib", source)], &[dependency]);
        assert!(
            diags
                .iter()
                .any(|diag| diag.severity == crate::Severity::Error
                    && diag.message.contains("payload key `inherited` missing")),
            "{diags:?}"
        );
    }

    #[test]
    fn a_tag_without_bindings_rejects_payload_properties() {
        let diags = diagnostics(
            r#"
            import { check } from "submilli:security";
            /** @capability x/op */
            function f(): void { check("x/op", { amount: 1 }); }
            function main(): void {}
        "#,
        );
        assert!(
            diags
                .iter()
                .any(|diag| diag.severity == crate::Severity::Error
                    && diag.message.contains("payload key `amount` missing")),
            "{diags:?}"
        );
    }

    #[test]
    fn inherited_interface_and_class_payload_properties_require_bindings() {
        for declarations in [
            "interface Base { inherited?: number } interface Context extends Base { own: string }",
            "class Base { inherited: number = 1; } class Context extends Base { own: string = \"a\"; private hidden: number = 0; }",
            "type Context = { own: string; inherited: number } | { own: string; inherited?: number };",
        ] {
            let source = format!(
                r#"
                import {{ check }} from "submilli:security";
                {declarations}
                /** @capability x/op {{ own: string }} */
                function f(context: Context): void {{ check("x/op", context); }}
                function main(): void {{}}
            "#
            );
            let diags = diagnostics(&source);
            assert!(
                diags
                    .iter()
                    .any(|diag| diag.severity == crate::Severity::Error
                        && diag.message.contains("payload key `inherited` missing")),
                "{diags:?}"
            );
            assert!(
                !diags
                    .iter()
                    .any(|diag| diag.message.contains("payload key `hidden`")),
                "{diags:?}"
            );
            let fixed = source.replace("{ own: string }", "{ own: string, inherited: number }");
            let diags = diagnostics(&fixed);
            assert!(
                !diags.iter().any(|diag| diag.message.contains("payload key")
                    || diag.message.contains("binding key")),
                "{diags:?}"
            );
        }
    }

    #[test]
    fn payload_properties_require_bindings_for_literals_variables_and_optional_fields() {
        for payload in ["{ a, b }", "context"] {
            let source = format!(
                r#"
                import {{ check }} from "submilli:security";
                interface Context {{ a: number; b?: number }}
                /** @capability x/op {{ a }} */
                function f(a: number, b: number): void {{
                    const context: Context = {{ a, b }};
                    check("x/op", {payload});
                }}
                function main(): void {{}}
            "#
            );
            let diags = diagnostics(&source);
            assert!(
                diags
                    .iter()
                    .any(|diag| diag.severity == crate::Severity::Error
                        && diag.message.contains("payload key `b` missing")),
                "{diags:?}"
            );
        }
    }

    #[test]
    fn missing_capability_tag_warns() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             function f(): void { check(\"x/op\", { a: 1 }); }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("missing `@capability x/op`")),
            "{messages:?}"
        );
    }

    #[test]
    fn extra_capability_tag_warns() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { a } */\n\
             function f(a: number): void { }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("extra `@capability x/op`")),
            "{messages:?}"
        );
    }

    #[test]
    fn payload_key_missing_from_binding_errors() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { a } */\n\
             function f(a: number, b: number): void { check(\"x/op\", { a, b }); }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("payload key `b` missing")),
            "{messages:?}"
        );
    }

    #[test]
    fn binding_key_missing_from_payload_warns() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { a, c } */\n\
             function f(a: number): void { check(\"x/op\", { a }); }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("binding key `c` is missing")),
            "{messages:?}"
        );
    }

    #[test]
    fn unknown_parameter_binding_warns() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { foo: $bar } */\n\
             function f(): void { check(\"x/op\", { foo: 1 }); }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("unknown parameter binding `$bar`")),
            "{messages:?}"
        );
    }

    #[test]
    fn dynamic_capability_string_warns() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             function f(): void { let cap = \"x/op\"; check(cap, { a: 1 }); }\n\
             function main(): void { }\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("dynamic capability string")),
            "{messages:?}"
        );
    }

    #[test]
    fn documented_multiple_checks_do_not_warn() {
        let messages = messages(
            "import { check } from \"submilli:security\";\n\
             /**\n\
              * @param a A.\n\
              * @param b B.\n\
              * @capability x/a { a }\n\
              * @capability x/b { b }\n\
              */\n\
             function f(a: number, b: number): void {\n\
               check(\"x/a\", { a });\n\
               check(\"x/b\", { b });\n\
             }\n\
             function main(): void { }\n",
        );
        assert!(
            !messages
                .iter()
                .any(|m| m.contains("@capability") || m.contains("capability string")),
            "{messages:?}"
        );
    }

    #[test]
    fn a_path_through_an_inline_object_names_its_missing_field() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { owner: $input.team.idd } */\n\
             function f(input: { team: { id: string } }): void {\n\
               check(\"x/op\", { owner: input.team.id });\n\
             }\n\
             function main(): void { }\n",
        ));
        assert_eq!(
            messages,
            ["unknown field `idd` in `@capability` binding `$input`"]
        );
    }

    #[test]
    fn a_path_through_an_alias_a_nullable_and_an_interface_resolves() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             interface Team { id: string }\n\
             interface Input { team: Team | null; label?: string }\n\
             type Aliased = { team: Team };\n\
             /**\n\
              * @capability x/interface { owner: $input.team.id, label: $input.label }\n\
              * @capability x/alias { owner: $aliased.team.id }\n\
              * @capability x/nullable { owner: $nullable.team.id }\n\
              */\n\
             function f(input: Input, aliased: Aliased, nullable: Input | null): void {\n\
               check(\"x/interface\", { owner: \"a\", label: \"b\" });\n\
               check(\"x/alias\", { owner: \"a\" });\n\
               check(\"x/nullable\", { owner: \"a\" });\n\
             }\n\
             function main(): void { }\n",
        ));
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn a_url_component_of_a_string_parameter_is_not_a_field() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             type Address = string;\n\
             /** @capability x/op { host: $url.host, path: $address.path } */\n\
             function f(url: string, address: Address): void {\n\
               check(\"x/op\", { host: \"h\", path: \"p\" });\n\
             }\n\
             function main(): void { }\n",
        ));
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn only_host_and_path_are_components_of_a_string() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             /** @capability x/op { port: $url.port, nested: $url.host.name, count: $n.host } */\n\
             function f(url: string, n: number): void {\n\
               check(\"x/op\", { port: 1, nested: \"n\", count: 2 });\n\
             }\n\
             function main(): void { }\n",
        ));
        assert_eq!(
            messages,
            [
                "unknown field `port` in `@capability` binding `$url`",
                "unknown field `host` in `@capability` binding `$url`",
                "unknown field `host` in `@capability` binding `$n`",
            ]
        );
    }

    #[test]
    fn a_documented_method_answers_for_its_checks() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             class Client {\n\
               /** @capability x/tagged { id } */\n\
               tagged(id: string): void { check(\"x/tagged\", { id }); }\n\
               /** @capability x/extra { id } */\n\
               extra(id: string): void { }\n\
               /** Reads. */\n\
               untagged(id: string): void { check(\"x/untagged\", { id }); }\n\
               /** @capability x/payload { id: $input.idd } */\n\
               payload(input: { id: string }): void { check(\"x/payload\", { other: input.id }); }\n\
             }\n\
             function main(): void { }\n",
        ));
        assert_eq!(
            messages,
            [
                "extra `@capability x/extra` has no matching `check()` call",
                "missing `@capability x/untagged` for `check()` call",
                "unknown field `idd` in `@capability` binding `$input`",
                "payload key `other` missing from `@capability` binding",
                "`@capability` binding key `id` is missing from `check()` payload",
            ]
        );
    }

    #[test]
    fn a_constructor_or_an_accessor_is_not_asked_for_tags() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             class Client {\n\
               private token: string;\n\
               constructor(token: string) { check(\"x/create\", {}); this.token = token; }\n\
               get secret(): string { check(\"x/read\", {}); return this.token; }\n\
             }\n\
             function main(): void { }\n",
        ));
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn an_undocumented_method_is_asked_for_tags() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             class Client {\n\
               helper(): void { check(\"x/helper\", {}); }\n\
             }\n\
             function main(): void { }\n",
        ));
        assert_eq!(
            messages,
            ["missing `@capability x/helper` for `check()` call"]
        );
    }

    #[test]
    fn a_static_method_is_a_function() {
        let messages = capability_messages(messages(
            "import { check } from \"submilli:security\";\n\
             class Client {\n\
               static open(id: string): void { check(\"x/open\", { id }); }\n\
             }\n\
             function main(): void { }\n",
        ));
        assert_eq!(
            messages,
            ["missing `@capability x/open` for `check()` call"]
        );
    }

    const PACKAGE_INPUT: &str = "/** What an operation acts on. */\n\
         export interface Input {\n\
           /** Owning team. */\n\
           teamId: string;\n\
         }\n";

    #[test]
    fn a_package_reports_each_inconsistency() {
        let messages = capability_messages(package_messages(
            &[(
                "lib",
                "import { check } from \"submilli:security\";\n\
                 /** Missing. */\n\
                 export function missing(id: string): void { check(\"x/missing\", { id }); }\n\
                 /**\n\
                  * Extra.\n\
                  * @capability x/extra { id }\n\
                  */\n\
                 export function extra(id: string): void { }\n\
                 /**\n\
                  * Payload.\n\
                  * @capability x/payload { id, other: $nobody }\n\
                  */\n\
                 export function payload(id: string): void { check(\"x/payload\", { id, more: 1 }); }\n\
                 /** Dynamic. */\n\
                 export function dynamic(name: string): void { check(name, {}); }\n",
            )],
            &[],
        ));
        assert_eq!(
            messages,
            [
                "missing `@capability x/missing` for `check()` call",
                "extra `@capability x/extra` has no matching `check()` call",
                "unknown parameter binding `$nobody` in `@capability`",
                "payload key `more` missing from `@capability` binding",
                "`@capability` binding key `other` is missing from `check()` payload",
                "dynamic capability string in `check()`; use a string literal",
            ]
        );
    }

    #[test]
    fn a_package_path_resolves_through_an_interface_of_another_module() {
        let lib = "import { check } from \"submilli:security\";\n\
             import { Input } from \"./types\";\n\
             export { Input } from \"./types\";\n\
             /**\n\
              * Reads.\n\
              * @capability x/read { owner: $input.teamId, typo: $input.teamIdd }\n\
              */\n\
             export function read(input: Input | null): void {\n\
               check(\"x/read\", { owner: \"a\", typo: \"b\" });\n\
             }\n";
        let messages = capability_messages(package_messages(
            &[("lib", lib), ("types", PACKAGE_INPUT)],
            &[],
        ));
        assert_eq!(
            messages,
            ["unknown field `teamIdd` in `@capability` binding `$input`"]
        );
    }

    #[test]
    fn a_package_path_resolves_through_an_inherited_property() {
        let messages = capability_messages(package_messages(
            &[(
                "lib",
                "import { check } from \"submilli:security\";\n\
                 /** Base. */\n\
                 export interface Base {\n\
                   /** Owning team. */\n\
                   teamId: string;\n\
                 }\n\
                 /** Input. */\n\
                 export interface Input extends Base {\n\
                   /** Title. */\n\
                   title: string;\n\
                 }\n\
                 /**\n\
                  * Reads.\n\
                  * @capability x/read { owner: $input.teamId, typo: $input.absent }\n\
                  */\n\
                 export function read(input: Input): void {\n\
                   check(\"x/read\", { owner: \"a\", typo: \"b\" });\n\
                 }\n",
            )],
            &[],
        ));
        assert_eq!(
            messages,
            ["unknown field `absent` in `@capability` binding `$input`"]
        );
    }

    #[test]
    fn a_package_path_resolves_through_an_interface_of_a_dependency() {
        let (_, dependency, diags) = run_package("@test/types", &[("lib", PACKAGE_INPUT)], &[]);
        assert!(diags.is_empty(), "{diags:?}");
        let messages = capability_messages(package_messages(
            &[(
                "lib",
                "import { check } from \"submilli:security\";\n\
                 import { Input } from \"@test/types\";\n\
                 /**\n\
                  * Reads.\n\
                  * @capability x/read { owner: $input.teamId, typo: $input.teamIdd }\n\
                  */\n\
                 export function read(input: Input): void {\n\
                   check(\"x/read\", { owner: \"a\", typo: \"b\" });\n\
                 }\n",
            )],
            &[dependency],
        ));
        assert_eq!(
            messages,
            ["unknown field `teamIdd` in `@capability` binding `$input`"]
        );
    }
}
