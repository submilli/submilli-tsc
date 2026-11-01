//! Ports of internal/checker/checker_test.go tests that bump D adds
//! (TestGetTypeAtLocationOfTypeOnlyImportClause, ts#64468). The older
//! TestGetSymbolAtLocation is in `program_tests.rs`.
//!
//! Each test builds a program, so it runs in a child process of its own
//! (see `childprog`).

use super::childprog::{in_child, install_map_fs, new_program_of_project, source_file};
use crate::support::vfstest::MapFs;
use ts_goport::program::{CheckerPool, with_checker};

// Go: checker/checker_test.go:65 TestGetTypeAtLocationOfTypeOnlyImportClause
#[test]
fn test_get_type_at_location_of_type_only_import_clause() {
    in_child(
        module_path!(),
        "test_get_type_at_location_of_type_only_import_clause",
        || {
            let map_fs = MapFs::from_map(
                [
                    (
                        "/types.ts",
                        "export type U = number;
export default interface D { x: number }",
                    ),
                    (
                        "/main.ts",
                        r#"import type { U } from "./types";
import type * as types from "./types";
import { U as V } from "./types";
import type D from "./types";
export const u: U = 1;
export const v: V = 1;
export type W = types.U;
export type E = D;"#,
                    ),
                    (
                        "/tsconfig.json",
                        r#"
				{
					"compilerOptions": {},
					"files": ["types.ts", "main.ts"]
				}
			"#,
                    ),
                ],
                false, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            let cd = "/";
            let p = new_program_of_project(map_fs.fs(), cd, "/tsconfig.json");
            let ast = p.ast();
            let mut pool = CheckerPool::new(&p);
            let file = source_file(&p, "/main.ts").root;
            let import_clause_at =
                |index: usize| file.statements(ast).get(index).import_clause(ast);
            with_checker(&mut pool, |c| {
                // An import clause without a default binding has no symbol of its own. A type-only one
                // should get the same type as the equivalent regular import instead of crashing.
                let regular = c.get_type_at_location(import_clause_at(2));
                for index in [0, 1] {
                    let typ = c.get_type_at_location(import_clause_at(index));
                    assert!(
                        typ.is_some(),
                        "Expected type of import clause {index} to be non-nil"
                    );
                    assert_eq!(typ, regular);
                }

                let default_clause = c.get_type_at_location(import_clause_at(3));
                let default_reference =
                    c.get_type_at_location(file.statements(ast).get(7).type_(ast));
                assert_eq!(default_clause, default_reference);
            });
        },
    );
}
