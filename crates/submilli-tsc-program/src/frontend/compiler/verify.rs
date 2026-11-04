//! Go `internal/compiler/program.go` lines 724 to 1289: the compiler option
//! checks that remain without a configuration file, emit and the removed
//! options (`verifyCompilerOptions`, D-049). With no configuration file, a
//! Go option diagnostic has no location.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::frontend::prelude::*;

impl Program {
    // Go: program.go:957 createCompilerOptionsDiagnostic (closure)
    fn add_option_diagnostic(&mut self, message: &'static Message, args: Vec<String>) {
        self.program_diagnostics
            .push(new_compiler_diagnostic(message, args));
    }

    // Go: program.go:914 (*Program).verifyCompilerOptions (ts#64581: external outputs, ts#64832)
    pub fn verify_compiler_options(&mut self) {
        // PORT: Go holds a `*core.CompilerOptions`. The `Rc` is cloned so
        // `self` can be borrowed mutably.
        let options: Rc<CompilerOptions> = self.opts.config.compiler_options().clone();

        if options.strict_property_initialization.is_true()
            && !options.get_strict_option_value(options.strict_null_checks)
        {
            self.add_option_diagnostic(
                diag::Option_0_cannot_be_specified_without_specifying_option_1,
                args!["strictPropertyInitialization", "strictNullChecks"],
            );
        }
        if options.exact_optional_property_types.is_true()
            && !options.get_strict_option_value(options.strict_null_checks)
        {
            self.add_option_diagnostic(
                diag::Option_0_cannot_be_specified_without_specifying_option_1,
                args!["exactOptionalPropertyTypes", "strictNullChecks"],
            );
        }

        // PORT: Go `options.Paths.Entries()` walks the ordered map. A nil
        // substitution slice is `None`.
        if let Some(paths) = &options.paths {
            for (key, value) in paths {
                // !!! This code does not handle cases where where the path mappings have the wrong types,
                // as that information is mostly lost during the parsing process.
                if !has_zero_or_one_asterisk_character(key) {
                    self.add_option_diagnostic(
                        diag::Pattern_0_can_have_at_most_one_Asterisk_character,
                        args![key],
                    );
                }
                match value {
                    None => {
                        self.add_option_diagnostic(
                            diag::Substitutions_for_pattern_0_should_be_an_array,
                            args![key],
                        );
                    }
                    Some(value) if value.is_empty() => {
                        self.add_option_diagnostic(
                            diag::Substitutions_for_pattern_0_shouldn_t_be_an_empty_array,
                            args![key],
                        );
                    }
                    Some(_) => {}
                }
                // Go ranges over a nil slice as zero items.
                for subst in value.iter().flatten() {
                    if !has_zero_or_one_asterisk_character(subst) {
                        self.add_option_diagnostic(
                            diag::Substitution_0_in_pattern_1_can_have_at_most_one_Asterisk_character,
                            args![subst, key],
                        );
                    }
                    if !path_is_relative(subst) && !path_is_absolute(subst) {
                        self.add_option_diagnostic(
                            diag::Non_relative_paths_are_not_allowed_Did_you_forget_a_leading_Slash,
                            args![],
                        );
                    } else if crate::frontend::nativepath::is_network_path(
                        &get_normalized_absolute_path(subst, &self.get_current_directory()),
                    ) {
                        // ts#64832
                        self.add_option_diagnostic(
                            diag::Network_path_0_is_not_supported,
                            args![subst],
                        );
                    }
                }
            }
        }

        if (options.isolated_modules.is_true() || options.verbatim_module_syntax.is_true())
            && options.preserve_const_enums.is_false()
        {
            let option = if options.verbatim_module_syntax.is_true() {
                "verbatimModuleSyntax"
            } else {
                "isolatedModules"
            };
            self.add_option_diagnostic(
                diag::Option_preserveConstEnums_cannot_be_disabled_when_0_is_enabled,
                args![option, "preserveConstEnums"],
            );
        }
    }
}

// Go: program.go:1468 hasZeroOrOneAsteriskCharacter
pub fn has_zero_or_one_asterisk_character(str: &str) -> bool {
    let mut seen_asterisk = false;
    for ch in str.chars() {
        if ch == '*' {
            if !seen_asterisk {
                seen_asterisk = true;
            } else {
                // have already seen asterisk
                return false;
            }
        }
    }
    true
}
