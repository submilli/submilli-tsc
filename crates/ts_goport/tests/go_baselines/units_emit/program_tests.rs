//! Ports of internal/compiler/program_test.go (TestProgram,
//! TestIncludeProcessorDiagnosticsWithMissingFileCasing),
//! and internal/checker/checker_test.go (TestGetSymbolAtLocation). The Go
//! benchmarks are not ported; internal/checker/tracer_test.go went with
//! tracing (DEL-004).
//!
//! Each test builds a program, so it runs in a child process of its own
//! (see `childprog`).

use super::Subtests;
use super::childprog::{
    in_child, install_map_fs, new_program, new_program_of_project, new_program_without_library,
    source_file,
};
use crate::support::vfstest::{MapFile, MapFs};
use std::cell::{Cell, RefCell};
use ts_goport::frontend::bundled;
use ts_goport::frontend::vfs::{Replacements, wrapvfs_wrap};
use ts_goport::prelude::*;
use ts_goport::program::{get_program_diagnostics, get_semantic_diagnostics, with_checker};

// Go: compiler/program_test.go:247 esnextLibs
#[rustfmt::skip]
const ESNEXT_LIBS: &[&str] = &[
    "lib.es5.d.ts",
    "lib.es2015.d.ts",
    "lib.es2016.d.ts",
    "lib.es2017.d.ts",
    "lib.es2018.d.ts",
    "lib.es2019.d.ts",
    "lib.es2020.d.ts",
    "lib.es2021.d.ts",
    "lib.es2022.d.ts",
    "lib.es2023.d.ts",
    "lib.es2024.d.ts",
    "lib.es2025.d.ts",
    "lib.es2026.d.ts",
    "lib.esnext.d.ts",
    "lib.dom.d.ts",
    "lib.dom.iterable.d.ts",
    "lib.dom.asynciterable.d.ts",
    "lib.webworker.importscripts.d.ts",
    "lib.scripthost.d.ts",
    "lib.es2015.core.d.ts",
    "lib.es2015.collection.d.ts",
    "lib.es2015.generator.d.ts",
    "lib.es2015.iterable.d.ts",
    "lib.es2015.promise.d.ts",
    "lib.es2015.proxy.d.ts",
    "lib.es2015.reflect.d.ts",
    "lib.es2015.symbol.d.ts",
    "lib.es2015.symbol.wellknown.d.ts",
    "lib.es2016.array.include.d.ts",
    "lib.es2016.intl.d.ts",
    "lib.es2017.arraybuffer.d.ts",
    "lib.es2017.date.d.ts",
    "lib.es2017.object.d.ts",
    "lib.es2017.sharedmemory.d.ts",
    "lib.es2017.string.d.ts",
    "lib.es2017.intl.d.ts",
    "lib.es2017.typedarrays.d.ts",
    "lib.es2018.asyncgenerator.d.ts",
    "lib.es2018.asynciterable.d.ts",
    "lib.es2018.intl.d.ts",
    "lib.es2018.promise.d.ts",
    "lib.es2018.regexp.d.ts",
    "lib.es2019.array.d.ts",
    "lib.es2019.object.d.ts",
    "lib.es2019.string.d.ts",
    "lib.es2019.symbol.d.ts",
    "lib.es2019.intl.d.ts",
    "lib.es2020.bigint.d.ts",
    "lib.es2020.date.d.ts",
    "lib.es2020.promise.d.ts",
    "lib.es2020.sharedmemory.d.ts",
    "lib.es2020.string.d.ts",
    "lib.es2020.symbol.wellknown.d.ts",
    "lib.es2020.intl.d.ts",
    "lib.es2020.number.d.ts",
    "lib.es2021.promise.d.ts",
    "lib.es2021.string.d.ts",
    "lib.es2021.weakref.d.ts",
    "lib.es2021.intl.d.ts",
    "lib.es2022.array.d.ts",
    "lib.es2022.error.d.ts",
    "lib.es2022.intl.d.ts",
    "lib.es2022.object.d.ts",
    "lib.es2022.string.d.ts",
    "lib.es2022.regexp.d.ts",
    "lib.es2023.array.d.ts",
    "lib.es2023.collection.d.ts",
    "lib.es2023.intl.d.ts",
    "lib.es2024.arraybuffer.d.ts",
    "lib.es2024.collection.d.ts",
    "lib.es2024.object.d.ts",
    "lib.es2024.promise.d.ts",
    "lib.es2024.regexp.d.ts",
    "lib.es2024.sharedmemory.d.ts",
    "lib.es2024.string.d.ts",
    "lib.es2025.collection.d.ts",
    "lib.es2025.float16.d.ts",
    "lib.es2025.intl.d.ts",
    "lib.es2025.iterator.d.ts",
    "lib.es2025.promise.d.ts",
    "lib.es2025.regexp.d.ts",
    "lib.es2026.array.d.ts",
    "lib.es2026.collection.d.ts",
    "lib.es2026.error.d.ts",
    "lib.es2026.iterator.d.ts",
    "lib.es2026.json.d.ts",
    "lib.es2026.math.d.ts",
    "lib.es2026.typedarrays.d.ts",
    "lib.esnext.iterator.d.ts",
    "lib.esnext.promise.d.ts",
    "lib.esnext.date.d.ts",
    "lib.esnext.decorators.d.ts",
    "lib.esnext.disposable.d.ts",
    "lib.esnext.intl.d.ts",
    "lib.esnext.modulesource.d.ts",
    "lib.esnext.sharedmemory.d.ts",
    "lib.esnext.temporal.d.ts",
    "lib.decorators.d.ts",
    "lib.decorators.legacy.d.ts",
    "lib.esnext.full.d.ts",
];

