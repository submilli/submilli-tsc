//! Port of compiler/fileInclude.go: why a file is part of the program, and
//! the "explain files" diagnostics for each reason.

use crate::frontend::prelude::*;

/// Go `caseSensitivity.RelativePathFromDirectory(directory, fileName)` and
/// its fallback to the absolute name (ts#64159: fileInclude.go:155,
/// program.go:2145). Used for the include-reason text and `explain_files`.
// PORT: the names are normalized, so not reducing "." and ".." (rule R3)
// changes nothing here. Another root, or an empty `directory` (Go tests pass
// ""), gives the absolute name (rule R4).
pub(crate) fn relative_file_name_from_directory(
    directory: &str,
    file_name: &str,
    program: &Program,
) -> String {
    let directory_root = directory
        .get(..get_root_length(directory))
        .unwrap_or_default();
    let file_root = file_name
        .get(..get_root_length(file_name))
        .unwrap_or_default();
    if directory_root.is_empty()
        || !directory_root
            .trim_end_matches('/')
            .eq_ignore_ascii_case(file_root.trim_end_matches('/'))
    {
        return file_name.to_string();
    }
    // Both roots are those of rooted paths (tested above), so the relative
    // path is defined.
    get_relative_path_from_directory(
        directory,
        file_name,
        &ComparePathsOptions {
            use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
            current_directory: directory.to_string(),
        },
    )
    .unwrap_or_else(|| {
        program.ast().fail(MIXED_ROOTS_RELATIVE_PATH);
        file_name.to_string()
    })
}

// Go: fileInclude.go:14 fileIncludeKind
// PORT: Go `int` enum with iota constants. An enum in the Go order, so
// `is_referenced_file` can compare with `<=`, and a kind Go does not name
// (its "unknown reason" panics) is not representable. The variants keep
// the Go constant names.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileIncludeKind {
    // References from file
    #[default]
    IMPORT = 0,
    REFERENCE_FILE = 1,
    TYPE_REFERENCE_DIRECTIVE = 2,
    LIB_REFERENCE_DIRECTIVE = 3,

    ROOT_FILE = 4,
    LIB_FILE = 5,
    AUTOMATIC_TYPE_DIRECTIVE_FILE = 6,
    // PORT: Go's `FileIncludeKindContentMapperSupplemental` (7, tsgo#4712)
    // went with the content mappers (DEL-001).
}

/// Go `FileIncludeReason.data any`.
// PORT: Go stores an `int`, a `*referencedFileData`, a
// `*automaticTypeDirectiveFileData`, a `tspath.Path` (the canonical file of
// a content mapper supplemental file, tsgo#4712, gone with the content
// mappers in DEL-001) or nil in an `any` field.
// `None` is the Go nil (a default lib file reason has no index).
#[derive(Clone, Debug, Default)]
pub enum FileIncludeData {
    #[default]
    None,
    ReferencedFile(ReferencedFileData),
    AutomaticTypeDirectiveFile(AutomaticTypeDirectiveFileData),
}

// Go: fileInclude.go:29 FileIncludeReason
// ts#64519: the reason no longer caches its diagnostics; each program does
// (`IncludeProcessor::reason_diagnostics`). PORT: Go ts#64519 replaces
// `data any` with the typed fields `index`, `isDefaultLib`, `referencedFile`,
// `automaticTypeDirective` and `canonicalSourceFile`; the port keeps one
// typed enum (`FileIncludeData`).
#[derive(Debug, Default)]
pub struct FileIncludeReason {
    pub kind: FileIncludeKind,
    pub data: FileIncludeData,
}

// PORT: Go builds reasons with `&FileIncludeReason{kind: .., data: ..}`.
// This is that struct literal; the reason is shared by pointer in Go.
#[must_use]
pub fn new_file_include_reason(
    kind: FileIncludeKind,
    data: FileIncludeData,
) -> Rc<FileIncludeReason> {
    Rc::new(FileIncludeReason { kind, data })
}

