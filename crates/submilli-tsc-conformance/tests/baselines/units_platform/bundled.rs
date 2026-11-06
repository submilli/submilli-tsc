//! Go: `internal/bundled/bundled_test.go`.
//!
//! These tests run only on the default (embed) build.
//!
//! Blocked: `TestTestingLibPath`. Go `bundled.TestingLibPath` is for Go tests
//! only and is not ported (see `src/frontend/bundled.rs`).

use crate::support::vfstest::MapFs;
use submilli_tsc::ast::source_file_text;
use submilli_tsc::frontend::bundled;
use submilli_tsc::frontend::compiler::{new_cached_fs_compiler_host, new_compiler_host};
use submilli_tsc::frontend::parser::SourceFileParseOptions;
use submilli_tsc::frontend::tspath::Path;
use submilli_tsc::frontend::vfs::{Fs, cachedvfs_from, osvfs_fs};
use submilli_tsc::prelude::*;

// Go: bundled_test.go:28 TestEmbeddedLibs (ts#64277)
#[test]
fn test_embedded_libs() {
    let fs = bundled::wrap_fs(osvfs_fs());

    let mut files = fs.get_accessible_entries(&bundled::lib_path()).files;
    files.sort();
    let want: Vec<String> = bundled::LIB_NAMES.iter().map(|s| s.to_string()).collect();
    assert_eq!(files, want);
}

// PORT: no Go test (`Fs::static_text`). A wrapped file system gives an embedded
// lib with no copy, on any inner file system and behind the cache, and the text
// is what `read_file` copies.
#[test]
fn a_wrapped_file_system_gives_a_lib_with_no_copy() {
    let lib = format!("{}/lib.es5.d.ts", bundled::lib_path());
    let map_fs = MapFs::from_map([("/a.ts", "export {};\n")], true);
    let wrapped = bundled::wrap_fs(map_fs.fs());

    let text = wrapped.static_text(&lib).expect("the embedded lib");
    assert_eq!(wrapped.read_file(&lib), (text.to_string(), true));
    let cached = cachedvfs_from(
        wrapped.clone(),
        &submilli_tsc::hashing::KeyedState::for_tests(),
    );
    assert_eq!(cached.static_text(&lib), Some(text));
    assert_eq!(bundled::wrap_fs(osvfs_fs()).static_text(&lib), Some(text));

    // What the file system does not embed has no static text.
    assert_eq!(wrapped.static_text("/a.ts"), None);
    assert_eq!(wrapped.static_text("bundled:///libs/lib.none.d.ts"), None);
    assert_eq!(map_fs.fs().static_text(&lib), None);
    assert_eq!(osvfs_fs().static_text(&lib), None);

    // A compiler host parses that text, not a copy of it, and reads the rest.
    let hosts = [
        new_compiler_host("/", wrapped.clone(), &bundled::lib_path(), None),
        new_cached_fs_compiler_host(
            "/",
            wrapped,
            &bundled::lib_path(),
            None,
            &submilli_tsc::hashing::KeyedState::for_tests(),
        ),
    ];
    for host in hosts {
        let ast = &Ast::for_tests();
        let parse = |name: &str| {
            let options = SourceFileParseOptions {
                file_name: name.to_string(),
                path: Path(name.to_string()),
                ..Default::default()
            };
            host.get_source_file(ast, &options).expect("the file").root
        };
        let lib_text = source_file_text(ast, parse(&lib));
        assert_eq!(lib_text.as_static(), Some(text));
        let file_text = source_file_text(ast, parse("/a.ts"));
        assert_eq!(file_text.as_static(), None);
        assert_eq!(&*file_text, "export {};\n");
    }
}