/// The source files of each Go test case after the libs, in order.
#[rustfmt::skip]
const ORDERED_FILES: &[&str] = &[
    "c:/dev/src2/a/b/c/1.ts",
    "c:/dev/src2/a/b/2.ts",
    "c:/dev/src2/a/b/3.ts",
    "c:/dev/src2/a/4.ts",
    "c:/dev/src2/a/5.ts",
    "c:/dev/src2/a/b/c/d/e/f/6.ts",
    "c:/dev/src2/a/b/c/d/e/7.ts",
    "c:/dev/src2/a/b/c/d/e/8.ts",
    "c:/dev/src2/a/b/c/d/9.ts",
    "c:/dev/src2/a/10.ts",
    "c:/dev/src/index.ts",
];

/// Go `programTest`: (testName, files); the target is the checker's. Every
/// Go case expects `esnextLibs` then `ORDERED_FILES`.
type ProgramTest = (&'static str, &'static [(&'static str, &'static str)]);

// Go: compiler/program_test.go:350 programTestCases
#[rustfmt::skip]
const PROGRAM_TEST_CASES: &[ProgramTest] = &[
    (
        "BasicFileOrdering",
        &[
            ("c:/dev/src/index.ts", "/// <reference path='c:/dev/src2/a/5.ts' />\n/// <reference path='c:/dev/src2/a/10.ts' />"),
            ("c:/dev/src2/a/5.ts", "/// <reference path='4.ts' />"),
            ("c:/dev/src2/a/4.ts", "/// <reference path='b/3.ts' />"),
            ("c:/dev/src2/a/b/3.ts", "/// <reference path='2.ts' />"),
            ("c:/dev/src2/a/b/2.ts", "/// <reference path='c/1.ts' />"),
            ("c:/dev/src2/a/b/c/1.ts", "console.log('hello');"),
            ("c:/dev/src2/a/10.ts", "/// <reference path='b/c/d/9.ts' />"),
            ("c:/dev/src2/a/b/c/d/9.ts", "/// <reference path='e/8.ts' />"),
            ("c:/dev/src2/a/b/c/d/e/8.ts", "/// <reference path='7.ts' />"),
            ("c:/dev/src2/a/b/c/d/e/7.ts", "/// <reference path='f/6.ts' />"),
            ("c:/dev/src2/a/b/c/d/e/f/6.ts", "console.log('world!');"),
        ],
    ),
    (
        "FileOrderingImports",
        &[
            ("c:/dev/src/index.ts", "import * as five from '../src2/a/5.ts';\nimport * as ten from '../src2/a/10.ts';"),
            ("c:/dev/src2/a/5.ts", "import * as four from './4.ts';"),
            ("c:/dev/src2/a/4.ts", "import * as three from './b/3.ts';"),
            ("c:/dev/src2/a/b/3.ts", "import * as two from './2.ts';"),
            ("c:/dev/src2/a/b/2.ts", "import * as one from './c/1.ts';"),
            ("c:/dev/src2/a/b/c/1.ts", "console.log('hello');"),
            ("c:/dev/src2/a/10.ts", "import * as nine from './b/c/d/9.ts';"),
            ("c:/dev/src2/a/b/c/d/9.ts", "import * as eight from './e/8.ts';"),
            ("c:/dev/src2/a/b/c/d/e/8.ts", "import * as seven from './7.ts';"),
            ("c:/dev/src2/a/b/c/d/e/7.ts", "import * as six from './f/6.ts';"),
            ("c:/dev/src2/a/b/c/d/e/f/6.ts", "console.log('world!');"),
        ],
    ),
    (
        "FileOrderingCycles",
        &[
            ("c:/dev/src/index.ts", "import * as five from '../src2/a/5.ts';\nimport * as ten from '../src2/a/10.ts';"),
            ("c:/dev/src2/a/5.ts", "import * as four from './4.ts';"),
            ("c:/dev/src2/a/4.ts", "import * as three from './b/3.ts';"),
            ("c:/dev/src2/a/b/3.ts", "import * as two from './2.ts';\nimport * as cycle from 'c:/dev/src/index.ts'; "),
            ("c:/dev/src2/a/b/2.ts", "import * as one from './c/1.ts';"),
            ("c:/dev/src2/a/b/c/1.ts", "console.log('hello');"),
            ("c:/dev/src2/a/10.ts", "import * as nine from './b/c/d/9.ts';"),
            ("c:/dev/src2/a/b/c/d/9.ts", "import * as eight from './e/8.ts';\nimport * as cycle from 'c:/dev/src/index.ts';"),
            ("c:/dev/src2/a/b/c/d/e/8.ts", "import * as seven from './7.ts';"),
            ("c:/dev/src2/a/b/c/d/e/7.ts", "import * as six from './f/6.ts';"),
            ("c:/dev/src2/a/b/c/d/e/f/6.ts", "console.log('world!');"),
        ],
    ),
];

