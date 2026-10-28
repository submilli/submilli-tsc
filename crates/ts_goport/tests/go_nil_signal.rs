//! gopanicout2. Go's runtime lines for a nil dereference that nothing
//! recovers: line 1 is the panic value, line 2 is the signal line of the
//! SIGSEGV with the fault address of the faulting load at the pinned Go
//! (`code=0x1 addr=<address>`, Linux amd64). The port prints `pc=0x0`,
//! because the `pc` is an instruction of Go's own binary
//! (`core::go_nil_dereference_at`).
//!
//! Each case is a `tsgo` run that Go N' (fed0bf24149f) ends with these two
//! lines and exit code 2 in each run (gopanicout2 `go-model.md` section 1,
//! `tools/cliprobe.py`), and Go at 3e9236361fa9 with
//! the same addresses (nilsig1, 5 runs of each case).
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const NIL_DEREFERENCE: &str =
    "panic: runtime error: invalid memory address or nil pointer dereference";

/// The signal line of a nil dereference at `address`, with the port's `pc`.
fn signal(address: u64) -> String {
    format!("[signal SIGSEGV: segmentation violation code=0x1 addr={address:#x} pc=0x0]")
}

/// A new empty project directory, removed on drop.
struct Project(PathBuf);

impl Project {
    fn new() -> Project {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "go-nil-signal-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the project dir");
        Project(dir)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a file in the project"))
            .expect("create a project subdir");
        std::fs::write(path, text).expect("write a project file");
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).expect("read a project file")
    }

    /// `tsgo <args>` in the project: the exit code and the first two
    /// stderr lines.
    fn tsgo(&self, args: &[&str]) -> (Option<i32>, Vec<String>) {
        let output = Command::new(env!("CARGO_BIN_EXE_tsgo"))
            .args(args)
            .current_dir(&self.0)
            .env_remove("GOPORT_TRACE")
            .output()
            .expect("run tsgo");
        (output.status.code(), first_lines(&output.stderr))
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn first_lines(stderr: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .take(2)
        .map(str::to_string)
        .collect()
}

/// `tsc -b` after the config of a referenced project is removed: the
/// upstream task never loads a build info, and the downstream task reads
/// `t.buildInfoEntry.dtsTime` (build/buildtask.go:895, offset 0x40). With
/// more than 1 builder the task runs in a `WaitGroup.Go` goroutine.
#[test]
fn build_with_a_removed_reference_config() {
    let project = Project::new();
    project.write(
        "a/tsconfig.json",
        r#"{"compilerOptions":{"composite":true},"files":["a.ts"],"references":[{"path":"../b"}]}"#,
    );
    project.write(
        "a/a.ts",
        "import { b } from \"../b/b\";\nexport const a = b;\n",
    );
    project.write(
        "b/tsconfig.json",
        r#"{"compilerOptions":{"composite":true},"files":["b.ts"]}"#,
    );
    project.write("b/b.ts", "export const b = 1;\n");
    assert_eq!(project.tsgo(&["-b", "a"]).0, Some(0), "the first build");
    std::fs::remove_file(project.0.join("b/tsconfig.json")).expect("remove b's config");
    for (builders, suffix) in [("4", " [recovered, repanicked]"), ("1", "")] {
        assert_eq!(
            project.tsgo(&["-b", "a", "--builders", builders]),
            (
                Some(2),
                vec![format!("{NIL_DEREFERENCE}{suffix}"), signal(0x40)]
            ),
            "--builders {builders}"
        );
    }
}

/// An empty `files` list in a config whose top level is not an object:
/// `nodeValue` is nil, and `CreateDiagnosticForNodeInSourceFile` reads
/// `node.Loc.Pos()` (tsoptions/errors.go:93, offset 0x8).
#[test]
fn empty_files_list_in_a_config_that_is_not_an_object() {
    let project = Project::new();
    project.write("tsconfig.json", r#"[{"files": []}]"#);
    project.write("a.ts", "export const a = 1;\n");
    assert_eq!(
        project.tsgo(&["-p", "tsconfig.json"]),
        (Some(2), vec![NIL_DEREFERENCE.to_string(), signal(0x8)])
    );
}

/// A build info whose `semanticDiagnosticsPerFile` holds the plain file id
/// 0: Go reads `diagnostic.Diagnostics.FileId` of a nil `Diagnostics`
/// (incremental/buildinfotosnapshot.go:163, offset 0).
#[test]
fn build_info_with_a_plain_file_id_0_in_the_semantic_diagnostics() {
    let project = Project::new();
    project.write(
        "tsconfig.json",
        r#"{"compilerOptions":{"incremental":true,"strict":true},"files":["a.ts","b.ts"]}"#,
    );
    project.write("a.ts", "export const a: number = 1;\n");
    project.write("b.ts", "export const b: string = 2;\n");
    project.tsgo(&["-p", "tsconfig.json"]);
    let build_info = project.read("tsconfig.tsbuildinfo");
    let key = r#""semanticDiagnosticsPerFile":"#;
    let start = build_info
        .find(key)
        .expect("semantic diagnostics in the build info")
        + key.len();
    let end = start + json_value_len(&build_info[start..]);
    project.write(
        "tsconfig.tsbuildinfo",
        &format!("{}[0]{}", &build_info[..start], &build_info[end..]),
    );
    project.write("a.ts", "export const a: number = 1;\nexport const z = 3;\n");
    for args in [
        &["-p", "tsconfig.json"][..],
        &["-p", "tsconfig.json", "--singleThreaded"],
    ] {
        assert_eq!(
            project.tsgo(args),
            (Some(2), vec![NIL_DEREFERENCE.to_string(), signal(0x0)]),
            "{args:?}"
        );
    }
}

/// The length of the JSON array or object at the start of `text`.
fn json_value_len(text: &str) -> usize {
    let mut depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' | '{' => depth += 1,
            ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    panic!("no JSON value end in {text}")
}
