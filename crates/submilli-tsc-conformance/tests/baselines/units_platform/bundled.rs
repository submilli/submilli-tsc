//! Go: `internal/bundled/bundled_test.go`.
//!
//! The pin's library files are test data here, read from the pinned checkout
//! (`submilli_tsc_core::frontend::bundled`, D-128).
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

// PORT: no Go test. A wrapped file system gives a lib from the pinned
// checkout on any inner file system and behind the cache, and a compiler
// host parses that text and reads the rest from the inner file system.
#[test]
fn a_wrapped_file_system_gives_a_lib_from_the_pinned_checkout() {
    let lib = format!("{}/lib.es5.d.ts", bundled::lib_path());
    let map_fs = MapFs::from_map([("/a.ts", "export {};\n")], true);
    let wrapped = bundled::wrap_fs(map_fs.fs());

    let text = bundled::bundled_text(&lib).expect("the pin's lib");
    assert_eq!(
        std::fs::read_to_string(bundled::libs_dir().join("lib.es5.d.ts")).ok(),
        Some(text.clone())
    );
    assert_eq!(wrapped.read_file(&lib), (text.clone(), true));
    let cached = cachedvfs_from(
        wrapped.clone(),
        &submilli_tsc::hashing::KeyedState::for_tests(),
    );
    assert_eq!(cached.read_file(&lib), (text.clone(), true));

    // The inner file systems have no lib.
    assert!(!map_fs.fs().file_exists(&lib));
    assert!(!osvfs_fs().file_exists(&lib));
    assert_eq!(bundled::bundled_text("/a.ts"), None);
    assert_eq!(bundled::bundled_text("bundled:///libs/lib.none.d.ts"), None);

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
        assert_eq!(&*source_file_text(ast, parse(&lib)), text);
        assert_eq!(&*source_file_text(ast, parse("/a.ts")), "export {};\n");
    }
}