// Go: compiler/program_test.go:446 TestProgram
// PORT: the Go subtests run on one map file system each. Here they run in
// one child process with one map file system (the OS override is set once
// per process); each subtest writes its files over the previous ones, and
// every case writes the same eleven file names.
#[test]
fn test_program() {
    let ast = Ast::registry();
    in_child(module_path!(), "test_program", || {
        let map_fs = MapFs::from_map(
            Vec::<(String, MapFile)>::new(),
            false, /*useCaseSensitiveFileNames*/
        );
        install_map_fs(&map_fs, "c:/dev/src");
        let lib_prefix = format!("{}/", bundled::lib_path());
        let mut t = Subtests::new("TestProgram");
        for &(test_name, files) in PROGRAM_TEST_CASES {
            t.run(test_name, || {
                let fs = map_fs.fs();
                for &(file_name, contents) in files {
                    let _ = fs.write_file(file_name, contents);
                }

                let program = new_program(ast,
                    map_fs.fs(),
                    "c:/dev/src",
                    &["c:/dev/src/index.ts"],
                    CompilerOptions::default(),
                );

                let actual_files: Vec<String> = program
                    .get_source_files()
                    .iter()
                    .map(|file| {
                        let name = file.parse_options.file_name.as_str();
                        name.strip_prefix(&lib_prefix).unwrap_or(name).to_string()
                    })
                    .collect();

                let expected_files: Vec<String> = ESNEXT_LIBS
                    .iter()
                    .chain(ORDERED_FILES)
                    .map(|s| s.to_string())
                    .collect();
                if expected_files != actual_files {
                    return Err(format!(
                        "assert.DeepEqual(expectedFiles, actualFiles) failed\n  expected: {expected_files:?}\n  actual:   {actual_files:?}"
                    ));
                }
                Ok(())
            });
        }
        t.finish();
    });
}

// Go: compiler/checkerpool_test.go:12 TestGetSourceFileForResolvedModuleUsesResolvedPath
// (ts#64159). PORT: Go makes a `Program` with only `filesByPath`; the port
// loads a program of the file, so the test runs in a child process.
#[test]
fn test_get_source_file_for_resolved_module_uses_resolved_path() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_get_source_file_for_resolved_module_uses_resolved_path",
        || {
            let map_fs = MapFs::from_map(
                Vec::<(String, MapFile)>::new(),
                true, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            let _ = map_fs
                .fs()
                .write_file("/resolved.ts", "export const x = 1;\n");
            let program = new_program_without_library(ast, map_fs.fs(), "/", &["/resolved.ts"]);
            let resolved = ts_goport::program::ResolvedModule {
                resolved_file_name: "/different.ts".to_string(),
                resolved_path: ts_goport::frontend::tspath::Path("/resolved.ts".to_string()),
                ..Default::default()
            };
            let got = program.get_source_file_for_resolved_module(&resolved);
            assert!(
                got.as_ref()
                    .is_some_and(|file| file.parse_options.file_name == "/resolved.ts"),
                "GetSourceFileForResolvedModule() = {:?}, want /resolved.ts",
                got.map(|file| file.parse_options.file_name.clone())
            );
        },
    );
}

