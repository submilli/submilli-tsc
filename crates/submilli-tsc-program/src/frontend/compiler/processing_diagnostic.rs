//! Go `internal/compiler/processingDiagnostic.go`: diagnostics found while
//! files are loaded. They become real diagnostics after the program is built.

use crate::frontend::prelude::*;
use submilli_tsc_core::budget::Counter;

/// Go `processingDiagnosticKind`.
// PORT: Go `int` enum with iota constants, an enum like `FileIncludeKind`
// (a kind Go does not name is not representable). The variants keep the Go
// constant names.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProcessingDiagnosticKind {
    #[default]
    UNKNOWN_REFERENCE = 0,
    EXPLAINING_FILE_INCLUDE = 1,
}

/// Go `processingDiagnostic.data any`.
// PORT: Go stores a `*FileIncludeReason` or an `*includeExplainingDiagnostic`
// in an `any` field. `asFileIncludeReason` and
// `asIncludeExplainingDiagnostic` are the `match` arms.
#[derive(Clone)]
pub enum ProcessingDiagnosticData {
    FileIncludeReason(Rc<FileIncludeReason>),
    IncludeExplaining(IncludeExplainingDiagnostic),
}

/// Go `processingDiagnostic`.
// PORT: Go shares `*processingDiagnostic`; callers hold `Rc<ProcessingDiagnostic>`.
#[derive(Clone)]
pub struct ProcessingDiagnostic {
    pub kind: ProcessingDiagnosticKind,
    pub data: ProcessingDiagnosticData,
}

/// Go `includeExplainingDiagnostic`.
// PORT: Go `file == ""` is an empty `Path`. Go nil `diagnosticReason` is
// `None`. Go `args []any` are formatted strings.
#[derive(Clone)]
pub struct IncludeExplainingDiagnostic {
    pub file: Path,
    pub diagnostic_reason: Option<Rc<FileIncludeReason>>,
    pub message: &'static Message,
    pub args: Vec<String>,
}

impl ProcessingDiagnostic {
    // Go: processingDiagnostic.go:43 (*processingDiagnostic).toDiagnostic
    pub fn to_diagnostic(&self, ast: &Ast, program: &Program) -> Diagnostic {
        match self.kind {
            ProcessingDiagnosticKind::UNKNOWN_REFERENCE => {
                let Some(r) = self.as_file_include_reason() else {
                    ast.fail(
                        "ProcessingDiagnostic::to_diagnostic: the data is not a FileIncludeReason",
                    );
                    return nil_diagnostic();
                };
                // `get_referenced_location` latched its own failure.
                let Some(loc) = r.get_referenced_location(ast, program) else {
                    return nil_diagnostic();
                };
                // PORT: Go reads `loc.ref.FileName`; `ref` is not nil for
                // these kinds. Where it is, Go dereferences nil.
                let ReferenceAt::Reference(reference) = &loc.at else {
                    ast.fail(
                        "ProcessingDiagnostic::to_diagnostic: the reference location has no file \
                         reference",
                    );
                    return nil_diagnostic();
                };
                match r.kind {
                    FileIncludeKind::TYPE_REFERENCE_DIRECTIVE => loc.diagnostic_at(
                        ast,
                        diag::Cannot_find_type_definition_file_for_0,
                        args![reference.file_name],
                    ),
                    FileIncludeKind::LIB_REFERENCE_DIRECTIVE => {
                        let lib_name = to_file_name_lower_case(&reference.file_name);
                        let without_prefix = lib_name.strip_prefix("lib.").unwrap_or(&lib_name);
                        let unqualified_lib_name = without_prefix
                            .strip_suffix(".d.ts")
                            .unwrap_or(without_prefix);
                        let suggestion = get_spelling_suggestion_for_strings(
                            unqualified_lib_name,
                            LIB_MAP.iter().map(|(name, _)| (*name).to_string()),
                            |_| true,
                        );
                        let message = if !suggestion.is_empty() {
                            diag::Cannot_find_lib_definition_for_0_Did_you_mean_1
                        } else {
                            diag::Cannot_find_lib_definition_for_0
                        };
                        loc.diagnostic_at(ast, message, args![lib_name, suggestion])
                    }
                    _ => {
                        // Go panics: only these kinds are unknown references.
                        ast.fail("ProcessingDiagnostic::to_diagnostic: unknown include kind");
                        nil_diagnostic()
                    }
                }
            }
            ProcessingDiagnosticKind::EXPLAINING_FILE_INCLUDE => {
                self.create_diagnostic_explaining_file(ast, program)
            }
        }
    }

    // Go: processingDiagnostic.go:28 (*processingDiagnostic).asFileIncludeReason
    /// `None` where Go's type assertion panics.
    pub fn as_file_include_reason(&self) -> Option<&Rc<FileIncludeReason>> {
        match &self.data {
            ProcessingDiagnosticData::FileIncludeReason(r) => Some(r),
            ProcessingDiagnosticData::IncludeExplaining(_) => None,
        }
    }

    // Go: processingDiagnostic.go:39 (*processingDiagnostic).asIncludeExplainingDiagnostic
    /// `None` where Go's type assertion panics.
    pub fn as_include_explaining_diagnostic(&self) -> Option<&IncludeExplainingDiagnostic> {
        match &self.data {
            ProcessingDiagnosticData::IncludeExplaining(d) => Some(d),
            ProcessingDiagnosticData::FileIncludeReason(_) => None,
        }
    }