// Go: fileInclude.go:38 referencedFileData
// PORT: Go's `synthetic` import went with `importHelpers` (D-049).
#[derive(Clone, Debug, Default)]
pub struct ReferencedFileData {
    pub file: Path,
    pub index: usize,
}

// Go: fileInclude.go:44 referenceFileLocation
// PORT: Go has a `node` and a `ref`, one of them nil (an import's specifier,
// or a triple-slash reference); `ReferenceAt` holds the one that is set, so
// a location with neither is not representable.
#[derive(Clone)]
pub struct ReferenceFileLocation {
    pub file: Rc<ParsedSourceFile>,
    pub at: ReferenceAt,
    pub package_id: PackageId,
}

/// What a `ReferenceFileLocation` points at.
#[derive(Clone)]
pub enum ReferenceAt {
    /// The module specifier of an import (Go `node`).
    Node(Node),
    /// A triple-slash reference (Go `ref`).
    Reference(FileReference),
}

/// The text of `file` from `pos` to `end`. A range outside the file, where Go
/// slices out of range and panics, latches an internal error and gives "".
fn file_text_range(ast: &Ast, file: &ParsedSourceFile, pos: i32, end: i32) -> String {
    let text = usize::try_from(pos)
        .ok()
        .zip(usize::try_from(end).ok())
        .and_then(|(pos, end)| file.text().get(pos..end));
    match text {
        Some(text) => text.to_string(),
        None => {
            ast.fail("ReferenceFileLocation::text: a reference range outside its file");
            String::new()
        }
    }
}

impl ReferenceFileLocation {
    // Go: fileInclude.go:52 (*referenceFileLocation).text
    #[must_use]
    pub fn text(&self, ast: &Ast) -> String {
        match &self.at {
            ReferenceAt::Node(node) => {
                if !node_is_synthesized(ast, *node) {
                    let text = self.file.text();
                    file_text_range(
                        ast,
                        &self.file,
                        skip_trivia(text, node.loc(ast).pos()),
                        node.end(ast),
                    )
                } else {
                    format!("\"{}\"", node.text(ast))
                }
            }
            ReferenceAt::Reference(reference) => file_text_range(
                ast,
                &self.file,
                reference.range.pos(),
                reference.range.end(),
            ),
        }
    }

    // Go: fileInclude.go:64 (*referenceFileLocation).diagnosticAt
    #[must_use]
    pub fn diagnostic_at(
        &self,
        ast: &Ast,
        message: &'static Message,
        args: Vec<String>,
    ) -> Diagnostic {
        match &self.at {
            ReferenceAt::Node(node) => new_diagnostic(
                self.file.root,
                TextRange::new(
                    skip_trivia(&source_file_text(ast, self.file.root), node.loc(ast).pos()),
                    node.end(ast),
                ),
                message,
                args,
            ),
            ReferenceAt::Reference(reference) => {
                new_diagnostic(self.file.root, reference.range, message, args)
            }
        }
    }
}

// Go: fileInclude.go:72 automaticTypeDirectiveFileData
#[derive(Clone, Debug, Default)]
pub struct AutomaticTypeDirectiveFileData {
    pub type_reference: String,
    pub package_id: PackageId,
}

impl FileIncludeReason {
    // Go: fileInclude.go:85 (*FileIncludeReason).isReferencedFile
    // PORT: the Go nil receiver check is on the caller (`Option`).
    #[must_use]
    pub fn is_referenced_file(&self) -> bool {
        self.kind <= FileIncludeKind::LIB_REFERENCE_DIRECTIVE
    }

    // Go: fileInclude.go:89 (*FileIncludeReason).asReferencedFileData
    /// `None` where Go's type assertion panics.
    #[must_use]
    pub fn as_referenced_file_data(&self) -> Option<&ReferencedFileData> {
        match &self.data {
            FileIncludeData::ReferencedFile(data) => Some(data),
            _ => None,
        }
    }