// PORT: no Go test. Go program.go:2111 looks up `ResolvedPath` as it is,
// so an empty path misses even when a file has the resolved name (no
// resolver makes such a resolution). The port did a `to_path` of the name.
#[test]
fn test_get_source_file_for_resolved_module_empty_path_misses() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_get_source_file_for_resolved_module_empty_path_misses",
        || {
            let map_fs = MapFs::from_map(
                Vec::<(String, MapFile)>::new(),
                true, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            let _ = map_fs
                .fs()
                .write_file("/resolved.ts", "export const x = 1;\n");
            let program = new_program_without_library(ast, map_fs.fs(), "/", &["/resolved.ts"]);
            let resolved = ts_goport::program::ResolvedModule {
                resolved_file_name: "/resolved.ts".to_string(),
                ..Default::default()
            };
            let got = program.get_source_file_for_resolved_module(&resolved);
            assert!(
                got.is_none(),
                "GetSourceFileForResolvedModule() = {:?}, want nil",
                got.map(|file| file.parse_options.file_name.clone())
            );
        },
    );
}

// Go: compiler/program_test.go:540 TestIncludeProcessorDiagnosticsWithMissingFileCasing
#[test]
fn test_include_processor_diagnostics_with_missing_file_casing() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_include_processor_diagnostics_with_missing_file_casing",
        || {
            // Use case-sensitive file names so that /src/MyFile.ts and /src/myFile.ts
            // have different canonical paths but the same lower-case path, triggering
            // file casing diagnostics in the include processor.
            let map_fs = MapFs::from_map(
                Vec::<(String, MapFile)>::new(),
                true, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");

            // Only create the lowercase version; /src/MyFile.ts does not exist.
            let _ = map_fs
                .fs()
                .write_file("/src/myFile.ts", "export const y = 2;");

            // List both casings as root files. The first one (/src/MyFile.ts) will fail
            // to load because it does not exist on the case-sensitive filesystem.
            let program = new_program(
                ast,
                map_fs.fs(),
                "/",
                &["/src/MyFile.ts", "/src/myFile.ts"],
                CompilerOptions {
                    skip_default_lib_check: Tristate::True,
                    ..Default::default()
                },
            );

            // GetProgramDiagnostics triggers getDiagnostics which processes all
            // include processor diagnostics including the casing diagnostic whose
            // file path points to the missing /src/MyFile.ts. Before the fix this
            // panicked with a nil pointer dereference.
            let _current = program.enter();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                get_program_diagnostics(ast)
            }));
            if let Err(payload) = result {
                panic!(
                    "assertion failed: error is not nil: panic: {}",
                    crate::support::subtests::panic_message(payload.as_ref())
                );
            }
        },
    );
}

