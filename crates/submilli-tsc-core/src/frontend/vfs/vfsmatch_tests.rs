//! Go: `internal/vfs/vfsmatch/vfsmatch_test.go`, the tests of `SpecMatcher`
//! and `compileGlobPattern`. The other tests of that file are in
//! `crates/submilli-tsc-conformance/tests/baselines/units_platform/vfsmatch.rs`.
//!
//! PORT: Go `compileGlobPattern(spec, base, usage, cs)` with `p.matches(path)`
//! is `new_spec_matcher(&[spec], base, usage, cs)` with `match_string(path)`:
//! a one-pattern `SpecMatcher` matches exactly when its pattern does, and a
//! spec that does not compile gives `None`, as Go `ok == false`.

use std::fmt::Debug;

use super::vfsmatch::{SpecMatcher, Usage, new_spec_matcher};

/// The failed subtests of one table test.
struct Failures {
    test: String,
    failures: Vec<String>,
}

impl Failures {
    fn new(test: &str) -> Self {
        Failures {
            test: test.to_string(),
            failures: Vec::new(),
        }
    }

    /// Go `assert.Equal` in subtest `name`.
    fn check_eq<T: PartialEq + Debug>(&mut self, name: &str, got: T, want: T) {
        if got != want {
            self.failures
                .push(format!("{name}: got {got:?}, want {want:?}"));
        }
    }

    /// Go `t.Errorf` in subtest `name`.
    fn fail(&mut self, name: &str, message: String) {
        self.failures.push(format!("{name}: {message}"));
    }

