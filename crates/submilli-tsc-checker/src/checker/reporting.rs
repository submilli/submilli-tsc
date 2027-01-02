//! The diagnostic collections of a checker, and adding errors, suggestions and
//! deprecation notes to them. Text and codes are the `diag` catalog.
//!
//! PORT: Go `c.error(...)` returns the `*ast.Diagnostic` it already added, and
//! some Go callers mutate it afterwards (`AddRelatedInfo`). Our `Diagnostic`
//! is owned, so most of those callers build the diagnostic with
//! `new_diagnostic_for_node`, finish it, then call `add_diagnostic`, the same
//! effects in the same order as Go. Functions
//! that return the Go `*ast.Diagnostic` return a clone of the stored one.
//! Since tsgo#4825, `add` returns an equal stored diagnostic when there is one,
//! and Go compares the diagnostic before the caller changes it. The functions
//! that #4825 changed, and the helpers whose change depends on a caller
//! value, add first and then change the stored diagnostic that `add` returns.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:14219 GetDiagnostics
    pub fn get_diagnostics_exported(&mut self, source_file: Node) -> Vec<Diagnostic> {
        self.get_diagnostics(source_file, false)
    }

    // Go: checker/checker.go:14223 GetSuggestionDiagnostics
    pub fn get_suggestion_diagnostics(&mut self, source_file: Node) -> Vec<Diagnostic> {
        self.get_diagnostics(source_file, true)
    }

    // Go: checker/checker.go:14227 getDiagnostics
    // PORT: the Go `collection *ast.DiagnosticsCollection` pointer is `is_suggestion`
    // (true selects `suggestion_diagnostics`, false selects `diagnostics`).
    // PORT: Go's context and its cancellation checks went with the threads
    // (DEL-006).
    pub fn get_diagnostics(&mut self, source_file: Node, is_suggestion: bool) -> Vec<Diagnostic> {
        let check_unused = self.compiler_options.no_unused_locals.is_true()
            || self.compiler_options.no_unused_parameters.is_true()
            || is_suggestion;
        self.check_source_file(source_file, check_unused);
        // Go (#4825) passes the source file, not its name.
        if is_suggestion {
            self.suggestion_diagnostics
                .get_diagnostics_for_file(self.ast, source_file)
        } else {
            self.diagnostics
                .get_diagnostics_for_file(self.ast, source_file)
        }
    }

    // Go: checker/checker.go:14237 GetGlobalDiagnostics
    pub fn get_global_diagnostics(&mut self) -> Vec<Diagnostic> {
        self.produce_deferred_diagnostics();
        self.diagnostics.get_global_diagnostics(self.ast)
    }

    // Go: checker/checker.go:14243 addDeferredDiagnostic
    pub fn add_deferred_diagnostic(&mut self, callback: Rc<dyn Fn(&mut Checker)>) {
        self.deferred_diagnostic_callbacks.push(callback);
    }

    // Go: checker/checker.go:14247 produceDeferredDiagnostics
    pub fn produce_deferred_diagnostics(&mut self) {
        let callbacks = self.deferred_diagnostic_callbacks.clone();
        for cb in callbacks {
            cb(self);
        }
        self.deferred_diagnostic_callbacks = Vec::new();
    }

    // Go: checker/checker.go:14254 addDiagnostic
    // PORT: Go (#4825) returns the stored `*ast.Diagnostic`: an equal one that is
    // already in the collection, or this one. A caller that changes the result
    // changes the stored diagnostic. Here `Some` is the stored diagnostic. `None`
    // means it was discarded: Go then returns it unstored, and a change to it is
    // not seen.
    pub fn add_diagnostic(&mut self, diagnostic: Diagnostic) -> Option<&mut Diagnostic> {
        self.spend_diagnostic(&diagnostic);
        // Discard diagnostics created while at the maximum number of recursive TypeToString invocations.
        if self.serialization_level < MAX_SERIALIZATION_LEVEL {
            return self.diagnostics.add(self.ast, diagnostic).ok();
        }
        None
    }

    // Go: checker/checker.go:14262 addSuggestionDiagnostic
    // PORT: the stored diagnostic, or `None` when discarded (see `add_diagnostic`).
    pub fn add_suggestion_diagnostic(&mut self, diagnostic: Diagnostic) -> Option<&mut Diagnostic> {
        // Discard diagnostics created while at the maximum number of recursive TypeToString invocations.
        if self.serialization_level < MAX_SERIALIZATION_LEVEL {
            return self.suggestion_diagnostics.add(self.ast, diagnostic).ok();
        }
        None
    }

    // Go: checker/checker.go:14270 error
    // PORT: Go (#4825) returns `c.addDiagnostic(...)`, the stored diagnostic or the
    // discarded one. Here the result is a clone of it. A caller that changes the
    // stored diagnostic calls `add_diagnostic` and changes the one it returns.
    pub fn error(
        &mut self,
        location: Node,
        message: &'static Message,
        args: Vec<String>,
    ) -> Diagnostic {
        let diagnostic = new_diagnostic_for_node(self.ast, location, message, args);
        self.spend_diagnostic(&diagnostic);
        // Inlined `c.addDiagnostic`, so the discarded diagnostic can be returned.
        if self.serialization_level < MAX_SERIALIZATION_LEVEL {
            return match self.diagnostics.add(self.ast, diagnostic) {
                Ok(stored) => stored.clone(),
                Err(unstored) => unstored,
            };
        }
        diagnostic
    }
    // Go: checker/checker.go:14280 errorOrSuggestion
    pub fn error_or_suggestion(
        &mut self,
        is_error: bool,
        location: Node,
        message: &'static Message,
        args: Vec<String>,
    ) {
        self.add_error_or_suggestion(
            is_error,
            new_diagnostic_for_node(self.ast, location, message, args),
        );
    }

    // Go: checker/checker.go:14284 errorAndMaybeSuggestAwait
    // PORT: Go adds the related info to the diagnostic that `c.error` returns:
    // the stored one (#4825: it can be an equal one added before). `c.error` is
    // inlined so the related info goes on the stored diagnostic. The result is a
    // clone of it.
    pub fn error_and_maybe_suggest_await(
        &mut self,
        location: Node,
        maybe_missing_await: bool,
        message: &'static Message,
        args: Vec<String>,
    ) -> Diagnostic {
        let mut diagnostic = new_diagnostic_for_node(self.ast, location, message, args);
        self.spend_diagnostic(&diagnostic);
        let related = maybe_missing_await.then(|| {
            create_diagnostic_for_node(
                self.ast,
                location,
                diag::Did_you_forget_to_use_await,
                args![],
            )
        });
        if self.serialization_level < MAX_SERIALIZATION_LEVEL {
            return match self.diagnostics.add(self.ast, diagnostic) {
                Ok(stored) => {
                    stored.add_related_info(related);
                    stored.clone()
                }
                Err(mut unstored) => {
                    unstored.add_related_info(related);
                    unstored
                }
            };
        }
        diagnostic.add_related_info(related);
        diagnostic
    }

    // Go: checker/checker.go:14292 addErrorOrSuggestion
    pub fn add_error_or_suggestion(&mut self, is_error: bool, diagnostic: Diagnostic) {
        if is_error {
            self.add_diagnostic(diagnostic);
        } else {
            let mut suggestion = diagnostic;
            suggestion.set_category(crate::diagnostics::Category::Suggestion);
            self.add_suggestion_diagnostic(suggestion);
        }
    }

    // Go: checker/checker.go:14302 IsDeprecatedDeclaration
    // PERF: U4 (CH7). A node of a store without the flag is not deprecated
    // (`frozen_store_lacks_deprecated_tag`), so the cached combined flags
    // are not read. That cache is a one-entry memo of a pure function, so
    // skipping its update changes no result.
    pub fn is_deprecated_declaration(&mut self, declaration: Node) -> bool {
        if frozen_store_lacks_deprecated_tag(self.ast, declaration) {
            debug_assert!(
                !get_combined_node_flags(self.ast, declaration)
                    .intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
            );
            return false;
        }
        let flags = self.get_combined_node_flags_cached(declaration);
        is_deprecated_declaration_with_cached_flags(self.ast, declaration, flags)
    }

    // Go: checker/checker.go:14306 addDeprecatedSuggestion
    pub fn add_deprecated_suggestion(
        &mut self,
        location: Node,
        declarations: &[Node],
        deprecated_entity: &str,
    ) -> Diagnostic {
        let diagnostic = new_diagnostic_for_node(
            self.ast,
            location,
            diag::X_0_is_deprecated,
            args![deprecated_entity],
        );
        self.add_deprecated_suggestion_worker(declarations, diagnostic)
    }

    // Go: checker/checker.go:14311 addDeprecatedSuggestionWorker
    // PORT: takes the diagnostic by value. Go (#4825) returns
    // `c.addSuggestionDiagnostic(diagnostic)`, the stored diagnostic or the
    // discarded one. Here the result is a clone of it.
    pub fn add_deprecated_suggestion_worker(
        &mut self,
        declarations: &[Node],
        mut diagnostic: Diagnostic,
    ) -> Diagnostic {
        for &declaration in declarations {
            let deprecated_tag = get_js_doc_deprecated_tag(self.ast, declaration);
            if deprecated_tag.is_some() {
                diagnostic.add_related_info(Some(new_diagnostic_for_node(
                    self.ast,
                    deprecated_tag,
                    diag::The_declaration_was_marked_as_deprecated_here,
                    args![],
                )));
                break;
            }
        }
        // Inlined `c.addSuggestionDiagnostic`, so the discarded diagnostic can be returned.
        if self.serialization_level < MAX_SERIALIZATION_LEVEL {
            return match self.suggestion_diagnostics.add(self.ast, diagnostic) {
                Ok(stored) => stored.clone(),
                Err(unstored) => unstored,
            };
        }
        diagnostic
    }

    // Go: checker/checker.go:14322 isDeprecatedSymbol
    pub fn is_deprecated_symbol(&mut self, symbol: SymbolId) -> bool {
        let parent_symbol = self.get_parent_of_symbol(symbol);
        let declarations = self.sym(symbol).declarations.clone();
        if parent_symbol.is_some() && declarations.len() > 1 {
            if self
                .sym(parent_symbol)
                .flags
                .intersects(SymbolFlags::INTERFACE)
            {
                for &d in &declarations {
                    if self.is_deprecated_declaration(d) {
                        return true;
                    }
                }
                return false;
            } else {
                for &d in &declarations {
                    if !self.is_deprecated_declaration(d) {
                        return false;
                    }
                }
                return true;
            }
        }
        let value_declaration = self.sym(symbol).value_declaration;
        if value_declaration.is_some() && self.is_deprecated_declaration(value_declaration) {
            return true;
        }
        if declarations.is_empty() {
            return false;
        }
        for &d in &declarations {
            if !self.is_deprecated_declaration(d) {
                return false;
            }
        }
        true
    }

    // Go: checker/checker.go:14334 hasParseDiagnostics
    pub fn has_parse_diagnostics(&self, source_file: Node) -> bool {
        !source_file_info(self.ast, source_file)
            .diagnostics
            .is_empty()
    }
}