/// `collectPackageNames` looks up the package scope of the directory of each
/// resolved file (`49614e16e`, ts#64159): Go N' fed0bf24149f passes
/// `ResolvedFileName.Directory()` (compiler/program.go:2280, :2298), so its
/// ancestor walk never asks `directoryExists` for the file itself. `pkg` has
/// no version, so its package ID has no name and the name comes from the
/// scope; `pkg/sub` is a deep import, which looks up the scope again.
// PORT: no Go counterpart.
#[test]
fn test_collect_package_names_looks_up_the_scope_of_the_file_directory() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_collect_package_names_looks_up_the_scope_of_the_file_directory",
        || {
            let map_fs = MapFs::from_map(
                Vec::<(String, MapFile)>::new(),
                true, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/src");
            for (file_name, contents) in [
                (
                    "/src/index.ts",
                    "import { x } from \"pkg\";\nimport { y } from \"pkg/sub\";\n",
                ),
                (
                    "/src/node_modules/pkg/package.json",
                    r#"{"name":"pkg","types":"index.d.ts"}"#,
                ),
                (
                    "/src/node_modules/pkg/index.d.ts",
                    "export declare const x: number;\n",
                ),
                (
                    "/src/node_modules/pkg/sub.d.ts",
                    "export declare const y: number;\n",
                ),
            ] {
                let _ = map_fs.fs().write_file(file_name, contents);
            }
            let recording = Rc::new(Cell::new(false));
            let calls: Rc<RefCell<Vec<String>>> = Rc::default();
            let fs = {
                let inner = map_fs.fs();
                let recording = Rc::clone(&recording);
                let calls = Rc::clone(&calls);
                wrapvfs_wrap(
                    map_fs.fs(),
                    Replacements {
                        directory_exists: Some(Box::new(move |path: &str| {
                            if recording.get() {
                                calls.borrow_mut().push(path.to_string());
                            }
                            inner.directory_exists(path)
                        })),
                        ..Default::default()
                    },
                )
            };
            let program = new_program(
                ast,
                fs,
                "/src",
                &["/src/index.ts"],
                CompilerOptions::default(),
            );

            recording.set(true);
            assert!(program.resolved_package_names(ast).contains("pkg"));
            assert!(program.deep_import_package_names(ast).contains("pkg"));
            let calls = calls.borrow();
            assert!(
                !calls.iter().any(|path| path.ends_with(".d.ts")),
                "directoryExists of a resolved file: {calls:?}"
            );
        },
    );
}

// Go: checker/checker_test.go:22 TestGetSymbolAtLocation
#[test]
fn test_get_symbol_at_location() {
    let ast = Ast::registry();
    in_child(module_path!(), "test_get_symbol_at_location", || {
        let content = "interface Foo {
  bar: string;
}
declare const foo: Foo;
foo.bar;";
        let map_fs = MapFs::from_map(
            [
                ("/foo.ts", content),
                (
                    "/tsconfig.json",
                    r#"
				{
					"compilerOptions": {},
					"files": ["foo.ts"]
				}
			"#,
                ),
            ],
            false, /*useCaseSensitiveFileNames*/
        );
        install_map_fs(&map_fs, "/");
        let cd = "/";
        let p = new_program_of_project(ast, map_fs.fs(), cd, "/tsconfig.json");
        let _current = p.enter();
        let file = source_file(&p, "/foo.ts").root;
        let statements = file.statements(ast);
        let interface_id = statements.get(0).name(ast);
        let var_id = statements
            .get(1)
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .get(0)
            .name(ast);
        let prop_access = statements.get(2).expression(ast);
        let nodes = [interface_id, var_id, prop_access];
        with_checker(ast, |c| {
            for node in nodes {
                let symbol = c.get_symbol_at_location_exported(node);
                assert!(symbol.is_some(), "Expected symbol to be non-nil");
            }
        });
    });
}

// PORT: no Go counterpart (followups11 item 1). Go `EagerJSDoc` (ast.go:1506)
// reads the file's JSDoc cache, which also holds the comments that a lazy
// parse (`resolveJSDoc`, ast.go:2672) added. The parser defers a TS comment
// whose `{@link}` its prefilter misses (`{@link<form feed>Foo}`). The call
// `f()` before `f` reads that comment lazily (the `@deprecated` check), so
// `checkSourceElementWorker` (checker.go:2321) sees the link and marks `Foo`
// used. Go N reports nothing; before 6472f970b the port reported TS6133
// "'Foo' is declared but its value is never read".
#[test]
fn test_lazy_js_doc_link_marks_its_target_used() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_lazy_js_doc_link_marks_its_target_used",
        || {
            let map_fs = MapFs::from_map(
                [
                    (
                        "/a.ts",
                        "import { Foo } from \"./foo\";\nf();\n/** @deprecated {@link\u{C}Foo} */\nexport function f() {}\n",
                    ),
                    ("/foo.ts", "export class Foo {}\n"),
                    (
                        "/tsconfig.json",
                        r#"{"compilerOptions":{"strict":true,"noUnusedLocals":true,"noEmit":true,"module":"esnext","target":"es2022"},"files":["a.ts","foo.ts"]}"#,
                    ),
                ],
                false, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            let p = new_program_of_project(ast, map_fs.fs(), "/", "/tsconfig.json");
            let _current = p.enter();
            let file = source_file(&p, "/a.ts").root;
            let codes: Vec<i32> = get_semantic_diagnostics(ast, file)
                .iter()
                .map(Diagnostic::code)
                .collect();
            assert_eq!(codes, Vec::<i32>::new());
        },
    );
}