    // Go: fileInclude.go:93 (*FileIncludeReason).asAutomaticTypeDirectiveFileData
    /// `None` where Go's type assertion panics.
    #[must_use]
    pub fn as_automatic_type_directive_file_data(&self) -> Option<&AutomaticTypeDirectiveFileData> {
        match &self.data {
            FileIncludeData::AutomaticTypeDirectiveFile(data) => Some(data),
            _ => None,
        }
    }

    // Go: fileInclude.go:97 (*FileIncludeReason).getReferencedLocation
    /// `None`, with an internal error latched, where Go panics: data that is
    /// not a referenced file's, a file that is not in the program, an import
    /// with no resolution, a reference index past the file's list, or a
    /// kind that references no file.
    #[must_use]
    pub fn get_referenced_location(
        &self,
        ast: &Ast,
        program: &Program,
    ) -> Option<ReferenceFileLocation> {
        let fail = |message: &'static str| {
            ast.fail(message);
            None
        };
        let Some(ref_) = self.as_referenced_file_data() else {
            return fail(
                "FileIncludeReason::get_referenced_location: interface conversion: the data is \
                 not *referencedFileData",
            );
        };
        let Some(file) = program.get_source_file_by_path(&ref_.file) else {
            return fail(
                "FileIncludeReason::get_referenced_location: the referenced file is not in the \
                 program",
            );
        };
        let reference = |list: &[FileReference]| list.get(ref_.index).cloned();
        let (at, package_id) = match self.kind {
            FileIncludeKind::IMPORT => {
                let mut specifier = Node::NIL;
                if let Some(import) = file.imports.get(ref_.index) {
                    specifier = *import;
                } else {
                    let mut aug_index = file.imports.len();
                    for imp in &file.module_augmentations {
                        if imp.kind(ast) == SyntaxKind::StringLiteral {
                            if aug_index == ref_.index {
                                specifier = *imp;
                                break;
                            }
                            aug_index = aug_index.saturating_add(1);
                        }
                    }
                }
                let Some(resolution) =
                    program.get_resolved_module_from_module_specifier(ast, &*file, specifier)
                else {
                    return fail(
                        "FileIncludeReason::get_referenced_location: an import reason without a \
                         resolved module",
                    );
                };
                (ReferenceAt::Node(specifier), resolution.package_id.clone())
            }
            FileIncludeKind::REFERENCE_FILE => match reference(&file.referenced_files) {
                Some(r) => (ReferenceAt::Reference(r), PackageId::default()),
                None => {
                    return fail("FileIncludeReason::get_referenced_location: no such reference");
                }
            },
            FileIncludeKind::TYPE_REFERENCE_DIRECTIVE => {
                match reference(&file.type_reference_directives) {
                    Some(r) => (ReferenceAt::Reference(r), PackageId::default()),
                    None => {
                        return fail(
                            "FileIncludeReason::get_referenced_location: no such reference",
                        );
                    }
                }
            }
            FileIncludeKind::LIB_REFERENCE_DIRECTIVE => {
                match reference(&file.lib_reference_directives) {
                    Some(r) => (ReferenceAt::Reference(r), PackageId::default()),
                    None => {
                        return fail(
                            "FileIncludeReason::get_referenced_location: no such reference",
                        );
                    }
                }
            }
            FileIncludeKind::ROOT_FILE
            | FileIncludeKind::LIB_FILE
            | FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE => {
                return fail("FileIncludeReason::get_referenced_location: unknown reason");
            }
        };
        Some(ReferenceFileLocation {
            file,
            at,
            package_id,
        })
    }

    // Go: fileInclude.go:148 (*FileIncludeReason).toDiagnostic
    // ts#64519: the diagnostic is cached by the program, not by the reason.
    // PORT: Go returns the cached pointer; this returns a copy.
    // ts#64159: a relative file name is relative to `relative_to` (Go
    // `relativeTo`, fileInclude.go:148), not to the program's directory:
    // `explain_files` passes the system current directory, a processing
    // diagnostic passes "" with `relative_file_name` false
    // (processingDiagnostic.go:95). The key holds `relative_to`.
    pub fn to_diagnostic(
        &self,
        ast: &Ast,
        program: &Program,
        relative_file_name: bool,
        relative_to: &str,
    ) -> Diagnostic {
        let key = IncludeReasonDiagnosticKey {
            reason: std::ptr::from_ref(self),
            relative_file_name,
            relative_to: relative_to.to_string(),
        };
        let reason_diagnostics = &program.include_processor.reason_diagnostics;
        if let Some(diagnostic) = reason_diagnostics
            .read(|cache| cache.get(&key).cloned())
            .flatten()
        {
            return diagnostic;
        }
        // PORT: the borrow is released while the diagnostic is computed.
        let diagnostic = self.compute_diagnostic(ast, program, &|file_name: &str| {
            if relative_file_name {
                return relative_file_name_from_directory(relative_to, file_name, program);
            }
            file_name.to_string()
        });
        // A cache: a lent one keeps nothing, and the answer is the same.
        reason_diagnostics
            .write(|cache| {
                cache
                    .entry(key)
                    .or_insert_with(|| diagnostic.clone())
                    .clone()
            })
            .unwrap_or(diagnostic)
    }

    // Go: fileInclude.go:165 (*FileIncludeReason).computeDiagnostic
    #[must_use]
    pub fn compute_diagnostic(
        &self,
        ast: &Ast,
        program: &Program,
        to_file_name: &dyn Fn(&str) -> String,
    ) -> Diagnostic {
        match self.kind {
            FileIncludeKind::IMPORT
            | FileIncludeKind::REFERENCE_FILE
            | FileIncludeKind::TYPE_REFERENCE_DIRECTIVE
            | FileIncludeKind::LIB_REFERENCE_DIRECTIVE => {
                self.compute_reference_file_diagnostic(ast, program, to_file_name)
            }
            FileIncludeKind::ROOT_FILE => {
                new_compiler_diagnostic(diag::Root_file_specified_for_compilation, args![])
            }
            FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE => {
                let Some(data) = self.as_automatic_type_directive_file_data() else {
                    ast.fail(
                        "FileIncludeReason::compute_diagnostic: interface conversion: the data is \
                         not *automaticTypeDirectiveFileData",
                    );
                    return nil_diagnostic();
                };
                if !program.options().uses_wildcard_types() {
                    if !data.package_id.name.is_empty() {
                        new_compiler_diagnostic(
                            diag::Entry_point_of_type_library_0_specified_in_compilerOptions_with_packageId_1,
                            args![data.type_reference, data.package_id.string()],
                        )
                    } else {
                        new_compiler_diagnostic(
                            diag::Entry_point_of_type_library_0_specified_in_compilerOptions,
                            args![data.type_reference],
                        )
                    }
                } else if !data.package_id.name.is_empty() {
                    new_compiler_diagnostic(
                        diag::Entry_point_for_implicit_type_library_0_with_packageId_1,
                        args![data.type_reference, data.package_id.string()],
                    )
                } else {
                    new_compiler_diagnostic(
                        diag::Entry_point_for_implicit_type_library_0,
                        args![data.type_reference],
                    )
                }
            }
            // PORT: the language level is ESNext, and the caller names the
            // library, so there is no `lib` option to report (D-049).
            FileIncludeKind::LIB_FILE => {
                new_compiler_diagnostic(diag::Default_library_for_target_0, args!["ESNext"])
            }
        }
    }

    // Go: fileInclude.go:219 (*FileIncludeReason).computeReferenceFileDiagnostic
    #[must_use]
    pub fn compute_reference_file_diagnostic(
        &self,
        ast: &Ast,
        program: &Program,
        to_file_name: &dyn Fn(&str) -> String,
    ) -> Diagnostic {
        let Some(reference_location) = program
            .processed_files
            .include_processor
            .get_reference_location(ast, self, program)
        else {
            return nil_diagnostic();
        };
        let reference_text = reference_location.text(ast);
        let file_name = to_file_name(reference_location.file.file_name());
        let has_package_id = !reference_location.package_id.name.is_empty();
        match self.kind {
            FileIncludeKind::IMPORT => {
                if has_package_id {
                    new_compiler_diagnostic(
                        diag::Imported_via_0_from_file_1_with_packageId_2,
                        args![
                            reference_text,
                            file_name,
                            reference_location.package_id.string()
                        ],
                    )
                } else {
                    new_compiler_diagnostic(
                        diag::Imported_via_0_from_file_1,
                        args![reference_text, file_name],
                    )
                }
            }
            FileIncludeKind::REFERENCE_FILE => new_compiler_diagnostic(
                diag::Referenced_via_0_from_file_1,
                args![reference_text, file_name],
            ),
            FileIncludeKind::TYPE_REFERENCE_DIRECTIVE => {
                if has_package_id {
                    new_compiler_diagnostic(
                        diag::Type_library_referenced_via_0_from_file_1_with_packageId_2,
                        args![
                            reference_text,
                            file_name,
                            reference_location.package_id.string()
                        ],
                    )
                } else {
                    new_compiler_diagnostic(
                        diag::Type_library_referenced_via_0_from_file_1,
                        args![reference_text, file_name],
                    )
                }
            }
            FileIncludeKind::LIB_REFERENCE_DIRECTIVE => new_compiler_diagnostic(
                diag::Library_referenced_via_0_from_file_1,
                args![reference_text, file_name],
            ),
            // `get_reference_location` gives no location for these kinds.
            FileIncludeKind::ROOT_FILE
            | FileIncludeKind::LIB_FILE
            | FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE => nil_diagnostic(),
        }
    }

    // Go: fileInclude.go:258 (*FileIncludeReason).toRelatedInfo
    // PORT: Go nil is `None`.
    #[must_use]
    pub fn to_related_info(&self, ast: &Ast, program: &Program) -> Option<Diagnostic> {
        if self.is_referenced_file() {
            return self.compute_reference_file_related_info(ast, program);
        }
        // PORT: Go's other reasons point into the configuration file; there
        // is none (D-049).
        None
    }

    // Go: fileInclude.go:303 (*FileIncludeReason).computeReferenceFileRelatedInfo
    #[must_use]
    pub fn compute_reference_file_related_info(
        &self,
        ast: &Ast,
        program: &Program,
    ) -> Option<Diagnostic> {
        let reference_location = program
            .processed_files
            .include_processor
            .get_reference_location(ast, self, program)?;
        Some(match self.kind {
            FileIncludeKind::IMPORT => reference_location.diagnostic_at(
                ast,
                diag::File_is_included_via_import_here,
                args![],
            ),
            FileIncludeKind::REFERENCE_FILE => reference_location.diagnostic_at(
                ast,
                diag::File_is_included_via_reference_here,
                args![],
            ),
            FileIncludeKind::TYPE_REFERENCE_DIRECTIVE => reference_location.diagnostic_at(
                ast,
                diag::File_is_included_via_type_library_reference_here,
                args![],
            ),
            FileIncludeKind::LIB_REFERENCE_DIRECTIVE => reference_location.diagnostic_at(
                ast,
                diag::File_is_included_via_library_reference_here,
                args![],
            ),
            // `get_reference_location` gives no location for these kinds.
            FileIncludeKind::ROOT_FILE
            | FileIncludeKind::LIB_FILE
            | FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE => return None,
        })
    }
}

/// The diagnostic of the Go nil message (`NIL_MESSAGE`): the neutral value
/// where Go panics, after an internal error is latched; the program then
/// publishes nothing.
pub(crate) fn nil_diagnostic() -> Diagnostic {
    new_compiler_diagnostic(crate::ast::NIL_MESSAGE, args![])
}
