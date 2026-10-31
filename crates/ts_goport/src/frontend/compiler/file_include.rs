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
    program: &NewProgram,
) -> String {
    let directory_root = &directory[..get_root_length(directory)];
    let file_root = &file_name[..get_root_length(file_name)];
    if directory_root.is_empty()
        || !directory_root
            .trim_end_matches('/')
            .eq_ignore_ascii_case(file_root.trim_end_matches('/'))
    {
        return file_name.to_string();
    }
    get_relative_path_from_directory(
        directory,
        file_name,
        &ComparePathsOptions {
            use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
            current_directory: directory.to_string(),
        },
    )
}

// Go: fileInclude.go:14 fileIncludeKind
// PORT: Go `int` enum with iota constants. The newtype keeps the Go order,
// so `is_referenced_file` can compare with `<=`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIncludeKind(pub i32);

impl FileIncludeKind {
    // References from file
    pub const IMPORT: FileIncludeKind = FileIncludeKind(0);
    pub const REFERENCE_FILE: FileIncludeKind = FileIncludeKind(1);
    pub const TYPE_REFERENCE_DIRECTIVE: FileIncludeKind = FileIncludeKind(2);
    pub const LIB_REFERENCE_DIRECTIVE: FileIncludeKind = FileIncludeKind(3);