// PORT: no Go test (followups22, R169 reviewer on basetype1). The test
// above runs in a multi-program process (the test harness registers its
// programs as versions), where a list of more than 3 base types is an owned
// list that `SharedList::detach` does not read in place. This one installs
// its program as `tsc` does (`install_like_tsc`, one program in the process),
// so such a list is in the checker arena, and the `has_base_type` walk reads
// it in place. The answers must be Go `hasBaseType`'s (checker.go:19987).
#[test]
fn test_has_base_type_reads_arena_base_types_in_place() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_has_base_type_reads_arena_base_types_in_place",
        || {
            let map_fs = MapFs::from_map(
                [
                    (
                        "/a.ts",
                        "class A {}\ninterface I {}\nclass B extends A implements I {}\nclass C extends B {}\ninterface J {}\ninterface K extends A, B, C, I {}\ninterface L extends K, A, B, C {}\n",
                    ),
                    (
                        "/tsconfig.json",
                        r#"{"compilerOptions":{"strict":true,"noEmit":true},"files":["a.ts"]}"#,
                    ),
                ],
                false, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            install_like_tsc(ast, "/tsconfig.json");
            assert!(!ts_goport::core::is_multi_program());
            ts_goport::program::bind_all(ast);
            let file = ts_goport::program::get_source_file(ast, "/a.ts");
            ts_goport::program::with_type_checker_for_file(ast, file, |c| {
                let statements = ts_goport::program::get_source_file(ast, "/a.ts").statements(ast);
                let mut declared = |i: usize| {
                    let symbol = c.get_symbol_at_location_exported(statements.get(i).name(ast));
                    c.get_declared_type_of_symbol(symbol)
                };
                let [a, i, b, cc, j, k, l] = [0, 1, 2, 3, 4, 5, 6].map(&mut declared);
                // Resolve the base types first, so each step of the walk
                // reads them in place.
                for t in [a, i, b, cc, j, k, l] {
                    c.get_base_types_shared(t);
                }
                for (t, bases) in [(k, vec![a, b, cc, i]), (l, vec![k, a, b, cc])] {
                    let mut buf = Default::default();
                    let list = c.ty(t).resolved_base_types().expect("resolved");
                    assert_eq!(
                        list.detach(&mut buf),
                        Some(&bases[..]),
                        "base types of {t:?} in the checker arena"
                    );
                }
                // L -> K -> I and L -> K -> C -> B -> A, through two arena
                // lists. J is no base of either.
                assert!(c.has_base_type(l, i));
                assert!(c.has_base_type(l, a));
                assert!(c.has_base_type(l, k));
                assert!(c.has_base_type(k, cc));
                assert!(!c.has_base_type(l, j));
                assert!(!c.has_base_type(k, l));
                assert!(!c.has_base_type(a, k));
            });
        },
    );
}

