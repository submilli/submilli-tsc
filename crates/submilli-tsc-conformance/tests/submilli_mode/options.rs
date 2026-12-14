//! Whether a case asks for options `submilli` mode does not have
//! (`option-mismatch`, D-852). `submilli` mode reads no option of a case:
//! both its check and the oracle's use the product's options, so the
//! comparison is always of one program. A case is `option-mismatch` when a
//! directive sets an option the checker reads to a value other than the
//! product's (any of its values, for a directive that varies one): its
//! committed `pin` result, of its own options, then says nothing of the
//! product. `target`, `module`, `moduleResolution` and `lib` are absent from
//! both modes (D-025, D-049), and options of emit, of the harness or of
//! messages alone change no diagnostic of a check, so none of them is
//! listed.

/// The options of the checker that `submilli` mode fixes, by the lowercase
/// name a directive gives, with the value it fixes them to
/// (`front_end::submilli_options`: `strict` and the options it implies,
/// TypeScript's §13 rules of `docs/divergences.md`, and the defaults the
/// product keeps).
const FIXED: &[(&str, &str)] = &[
    ("strict", "true"),
    ("alwaysstrict", "true"),
    ("noimplicitany", "true"),
    ("noimplicitthis", "true"),
    ("strictbindcallapply", "true"),
    ("strictbuiltiniteratorreturn", "true"),
    ("strictfunctiontypes", "true"),
    ("strictnullchecks", "true"),
    ("strictpropertyinitialization", "true"),
    ("useunknownincatchvariables", "true"),
    ("noimplicitreturns", "true"),
    ("allowunreachablecode", "false"),
    ("nofallthroughcasesinswitch", "true"),
    ("moduledetection", "force"),
    ("usedefineforclassfields", "true"),
    ("allowjs", "false"),
    ("checkjs", "false"),
    ("declaration", "false"),
    ("emitdeclarationonly", "false"),
    ("emitdecoratormetadata", "false"),
    ("exactoptionalpropertytypes", "false"),
    ("experimentaldecorators", "false"),
    ("isolateddeclarations", "false"),
    ("isolatedmodules", "false"),
    ("keyofstringsonly", "false"),
    ("nocheck", "false"),
    ("noimplicitoverride", "false"),
    ("noimplicitusestrict", "false"),
    ("nolib", "false"),
    ("nopropertyaccessfromindexsignature", "false"),
    ("nostrictgenericchecks", "false"),
    ("nouncheckedindexedaccess", "false"),
    ("nounusedlocals", "false"),
    ("nounusedparameters", "false"),
    ("preserveconstenums", "false"),
    ("suppressexcesspropertyerrors", "false"),
    ("suppressimplicitanyindexerrors", "false"),
    ("verbatimmodulesyntax", "false"),
    ("allowarbitraryextensions", "false"),
    ("allowimportingtsextensions", "false"),
    ("allowumdglobalaccess", "false"),
    ("erasablesyntaxonly", "false"),
    ("nouncheckedsideeffectimports", "true"),
    ("resolvejsonmodule", "true"),
    ("skipdefaultlibcheck", "true"),
    ("skiplibcheck", "false"),
];

/// The options of the checker that `submilli` mode leaves unset, where
/// unset is a third value: an unused label is a suggestion, not an error
/// (`allowUnusedLabels`, `checkUnusedLabel`). Any value a directive gives
/// one of them mismatches.
const UNSET: &[&str] = &["allowunusedlabels"];

/// Whether `settings` (each directive's lowercase name and its value as
/// written) set an option of [`FIXED`] to another value than `submilli`
/// mode's. A value is compared without case; a directive that varies the
/// option (`true, false`, or `*` for every value) mismatches unless every
/// value it names is the product's; and any option of [`UNSET`].
pub fn mismatches(settings: &[(String, String)]) -> bool {
    settings.iter().any(|(name, value)| {
        UNSET.contains(&name.as_str())
            || FIXED
                .iter()
                .find(|(fixed, _)| fixed == name)
                .is_some_and(|(_, product)| {
                    value
                        .split(',')
                        .map(str::trim)
                        .any(|one| !one.eq_ignore_ascii_case(product))
                })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_products_values_match() {
        assert!(!mismatches(&settings(&[])));
        assert!(!mismatches(&settings(&[("strict", "true")])));
        assert!(!mismatches(&settings(&[
            ("strict", "TRUE"),
            ("noimplicitreturns", "true")
        ])));
        assert!(!mismatches(&settings(&[("allowunreachablecode", "false")])));
        assert!(!mismatches(&settings(&[("moduledetection", "force")])));
        assert!(!mismatches(&settings(&[(
            "nouncheckedsideeffectimports",
            "true"
        )])));
        assert!(!mismatches(&settings(&[("resolvejsonmodule", "true")])));
        // Each value of a varied directive is compared as written, trimmed.
        assert!(!mismatches(&settings(&[("strict", "true, TRUE")])));
        assert!(!mismatches(&settings(&[(
            "allowunreachablecode",
            "false,false"
        )])));
    }

    #[test]
    fn each_fixed_option_mismatches_at_another_value() {
        for (name, value) in [
            ("alwaysstrict", "false"),
            ("noimplicitreturns", "false"),
            ("nofallthroughcasesinswitch", "false"),
            ("moduledetection", "auto"),
            ("allowjs", "true"),
            ("checkjs", "true"),
            ("isolateddeclarations", "true"),
            ("allowarbitraryextensions", "true"),
            ("allowimportingtsextensions", "true"),
            ("allowumdglobalaccess", "true"),
            ("skipdefaultlibcheck", "false"),
            ("skiplibcheck", "true"),
            ("noimplicitany", "false"),
            ("useunknownincatchvariables", "false"),
        ] {
            assert!(mismatches(&settings(&[(name, value)])), "{name}");
        }
    }

    #[test]
    fn another_value_mismatches() {
        assert!(mismatches(&settings(&[("strict", "false")])));
        assert!(mismatches(&settings(&[(
            "strictnullchecks",
            "true, false"
        )])));
        assert!(mismatches(&settings(&[(
            "exactoptionalpropertytypes",
            "true"
        )])));
        assert!(mismatches(&settings(&[("usedefineforclassfields", "*")])));
        assert!(mismatches(&settings(&[("allowunreachablecode", "true")])));
        assert!(mismatches(&settings(&[(
            "nouncheckedsideeffectimports",
            "false"
        )])));
        assert!(mismatches(&settings(&[("resolvejsonmodule", "false")])));
        assert!(mismatches(&settings(&[("erasablesyntaxonly", "true")])));
    }

    #[test]
    fn any_value_of_an_option_the_product_leaves_unset_mismatches() {
        assert!(mismatches(&settings(&[("allowunusedlabels", "false")])));
        assert!(mismatches(&settings(&[("allowunusedlabels", "true")])));
        assert!(!mismatches(&settings(&[("allowunreachablecode", "false")])));
    }

    #[test]
    fn options_absent_from_both_modes_or_of_no_check_do_not() {
        for name in [
            "target",
            "module",
            "moduleresolution",
            "lib",
            "noemit",
            "sourcemap",
            "filename",
            "noerrortruncation",
        ] {
            assert!(!mismatches(&settings(&[(name, "anything")])), "{name}");
        }
    }
}