    pub const ROOT_FILE: FileIncludeKind = FileIncludeKind(4);
    pub const LIB_FILE: FileIncludeKind = FileIncludeKind(5);
    pub const AUTOMATIC_TYPE_DIRECTIVE_FILE: FileIncludeKind = FileIncludeKind(6);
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
// PORT: `node` is `Node::NIL` for the Go nil. `ref_` is `None` for the Go nil.
#[derive(Clone)]
pub struct ReferenceFileLocation {
    pub file: Rc<ParsedSourceFile>,
    pub node: Node,
    pub ref_: Option<FileReference>,
    pub package_id: PackageId,
}

impl ReferenceFileLocation {
    // Go: fileInclude.go:52 (*referenceFileLocation).text
    #[must_use]
    pub fn text(&self, ast: &Ast) -> String {
        if !self.node.is_nil() {
            if !node_is_synthesized(ast, self.node) {
                let text = self.file.text();
                text[skip_trivia(text, self.node.loc(ast).pos()) as usize
                    ..self.node.end(ast) as usize]
                    .to_string()
            } else {
                format!("\"{}\"", self.node.text(ast))
            }
        } else {
            let range = self
                .ref_
                .as_ref()
                .expect("reference location without a node or a reference")
                .range;
            self.file.text()[range.pos() as usize..range.end() as usize].to_string()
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
        if !self.node.is_nil() {
            new_diagnostic(
                self.file.root,
                TextRange::new(
                    skip_trivia(
                        &source_file_text(ast, self.file.root),
                        self.node.loc(ast).pos(),
                    ),
                    self.node.end(ast),
                ),
                message,
                args,
            )
        } else {
            let range = self
                .ref_
                .as_ref()
                .expect("reference location without a node or a reference")
                .range;
            new_diagnostic(self.file.root, range, message, args)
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
    #[must_use]
    pub fn as_referenced_file_data(&self) -> &ReferencedFileData {
        match &self.data {
            FileIncludeData::ReferencedFile(data) => data,
            _ => panic!("interface conversion: FileIncludeReason data is not *referencedFileData"),
        }
    }

    // Go: fileInclude.go:93 (*FileIncludeReason).asAutomaticTypeDirectiveFileData
    #[must_use]
    pub fn as_automatic_type_directive_file_data(&self) -> &AutomaticTypeDirectiveFileData {
        match &self.data {
            FileIncludeData::AutomaticTypeDirectiveFile(data) => data,
            _ => panic!(
                "interface conversion: FileIncludeReason data is not *automaticTypeDirectiveFileData"
            ),
        }
    }

    // Go: fileInclude.go:97 (*FileIncludeReason).getReferencedLocation
    // PORT: Go dereferences a nil file or resolution and panics; `expect`
    // does the same.
    #[must_use]
    pub fn get_referenced_location(
        &self,
        ast: &Ast,
        program: &NewProgram,
    ) -> ReferenceFileLocation {
        let ref_ = self.as_referenced_file_data();
        let file = program
            .get_source_file_by_path(&ref_.file)
            .expect("referenced file is not in the program");
        match self.kind {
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
                let resolution = program
                    .get_resolved_module_from_module_specifier(ast, &*file, specifier)
                    .expect("import reason without a resolved module");
                ReferenceFileLocation {
                    file,
                    node: specifier,
                    ref_: None,
                    package_id: resolution.package_id.clone(),
                }
            }
            FileIncludeKind::REFERENCE_FILE => {
                let r = file.referenced_files[ref_.index].clone();
                ReferenceFileLocation {
                    file,
                    node: Node::NIL,
                    ref_: Some(r),
                    package_id: PackageId::default(),
                }
            }
            FileIncludeKind::TYPE_REFERENCE_DIRECTIVE => {
                let r = file.type_reference_directives[ref_.index].clone();
                ReferenceFileLocation {
                    file,
                    node: Node::NIL,
                    ref_: Some(r),
                    package_id: PackageId::default(),
                }
            }
            FileIncludeKind::LIB_REFERENCE_DIRECTIVE => {
                let r = file.lib_reference_directives[ref_.index].clone();
                ReferenceFileLocation {
                    file,
                    node: Node::NIL,
                    ref_: Some(r),
                    package_id: PackageId::default(),
                }
            }
            _ => panic!("unknown reason: {}", self.kind.0),
        }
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
        program: &NewProgram,
        relative_file_name: bool,
        relative_to: &str,
    ) -> Diagnostic {
        let key = IncludeReasonDiagnosticKey {
            reason: std::ptr::from_ref(self),
            relative_file_name,
            relative_to: relative_to.to_string(),
        };
        let reason_diagnostics = &program.include_processor.reason_diagnostics;
        if let Some(diagnostic) = reason_diagnostics.borrow().get(&key) {
            return diagnostic.clone();
        }
        // PORT: the borrow is released while the diagnostic is computed.
        let diagnostic = self.compute_diagnostic(ast, program, &|file_name: &str| {
            if relative_file_name {
                return relative_file_name_from_directory(relative_to, file_name, program);
            }
            file_name.to_string()
        });
        reason_diagnostics
            .borrow_mut()
            .entry(key)
            .or_insert(diagnostic)
            .clone()
    }

    // Go: fileInclude.go:165 (*FileIncludeReason).computeDiagnostic
    #[must_use]
    pub fn compute_diagnostic(
        &self,
        ast: &Ast,
        program: &NewProgram,
        to_file_name: &dyn Fn(&str) -> String,
    ) -> Diagnostic {
        if self.is_referenced_file() {
            return self.compute_reference_file_diagnostic(ast, program, to_file_name);
        }
        match self.kind {
            FileIncludeKind::ROOT_FILE => {
                new_compiler_diagnostic(diag::Root_file_specified_for_compilation, args![])
            }
            FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE => {
                let data = self.as_automatic_type_directive_file_data();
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
            _ => panic!("unknown reason: {}", self.kind.0),
        }
    }

    // Go: fileInclude.go:219 (*FileIncludeReason).computeReferenceFileDiagnostic
    #[must_use]
    pub fn compute_reference_file_diagnostic(
        &self,
        ast: &Ast,
        program: &NewProgram,
        to_file_name: &dyn Fn(&str) -> String,
    ) -> Diagnostic {
        let reference_location = program
            .processed_files
            .include_processor
            .get_reference_location(ast, self, program);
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
            _ => panic!("unknown reason: {}", self.kind.0),
        }
    }

    // Go: fileInclude.go:258 (*FileIncludeReason).toRelatedInfo
    // PORT: Go nil is `None`.
    #[must_use]
    pub fn to_related_info(&self, ast: &Ast, program: &NewProgram) -> Option<Diagnostic> {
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
        program: &NewProgram,
    ) -> Option<Diagnostic> {
        let reference_location = program
            .processed_files
            .include_processor
            .get_reference_location(ast, self, program);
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
            _ => panic!("unknown reason: {}", self.kind.0),
        })
    }
}
