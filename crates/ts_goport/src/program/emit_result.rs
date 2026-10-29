//! The emit option and result types of Go `compiler/program.go`, and the
//! emit step of a program, which the compiler runner still calls after
//! DEL-003 deleted emit. No source file is emitted: the emit step of a
//! program gives Go's `noEmit` result (`HandleNoEmitOptions`).

use crate::prelude::*;

use std::sync::Arc;

// Go: compiler/program.go:1873 WriteFileData
// PORT: Go's `SourceMapUrlPos`, `SkippedDtsWrite` and `SourceFile` were set
// by the emitter only (DEL-003); its `BuildInfo` by the incremental build
// info write (DEL-004).
#[derive(Clone, Debug, Default)]
pub struct WriteFileData {
    pub diagnostics: Vec<Diagnostic>,
}

// Go: compiler/program.go:1881 WriteFile
// PORT: Go `error` is `Result<(), String>`. The callback is shared and
// thread safe.
pub type WriteFile =
    Arc<dyn Fn(&str, &str, &mut WriteFileData) -> Result<(), String> + Send + Sync>;

// Go: compiler/program.go:1883 EmitOptions
// PORT: Go's `TargetSourceFiles`, `EmitOnly` and `ForceEmit` chose what the
// emitter emits (DEL-003).
#[derive(Clone, Default)]
pub struct EmitOptions {
    pub write_file: Option<WriteFile>,
}

// Go: compiler/program.go:1890 EmitResult
// PORT: Go's `SourceMaps` held the emitter's source maps (DEL-003).
#[derive(Clone, Debug, Default)]
pub struct EmitResult {
    pub emit_skipped: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// Array of files the compiler wrote to disk
    pub emitted_files: Vec<String>,
}

// Go: compiler/program.go:1903 Emit
// PORT: DEL-003 deleted emit: after Go's `HandleNoEmitOptions` gate (nil
// `emitBuildInfo`), no file is emitted and the result is empty. The program
// is the current one. Moved from `execute/tsc/emit.rs` (`CompilerProgram`,
// Go's `*compiler.Program` as a `ProgramLike`) when DEL-004 deleted the
// incremental program, the trait's other implementation; Go's `emit` trace
// event went with tracing.
pub fn emit(_options: EmitOptions) -> EmitResult {
    handle_no_emit_options().unwrap_or_default()
}

// Go: compiler/program.go:2012 HandleNoEmitOptions
// HandleNoEmitOptions mirrors tsc's handleNoEmitOptions.
// PORT: #4407 replaced Go `HandleNoEmitOnError`. Go's `files` only named
// target files of the emit, which went with emit (DEL-003), so they are nil.
// Go's declaration diagnostics step of `GetDiagnosticsOfAnyProgram` went with
// declaration emit. Go's `emitBuildInfo` is nil for a plain program, the
// only program after DEL-004. The program is the current one.
#[must_use]
pub fn handle_no_emit_options() -> Option<EmitResult> {
    if !options().no_emit.is_true() {
        if !options().no_emit_on_error.is_true() {
            return None; // NoEmit is false and NoEmitOnError is also false, so we can proceed with normal emit
        }

        let diagnostics = get_diagnostics_of_any_program(
            None,
            &mut get_bind_diagnostics,
            &mut get_semantic_diagnostics,
            &mut get_global_diagnostics,
            // ts#64452: Go `program.(*Program)`.
            true,
        );
        if diagnostics.is_empty() {
            return None; // NoEmitOnError is enabled, but no diagnostics were found, so we can proceed with emitting
        }
        return Some(EmitResult {
            diagnostics,
            emit_skipped: true,
            ..EmitResult::default()
        });
    }
    Some(EmitResult::default())
}
