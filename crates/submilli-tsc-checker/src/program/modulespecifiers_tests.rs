//! Tests of the module specifier patterns (`modulespecifiers::util`, the
//! program crate) that read them through a checker. The program crate cannot
//! make a checker, so they are here (ARC-007).

use crate::checker::union_sort_tests::with_alias_types;
use crate::modulespecifiers as ms;
use crate::modulespecifiers::*;
use crate::prelude::*;

// Generation goes through the cache of the checker: the name of an ambient
// module, and the local specifier of a file of the program. An excluded
// specifier gives no result.
#[test]
fn module_specifiers_read_the_patterns_of_the_checker() {
    const SOURCE: &str = "declare module \"ambient\" { export const a: number; }\n";
    with_alias_types(SOURCE, |c, _| {
        let ast = c.ast;
        let program = c.program;
        let file = crate::program::source_files(program)
            .into_iter()
            .find(|&file| source_file_info(ast, file).file_name.ends_with("/a.ts"))
            .expect("a.ts is in the program");
        let module = file.statements(ast).get(0);
        let symbol = c.get_symbol_at_location_exported(module.name(ast));
        assert!(symbol.is_some());
        assert_eq!(cached_pattern_count(&c.regex_pattern_cache), 0);
        let host = ms::host::ProgramHost::new(program);
        let options = c.compiler_options;
        let preferences = ms::UserPreferences {
            auto_import_specifier_exclude_regexes: vec!["^ambient$".to_string()],
            ..Default::default()
        };
        let result = ms::get_module_specifiers(
            ast,
            symbol,
            c,
            options,
            &file,
            &host,
            &preferences,
            ms::ModuleSpecifierOptions::default(),
            true, /*forAutoImports*/
        );
        assert!(result.specifiers.is_empty(), "the name is excluded");
        assert_eq!(cached_pattern_count(&c.regex_pattern_cache), 1);

        let name = source_file_info(ast, file).file_name.clone();
        let preferences = ms::UserPreferences {
            auto_import_specifier_exclude_regexes: vec!["a$".to_string()],
            ..Default::default()
        };
        let (specifiers, _) = ms::get_module_specifiers_for_file_with_info(
            ast,
            &file,
            &name,
            options,
            &host,
            &preferences,
            ms::ModuleSpecifierOptions::default(),
            true, /*forAutoImports*/
            &c.regex_pattern_cache,
        );
        assert!(specifiers.is_empty(), "the local specifier is excluded");
        assert_eq!(cached_pattern_count(&c.regex_pattern_cache), 2);
    });
}

// Each checker has its own patterns.
#[test]
fn a_checker_keeps_its_own_patterns() {
    let excludes = vec!["x".to_string()];
    with_alias_types("type T = string;\n", |c, _| {
        is_excluded_by_regex(&c.regex_pattern_cache, "x", &excludes);
        assert_eq!(cached_pattern_count(&c.regex_pattern_cache), 1);
    });
    with_alias_types("type T = string;\n", |c, _| {
        assert_eq!(cached_pattern_count(&c.regex_pattern_cache), 0);
    });
}
