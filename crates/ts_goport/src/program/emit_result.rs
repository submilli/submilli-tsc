//! The emit option and result types of Go `compiler/program.go` that the
//! command line and the incremental build info write still use after
//! DEL-003 deleted emit. No source file is emitted: the emit step of a
//! program gives Go's `noEmit` result (`HandleNoEmitOptions`), and an
//! incremental program writes only its build info (`emit_build_info`).

use crate::prelude::*;

use std::sync::Arc;

// Go: compiler/program.go:1873 WriteFileData
// PORT: Go's `SourceMapUrlPos`, `SkippedDtsWrite` and `SourceFile` were set
// by the emitter only (DEL-003).
#[derive(Clone, Debug, Default)]
pub struct WriteFileData {
    // PORT: Go uses `any` to avoid an import cycle. It is `Arc` because the
    // write callback is thread safe. Only the build info write sets it
    // (incremental `emit_build_info`).
    pub build_info: Option<Arc<crate::execute::incremental::BuildInfo>>,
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