    /// Panics once with every failed subtest.
    fn finish(self) {
        assert!(
            self.failures.is_empty(),
            "{}: {} failed subtest(s):\n{}",
            self.test,
            self.failures.len(),
            self.failures.join("\n")
        );
    }
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

// Go: vfsmatch_test.go:1238 TestDynamicAbsoluteGlobUsesCaseSensitivePattern (ts#64544)
#[test]
fn test_dynamic_absolute_glob_uses_case_sensitive_pattern() {
    const ROOT: &str = "^/~ts-uri~/custom/ts-nul-authority";
    let matcher = new_spec_matcher(
        &strs(&[&format!("{ROOT}/Foo/**/*.ts")]),
        "/dev",
        Usage::Files,
        false,
    )
    .expect("matcher != nil");
    assert!(matcher.match_string(&format!("{ROOT}/Foo/a.ts")));
    assert!(!matcher.match_string(&format!("{ROOT}/foo/a.ts")));
}

// Go: vfsmatch_test.go:1195 TestSpecMatcher
#[test]
fn test_spec_matcher() {
    let cases: &[(&str, &[&str], Usage, bool, &[&str], &[&str])] = &[
        (
            "simple wildcard",
            &["*.ts"],
            Usage::Files,
            true,
            &["/project/a.ts", "/project/b.ts", "/project/foo.ts"],
            &["/project/a.js", "/project/sub/a.ts"],
        ),
        (
            "recursive wildcard",
            &["**/*.ts"],
            Usage::Files,
            true,
            &[
                "/project/a.ts",
                "/project/sub/a.ts",
                "/project/sub/deep/a.ts",
            ],
            &["/project/a.js"],
        ),
        (
            "exclude pattern",
            &["node_modules"],
            Usage::Exclude,
            true,
            &["/project/node_modules/foo"],
            &["/project/node_modules", "/project/src"],
        ),
        (
            "case insensitive",
            &["*.ts"],
            Usage::Files,
            false,
            &["/project/A.TS", "/project/B.Ts"],
            &["/project/a.js"],
        ),
        (
            "multiple specs",
            &["*.ts", "*.tsx"],
            Usage::Files,
            true,
            &["/project/a.ts", "/project/b.tsx"],
            &["/project/a.js"],
        ),
    ];
    let mut failures = Failures::new("TestSpecMatcher");
    for (name, specs, usage, cs, matching, non_matching) in cases {
        let Some(matcher) = new_spec_matcher(&strs(specs), "/project", *usage, *cs) else {
            failures.fail(name, "matcher should not be nil".into());
            continue;
        };
        for path in *matching {
            if !matcher.match_string(path) {
                failures.fail(name, format!("should match: {path}"));
            }
        }
        for path in *non_matching {
            if matcher.match_string(path) {
                failures.fail(name, format!("should not match: {path}"));
            }
        }
    }
    failures.finish();
}

/// Go tests that check `MatchString` of each path against `expected`.
fn check_match_string(test: &str, cases: &[(&str, &[&str], Usage, &[&str], &[bool])]) {
    let mut failures = Failures::new(test);
    for (name, specs, usage, paths, expected) in cases {
        assert_eq!(paths.len(), expected.len());
        let Some(m) = new_spec_matcher(&strs(specs), "/project", *usage, true) else {
            failures.fail(name, "matcher is nil".into());
            continue;
        };
        for (path, want) in paths.iter().zip(expected.iter()) {
            failures.check_eq(&format!("{name} path: {path}"), m.match_string(path), *want);
        }
    }
    failures.finish();
}

// Go: vfsmatch_test.go:1271 TestSpecMatcher_MatchString
#[test]
fn test_spec_matcher_match_string() {
    check_match_string(
        "TestSpecMatcher_MatchString",
        &[
            (
                "simple wildcard files",
                &["*.ts"],
                Usage::Files,
                &["/project/a.ts", "/project/sub/a.ts", "/project/a.js"],
                &[true, false, false],
            ),
            (
                "recursive wildcard files",
                &["**/*.ts"],
                Usage::Files,
                &["/project/a.ts", "/project/sub/a.ts", "/project/a.js"],
                &[true, true, false],
            ),
            (
                "exclude pattern matches prefix",
                &["node_modules"],
                Usage::Exclude,
                &[
                    "/project/node_modules",
                    "/project/node_modules/foo",
                    "/project/src",
                ],
                &[false, true, false],
            ),
        ],
    );
}

// Go: vfsmatch_test.go:1325 TestSingleSpecMatcher_MatchString
#[test]
fn test_single_spec_matcher_match_string() {
    check_match_string(
        "TestSingleSpecMatcher_MatchString",
        &[
            (
                "single spec wildcard",
                &["*.ts"],
                Usage::Files,
                &["/project/a.ts", "/project/sub/a.ts", "/project/a.js"],
                &[true, false, false],
            ),
            (
                "single spec trailing starstar exclude allowed",
                &["**"],
                Usage::Exclude,
                &["/project/a.ts", "/project/sub/a.ts"],
                &[true, true],
            ),
        ],
    );
}

// Go: vfsmatch_test.go:1370 TestSpecMatchers_MatchIndex
#[test]
fn test_spec_matchers_match_index() {
    let cases: &[(&str, &[&str], Usage, &[&str], &[i32])] = &[
        (
            "index lookup prefers first match",
            &["*.ts", "*.tsx"],
            Usage::Files,
            &["/project/a.ts", "/project/a.tsx", "/project/a.js"],
            &[0, 1, -1],
        ),
        (
            "exclude index lookup",
            &["node_modules", "bower_components"],
            Usage::Exclude,
            &[
                "/project/node_modules",
                "/project/node_modules/foo",
                "/project/bower_components",
                "/project/bower_components/bar",
                "/project/src",
            ],
            &[-1, 0, -1, 1, -1],
        ),
    ];
    let mut failures = Failures::new("TestSpecMatchers_MatchIndex");
    for (name, specs, usage, paths, expected) in cases {
        let Some(m) = new_spec_matcher(&strs(specs), "/project", *usage, true) else {
            failures.fail(name, "matcher is nil".into());
            continue;
        };
        for (path, want) in paths.iter().zip(expected.iter()) {
            failures.check_eq(&format!("{name} path: {path}"), m.match_index(path), *want);
        }
    }
    failures.finish();
}

// Go: vfsmatch_test.go:1415 TestSingleSpecMatcher
#[test]
fn test_single_spec_matcher() {
    // simple spec
    let m = new_spec_matcher(&strs(&["*.ts"]), "/project", Usage::Files, true)
        .expect("matcher should not be nil");
    assert!(
        m.match_string("/project/a.ts"),
        "should match: /project/a.ts"
    );
    assert!(
        !m.match_string("/project/a.js"),
        "should not match: /project/a.js"
    );
    // trailing ** non-exclude returns nil
    assert!(
        new_spec_matcher(&strs(&["**"]), "/project", Usage::Files, true).is_none(),
        "should be nil"
    );
    // trailing ** exclude works
    let m = new_spec_matcher(&strs(&["**"]), "/project", Usage::Exclude, true)
        .expect("matcher should not be nil");
    for path in ["/project/anything", "/project/deep/path"] {
        assert!(m.match_string(path), "should match: {path}");
    }
}

// Go: vfsmatch_test.go:1476 TestSpecMatchers
#[test]
fn test_spec_matchers() {
    // multiple specs return correct index
    let m = new_spec_matcher(
        &strs(&["*.ts", "*.tsx", "*.js"]),
        "/project",
        Usage::Files,
        true,
    )
    .expect("matchers should not be nil");
    for (path, want) in [
        ("/project/a.ts", 0),
        ("/project/b.tsx", 1),
        ("/project/c.js", 2),
        ("/project/d.css", -1),
    ] {
        assert_eq!(m.match_index(path), want, "path: {path}");
    }
    // empty specs returns nil
    assert!(
        new_spec_matcher(&[], "/project", Usage::Files, true).is_none(),
        "should be nil"
    );
}

/// Go `compileGlobPattern(spec, "/", UsageFiles, true)`, `ok` asserted.
fn compile(spec: &str) -> SpecMatcher {
    new_spec_matcher(&strs(&[spec]), "/", Usage::Files, true)
        .unwrap_or_else(|| panic!("compileGlobPattern({spec:?}) not ok"))
}

// Go: vfsmatch_test.go:1532 TestGlobPatternInternals (the subtests that do
// not need a private item; the `read_directory` one is in the other file)
#[test]
fn test_glob_pattern_internals() {
    // question mark segment at end of string
    let p = compile("a?");
    assert!(p.match_string("/ab"));
    assert!(!p.match_string("/a"));

    // star segment with complex pattern
    let p = compile("a*b*c");
    assert!(p.match_string("/abc"));
    assert!(p.match_string("/aXbYc"));
    assert!(p.match_string("/aXXXbYYYc"));
    assert!(!p.match_string("/aXbY"));
}

// Go: vfsmatch_test.go:1695 TestMatchSegmentsEdgeCases
#[test]
fn test_match_segments_edge_cases() {
    let check = |spec: &str, yes: &[&str], no: &[&str]| {
        let p = compile(spec);
        for path in yes {
            assert!(p.match_string(path), "{spec} should match {path}");
        }
        for path in no {
            assert!(!p.match_string(path), "{spec} should not match {path}");
        }
    };
    // question mark before slash in string
    check("a?b", &["/aXb"], &["/ab", "/aXYb"]);
    // star with no trailing content
    check("a*", &["/a", "/abc", "/aXYZ"], &[]);
    // multiple stars in pattern
    check("*a*", &["/a", "/Xa", "/aX", "/XaY"], &["/XYZ"]);
    // multiple stars requiring backtracking
    check(
        "*a*a",
        &["/aa", "/Xaa", "/aXa", "/XaYa", "/aaaa"],
        &["/a", "/Xa", "/aX", "/XaYaZ"],
    );
    check(
        "*a*b*c",
        &["/abc", "/XaYbZc", "/aXbYc", "/aaabbbccc"],
        &["/ab", "/ac", "/cba", "/abcX"],
    );
    check("*a*a*a", &["/aaa", "/aXaYa", "/XaYaZa"], &["/aa", "/aaX"]);
    check(
        "a*b*a",
        &["/aba", "/aXbYa", "/abba"],
        &["/ab", "/aba ", "/Xaba"],
    );
    // pathological pattern performance
    check(
        "*a*a*a*a*b",
        &["/aaaab", "/XaYaZaWab"],
        &["/aaaaaaaaaaaaaaaa", "/aaaaaaaaaaaaaaaaX"],
    );
    // literal segment not matching
    check("abcdefgh.ts", &["/abcdefgh.ts"], &["/abc.ts"]);
    // question mark matches multi-byte unicode rune
    check(
        "?.ts",
        &["/a.ts", "/é.ts", "/中.ts", "/🎉.ts"],
        &["/.ts", "/ab.ts"],
    );
    check(
        "??.ts",
        &["/ab.ts", "/é中.ts", "/🎉é.ts"],
        &["/a.ts", "/abc.ts"],
    );
    // star matches multi-byte unicode runes correctly
    check("*é.ts", &["/é.ts", "/café.ts"], &["/cafe.ts"]);
    check("*🎉*", &["/🎉", "/a🎉b"], &["/abc"]);
}

/// A pattern of more than 64 components is matched branch by branch on a
/// stack (D-079): 100,000 `**` components match on a 256 KiB thread, where
/// the recursion at each `**` overflowed it.
#[test]
fn a_long_double_asterisk_pattern_matches_without_recursion() {
    let worker = std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(|| {
            let spec = format!("{}x.ts", "**/".repeat(100_000));
            let matcher = new_spec_matcher(&strs(&[&spec]), "/project", Usage::Exclude, true)
                .expect("the pattern compiles");
            (
                matcher.match_string("/project/x.ts"),
                matcher.match_string("/project/a/b/x.ts"),
                matcher.match_string("/project/y.ts"),
            )
        })
        .unwrap();
    assert_eq!(worker.join().unwrap(), (true, true, false));
}