// PORT: no Go test (basetype1). `has_base_type` (Go `hasBaseType`,
// checker.go:19987) reads resolved base types in place with
// `Type::resolved_base_types` and calls `get_base_types_shared` (Go
// `getBaseTypes`, checker.go:19603) only for a type whose base types are
// not resolved yet. The in-place read must be `None` before resolution, so
// the walk still runs `getBaseTypes` and its side effects in Go's order,
// and must equal `get_base_types_shared` after it.
#[test]
fn test_has_base_type_reads_resolved_base_types_in_place() {
    let ast = Ast::registry();
    in_child(
        module_path!(),
        "test_has_base_type_reads_resolved_base_types_in_place",
        || {
            let map_fs = MapFs::from_map(
                [
                    (
                        "/a.ts",
                        "class A {}\ninterface I {}\nclass B extends A implements I {}\ninterface J extends B, I {}\nclass C extends B {}\nclass G<T> { x!: T }\nclass H extends G<string> {}\ndeclare const t: [string, number];\ninterface K extends A, B, C, I {}\n",
                    ),
                    (
                        "/tsconfig.json",
                        r#"{"compilerOptions":{"strict":true,"noEmit":true},"files":["a.ts"]}"#,
                    ),
                ],
                false, /*useCaseSensitiveFileNames*/
            );
            install_map_fs(&map_fs, "/");
            let p = new_program_of_project(ast, map_fs.fs(), "/", "/tsconfig.json");
            let _current = p.enter();
            let statements = source_file(&p, "/a.ts").root.statements(ast);
            with_checker(ast, |c| {
                let mut declared = |i: usize| {
                    let symbol = c.get_symbol_at_location_exported(statements.get(i).name(ast));
                    c.get_declared_type_of_symbol(symbol)
                };
                let [a, i, b, j, cc, g, h, k] = [0, 1, 2, 3, 4, 5, 6, 8].map(&mut declared);
                let t_name = statements
                    .get(7)
                    .declaration_list(ast)
                    .declarations(ast)
                    .nodes(ast)
                    .get(0)
                    .name(ast);
                let t_symbol = c.get_symbol_at_location_exported(t_name);
                let t_type = c.get_type_of_symbol(t_symbol);
                let tuple = c.ty(t_type).target();
                let resolved =
                    |c: &Checker, t: TypeId| c.ty(t).resolved_base_types().map(|l| l.to_vec());
                for t in [a, i, b, j, cc, g, h, k, tuple] {
                    assert_eq!(
                        resolved(c, t),
                        None,
                        "base types of {t:?} resolved too early"
                    );
                }
                // A type that is not a class, interface or tuple: no
                // in-place read, and `getBaseTypes` gives nil.
                assert_eq!(resolved(c, c.string_type), None);
                assert!(c.get_base_types_shared(c.string_type).is_empty());

                // C -> B -> A. The walk resolves C's base types; the
                // circularity check in Go `resolveBaseTypesOfClass`
                // (`hasBaseType(B, C)`, checker.go:19696) resolves B's and A's,
                // so the walk then reads B's in place.
                assert!(c.has_base_type(cc, a));
                assert_eq!(resolved(c, cc), Some(vec![b]));
                assert_eq!(resolved(c, b), Some(vec![a]));
                assert!(!c.has_base_type(a, cc));
                assert_eq!(resolved(c, a), Some(Vec::new()));
                // The second walk takes the in-place read for C and B.
                assert!(!c.has_base_type(cc, i));
                assert_eq!(resolved(c, i), None);
                assert!(c.has_base_type(j, i));
                assert_eq!(resolved(c, j), Some(vec![b, i]));
                // H's base is the reference G<string>; its target is G.
                assert!(c.has_base_type(h, g));
                assert!(!c.has_base_type(g, h));
                let h_bases = resolved(c, h).expect("base types of H");
                assert_eq!(h_bases.len(), 1);
                assert_ne!(h_bases[0], g);
                assert_eq!(c.get_target_type(h_bases[0]), g);
                assert!(c.has_base_type(t_type, c.global_array_type));
                // More base types than an inline list holds.
                assert!(c.has_base_type(k, i));
                assert_eq!(resolved(c, k), Some(vec![a, b, cc, i]));

                for t in [a, b, j, cc, g, h, k, tuple] {
                    let shared = c.get_base_types_shared(t).to_vec();
                    assert_eq!(resolved(c, t), Some(shared.clone()), "base types of {t:?}");
                    let mut buf = Default::default();
                    let list = c.ty(t).resolved_base_types().expect("resolved");
                    // `None` only for an owned list (a multi-program process).
                    if let Some(items) = list.detach(&mut buf) {
                        assert_eq!(items, &shared[..], "detached base types of {t:?}");
                    }
                }
            });
        },
    );
}

/// Installs the program of `config` for the process as `tsc -p` did:
/// the config parsed on the host's file system, then
/// `program::install_new_program` (Go `compiler.NewProgram`). It was
/// `program::load` until DEL-004 deleted the command line's loader.
fn install_like_tsc(ast: &'static Ast, config: &str) {
    let fs = bundled::wrap_fs(ts_goport::frontend::vfs::osvfs_fs());
    let input = crate::support::test_project::test_project_input(fs.as_ref(), config, &[]);
    let host = ts_goport::frontend::compiler::new_cached_fs_compiler_host(
        "/",
        fs,
        &bundled::lib_path(),
        None,
    );
    ts_goport::program::install_new_program(
        ast,
        ts_goport::frontend::compiler::ProgramOptions {
            host,
            config: Rc::new(input),
            typings_location: String::new(),
            project_name: String::new(),
            create_module_resolver: None,
            skip_module_resolution: false,
        },
    )
    .expect("install the program");
}

// PORT: Go checker/tracer_test.go (`TestTracerPushPreservesEndArgMutations`)
// went with tracing (DEL-004).
