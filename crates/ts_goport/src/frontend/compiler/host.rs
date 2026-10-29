//! Go `internal/compiler/host.go`: the compiler host that reads and parses
//! source files.

use crate::frontend::prelude::*;
use crate::gostd::GoError;

/// Go `compiler.CompilerHost`.
// PORT: Go `FS()` returns the `vfs.FS` interface. This returns a shared
// `Rc<dyn Fs>`, so callers can keep it.
// PORT: Go `*ast.SourceFile` is `Rc<ParsedSourceFile>`. Go `nil` is `None`.
pub trait CompilerHost {
    fn fs(&self) -> Rc<dyn Fs>;
    fn default_library_path(&self) -> String;
    fn get_current_directory(&self) -> String;
    fn trace(&self, msg: &'static Message, args: Vec<String>);
    fn get_source_file(&self, opts: &SourceFileParseOptions) -> Option<Rc<ParsedSourceFile>>;
    // PORT: Go's `GetContentMappedSourceFiles` and `ContentMapperProject`
    // (tsgo#4712) went with the content mappers (DEL-001), and
    // `GetResolvedProjectReference` with project references (DEL-012).

    /// Runs `f` with no tracking of the file system calls of `fs()`. Only
    /// the language server's project host tracks them (Go `sourceFS`
    /// `tracking`); Go stops that when it freezes the host
    /// (project/compilerhost.go:57), so a lazy program value that Go
    /// computes after the freeze makes no tracked calls.
    // PORT: not in Go. Go computes such values on first use.
    fn without_fs_tracking(&self, f: &mut dyn FnMut()) {
        f();
    }

    /// Drops the data that the host keeps for its programs (for example a
    /// snapshot file system). `ls_program` calls it when the last live
    /// program that uses this host is released. The host must not read
    /// files after this.
    // PORT: not in Go. Go's GC frees the host with its last program. The
    // port keeps each program shell (multiprog M2), and the shell keeps its
    // host, so the host lets go of its data instead.
    fn release(&self) {}
}

/// Go trace callback `func(msg *diagnostics.Message, args ...any)`.
pub type TraceFn = Rc<dyn Fn(&'static Message, Vec<String>)>;

/// Go `compilerHost`.
// PORT: Go unexported type. Other packages only see it through the
// `CompilerHost` interface, so the Rust name is `CompilerHostImpl`.
pub struct CompilerHostImpl {
    current_directory: String,
    fs: Rc<dyn Fs>,
    default_library_path: String,
    // PORT: Go's `extendedConfigCache` only served
    // `GetResolvedProjectReference`, which went with project references
    // (DEL-012).
    trace: TraceFn,
    /// `fs` is `bundled::is_wrapped_os_fs` (maybe behind the cache).
    plain_os_fs: bool,
}

// Go: host.go:42 NewCachedFSCompilerHost
// PORT: Go has no `current_directory` parameter since ts#64159, which took
// GetCurrentDirectory out of Go's CompilerHost (program.go:155
// GetCurrentDirectory returns BaseDirectory, the config's). The port's
// `CompilerHost` keeps `get_current_directory`, and the file loader,
// program lookup and go_frontend read it (about 30 calls), so the
// host keeps the directory. Taking it out means moving each call to the
// program's base directory, as Go did.
pub fn new_cached_fs_compiler_host(
    current_directory: &str,
    fs: Rc<dyn Fs>,
    default_library_path: &str,
    trace: Option<TraceFn>,
) -> Rc<dyn CompilerHost> {
    let plain_os_fs = is_wrapped_os_fs(&fs);
    new_compiler_host_with(
        current_directory,
        cachedvfs_from(fs),
        default_library_path,
        trace,
        plain_os_fs,
    )
}

// Go: host.go:52 NewCompilerHost
pub fn new_compiler_host(
    current_directory: &str,
    fs: Rc<dyn Fs>,
    default_library_path: &str,
    trace: Option<TraceFn>,
) -> Rc<dyn CompilerHost> {
    let plain_os_fs = is_wrapped_os_fs(&fs);
    new_compiler_host_with(
        current_directory,
        fs,
        default_library_path,
        trace,
        plain_os_fs,
    )
}

/// Go `NewCompilerHost` body. `plain_os_fs`: `fs` shows the plain OS file
/// system (Go `sys.FS()`, maybe behind `cachedvfs`), where a bundled lib
/// reads as its embedded text (`get_source_file`).
fn new_compiler_host_with(
    current_directory: &str,
    fs: Rc<dyn Fs>,
    default_library_path: &str,
    trace: Option<TraceFn>,
    plain_os_fs: bool,
) -> Rc<dyn CompilerHost> {
    // PORT: Go nil func is `None`.
    let trace = trace.unwrap_or_else(|| Rc::new(|_msg: &'static Message, _args: Vec<String>| {}));
    Rc::new(CompilerHostImpl {
        current_directory: current_directory.to_string(),
        fs,
        default_library_path: default_library_path.to_string(),
        trace,
        plain_os_fs,
    })
}

impl CompilerHost for CompilerHostImpl {
    // Go: host.go:71 (*compilerHost).FS
    fn fs(&self) -> Rc<dyn Fs> {
        self.fs.clone()
    }

    // Go: host.go:75 (*compilerHost).DefaultLibraryPath
    fn default_library_path(&self) -> String {
        self.default_library_path.clone()
    }

    // Go: host.go:84 (*compilerHost).GetCurrentDirectory (at 673a5f17d713; removed by ts#64159; use the program base directory, compiler/program.go:151)
    fn get_current_directory(&self) -> String {
        self.current_directory.clone()
    }

    // Go: host.go:79 (*compilerHost).Trace
    fn trace(&self, msg: &'static Message, args: Vec<String>) {
        (self.trace)(msg, args);
    }

    // Go: host.go:83 (*compilerHost).GetSourceFile
    // PORT: a file text is leaked for the program lifetime, except the text
    // of a freeable file version (`FileText::new`), which goes with the
    // version.
    fn get_source_file(&self, opts: &SourceFileParseOptions) -> Option<Rc<ParsedSourceFile>> {
        let script_kind = ensure_script_kind_from_file_name(&opts.file_name);
        let freeable = crate::ast::freeable_path(&opts.path.0);
        // A bundled lib on the plain OS file system is its embedded text
        // (what `WrappedFs::read_file` copies).
        let bundled = if self.plain_os_fs {
            bundled_text(&opts.file_name)
        } else {
            None
        };
        let text: FileText = match bundled {
            Some(text) => text.into(),
            None => {
                let (text, ok) = CompilerHost::fs(self).read_file(&opts.file_name);
                if !ok {
                    return None;
                }
                FileText::new(text, freeable)
            }
        };
        // Not in Go: while `ast::free_file_versions` is on (`tsc --watch`,
        // or `ast::set_editor_process`), a new parse of a path that this
        // thread published keeps its nodes in its store (lsshells M3c), as
        // the language server parse cache does;
        // `program::mark_freeable_parses` gives it a `FileVersion`. A store
        // that gets none is published static (its nodes are then leaked).
        let _owned_nodes = freeable.then(crate::ast::enter_freeable_parse);
        Some(Rc::new(parse_source_file(opts, text, script_kind)))
    }
}