    // Go: processingDiagnostic.go:70 (*processingDiagnostic).createDiagnosticExplainingFile
    pub fn create_diagnostic_explaining_file(&self, ast: &Ast, program: &Program) -> Diagnostic {
        let Some(diag) = self.as_include_explaining_diagnostic() else {
            ast.fail(
                "ProcessingDiagnostic::create_diagnostic_explaining_file: the data is not an \
                 includeExplainingDiagnostic",
            );
            return nil_diagnostic();
        };
        // PORT: Go nil slices are `None`, so the `!= nil` checks stay exact.
        let mut include_details: Option<Vec<Diagnostic>> = None;
        let mut related_info: Option<Vec<Diagnostic>> = None;
        let mut redirect_info: Option<Vec<Diagnostic>> = None;
        let mut preferred_location: Option<Rc<FileIncludeReason>> = None;
        // PORT: Go `collections.Set[*FileIncludeReason]` keys by pointer.
        let mut seen_reasons: FxHashSet<*const FileIncludeReason> = FxHashSet::default();
        if let Some(reason) = &diag.diagnostic_reason
            && reason.is_referenced_file()
        {
            preferred_location = Some(reason.clone());
        }

        // PORT: the Go closures `processRelatedInfo` and `processInclude`
        // capture locals by reference. Here they take the locals as arguments.
        let process_related_info =
            |include_reason: &Rc<FileIncludeReason>,
             preferred_location: &mut Option<Rc<FileIncludeReason>>,
             related_info: &mut Option<Vec<Diagnostic>>| {
                if preferred_location.is_none() && include_reason.is_referenced_file() {
                    *preferred_location = Some(include_reason.clone());
                } else if !preferred_location
                    .as_ref()
                    .is_some_and(|p| Rc::ptr_eq(p, include_reason))
                {
                    let info =
                        program
                            .include_processor
                            .get_related_info(ast, include_reason, program);
                    if let Some(info) = info {
                        related_info.get_or_insert_with(Vec::new).push(info);
                    }
                }
            };
        let process_include =
            |include_reason: &Rc<FileIncludeReason>,
             seen_reasons: &mut FxHashSet<*const FileIncludeReason>,
             include_details: &mut Option<Vec<Diagnostic>>,
             preferred_location: &mut Option<Rc<FileIncludeReason>>,
             related_info: &mut Option<Vec<Diagnostic>>| {
                if !seen_reasons.insert(Rc::as_ptr(include_reason)) {
                    return;
                }
                include_details
                    .get_or_insert_with(Vec::new)
                    .push(include_reason.to_diagnostic(ast, program, false, ""));
                process_related_info(include_reason, preferred_location, related_info);
            };

        // !!! todo sheetal caching

        if !diag.file.is_empty() {
            let reasons: Vec<Rc<FileIncludeReason>> = program
                .include_processor
                .file_include_reasons
                .get(&diag.file)
                .cloned()
                .unwrap_or_default();
            // Each diagnostic about a file explains every reason the file
            // has, which for n casings of its name is n diagnostics of n
            // reasons (D-076).
            if ast
                .budget()
                .charge(
                    Counter::IncludeReasonCopies,
                    u64::try_from(reasons.len()).unwrap_or(u64::MAX),
                )
                .is_err()
            {
                return nil_diagnostic();
            }
            include_details = Some(Vec::with_capacity(reasons.len()));
            for reason in &reasons {
                process_include(
                    reason,
                    &mut seen_reasons,
                    &mut include_details,
                    &mut preferred_location,
                    &mut related_info,
                );
            }
            redirect_info = Some(
                program
                    .include_processor
                    .explain_redirect_and_implied_format_for_collection(program, &diag.file),
            );
        }
        if let Some(reason) = &diag.diagnostic_reason {
            process_include(
                reason,
                &mut seen_reasons,
                &mut include_details,
                &mut preferred_location,
                &mut related_info,
            );
        }
        let mut chain: Option<Vec<Diagnostic>> = None;
        if let Some(include_details) = include_details
            && (preferred_location.is_none() || seen_reasons.len() != 1)
        {
            let mut file_reason =
                new_compiler_diagnostic(diag::The_file_is_in_the_program_because_Colon, args![]);
            file_reason.set_message_chain(include_details);
            chain = Some(vec![file_reason]);
        }
        // PORT: Go `append(nil, empty...)` stays nil, so an empty
        // `redirectInfo` does not create the chain.
        if let Some(redirect_info) = redirect_info
            && !redirect_info.is_empty()
        {
            chain.get_or_insert_with(Vec::new).extend(redirect_info);
        }

        let mut result: Option<Diagnostic> = None;
        if let Some(preferred_location) = &preferred_location {
            // `get_reference_location` latched its own failure.
            result = Some(
                match program.include_processor.get_reference_location(
                    ast,
                    preferred_location,
                    program,
                ) {
                    Some(location) => location.diagnostic_at(ast, diag.message, diag.args.clone()),
                    None => nil_diagnostic(),
                },
            );
        }
        let mut result =
            result.unwrap_or_else(|| new_compiler_diagnostic(diag.message, diag.args.clone()));
        if let Some(chain) = chain {
            result.set_message_chain(chain);
        }
        if let Some(related_info) = related_info {
            result.set_related_info(related_info);
        }
        result
    }
}
