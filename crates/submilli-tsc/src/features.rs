//! The Cargo features of the compiler (`docs/divergences.md` §3; D-010,
//! D-021, the operator's O-48): each lifts the syntax gate (`gate`) of one
//! language form, or a rule of the layer after the check (`feature_rules`)
//! for the forms only the checker tells (PRF-013), and the checker is the
//! pin's whether it is on or off. The features whose forms the lowering
//! lowers and upstream's back end runs are on by default
//! (`tagged-templates`, `labels`, `generic-closures`, `intersections`,
//! `record-keys`, `intrinsic-values`; the operator's D-862), the others
//! off; `delete`, which lowers and runs too, is off until it is proven sound
//! (the operator's D-1869). The API stays upstream's (O-48): the product reads the features the
//! crate was built with ([`Features::BUILT`]); only the tests check with another set
//! (`compile::FeaturedFrontEnd`, `test-support`, D-857).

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

/// A Cargo feature of the compiler, each a form of `docs/divergences.md`
/// §3 that PRF-001's gate or the rules after the check (PRF-013) reject while
/// it is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Feature {
    /// `async` functions, arrows and methods, `await`, `for await`.
    Async,
    /// `namespace` and `module` blocks, `global` augmentations.
    Namespaces,
    /// Intersections the checker does not type as one object type
    /// (branded primitives).
    Intersections,
    /// Generator functions and methods.
    Generators,
    /// Overload signatures.
    Overloads,
    /// The `symbol` type and `Symbol`.
    Symbols,
    /// `using` and `await using` declarations.
    Using,
    /// Tagged templates.
    TaggedTemplates,
    /// Labeled statements.
    Labels,
    /// `get` and `set` accessors of object literals.
    ObjectAccessors,
    /// Generic function expressions, nested generic functions and generic
    /// call signatures.
    GenericClosures,
    /// Construct signatures and constructor types.
    ClassValues,
    /// Rest elements of tuple types.
    TupleRest,
    /// Enums of number and string members, and reverse mappings.
    EnumForms,
    /// Class expressions and classes below the top level.
    NestedClasses,
    /// Keys of a `Record` that rest on a type parameter.
    RecordKeys,
    /// `JSON.parse`, `JSON.stringify`, `assert` and `BigInt.fromString`
    /// read as values.
    IntrinsicValues,
    /// The regular-expression syntax the runtime's engine does not run.
    RegexFeatures,
    /// The `delete` operator, off until no `delete` can take away a
    /// property that a type of the object requires (the operator's D-1869).
    Delete,
}

impl Feature {
    /// Every feature, in the order of `docs/divergences.md` §3.
    pub const ALL: [Feature; 19] = [
        Feature::Async,
        Feature::Namespaces,
        Feature::Intersections,
        Feature::Generators,
        Feature::Overloads,
        Feature::Symbols,
        Feature::Using,
        Feature::TaggedTemplates,
        Feature::Labels,
        Feature::ObjectAccessors,
        Feature::GenericClosures,
        Feature::ClassValues,
        Feature::TupleRest,
        Feature::EnumForms,
        Feature::NestedClasses,
        Feature::RecordKeys,
        Feature::IntrinsicValues,
        Feature::RegexFeatures,
        Feature::Delete,
    ];

    /// The feature's Cargo name (`tagged-templates`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Feature::Async => "async",
            Feature::Namespaces => "namespaces",
            Feature::Intersections => "intersections",
            Feature::Generators => "generators",
            Feature::Overloads => "overloads",
            Feature::Symbols => "symbols",
            Feature::Using => "using",
            Feature::TaggedTemplates => "tagged-templates",
            Feature::Labels => "labels",
            Feature::ObjectAccessors => "object-accessors",
            Feature::GenericClosures => "generic-closures",
            Feature::ClassValues => "class-values",
            Feature::TupleRest => "tuple-rest",
            Feature::EnumForms => "enum-forms",
            Feature::NestedClasses => "nested-classes",
            Feature::RecordKeys => "record-keys",
            Feature::IntrinsicValues => "intrinsic-values",
            Feature::RegexFeatures => "regex-features",
            Feature::Delete => "delete",
        }
    }

    /// The feature's id in the hook table (`feature:<name>`, D-853), which
    /// its gate's diagnostics name.
    #[must_use]
    pub const fn row(self) -> &'static str {
        match self {
            Feature::Async => "feature:async",
            Feature::Namespaces => "feature:namespaces",
            Feature::Intersections => "feature:intersections",
            Feature::Generators => "feature:generators",
            Feature::Overloads => "feature:overloads",
            Feature::Symbols => "feature:symbols",
            Feature::Using => "feature:using",
            Feature::TaggedTemplates => "feature:tagged-templates",
            Feature::Labels => "feature:labels",
            Feature::ObjectAccessors => "feature:object-accessors",
            Feature::GenericClosures => "feature:generic-closures",
            Feature::ClassValues => "feature:class-values",
            Feature::TupleRest => "feature:tuple-rest",
            Feature::EnumForms => "feature:enum-forms",
            Feature::NestedClasses => "feature:nested-classes",
            Feature::RecordKeys => "feature:record-keys",
            Feature::IntrinsicValues => "feature:intrinsic-values",
            Feature::RegexFeatures => "feature:regex-features",
            Feature::Delete => "feature:delete",
        }
    }

    /// The feature's bit in a [`Features`] set.
    const fn bit(self) -> u32 {
        match self {
            Feature::Async => 1,
            Feature::Namespaces => 1 << 1,
            Feature::Generators => 1 << 2,
            Feature::Overloads => 1 << 3,
            Feature::Symbols => 1 << 4,
            Feature::Using => 1 << 5,
            Feature::TaggedTemplates => 1 << 6,
            Feature::Labels => 1 << 7,
            Feature::ObjectAccessors => 1 << 8,
            Feature::GenericClosures => 1 << 9,
            Feature::ClassValues => 1 << 10,
            Feature::TupleRest => 1 << 11,
            Feature::NestedClasses => 1 << 12,
            Feature::Intersections => 1 << 13,
            Feature::EnumForms => 1 << 14,
            Feature::RecordKeys => 1 << 15,
            Feature::IntrinsicValues => 1 << 16,
            Feature::RegexFeatures => 1 << 17,
            Feature::Delete => 1 << 18,
        }
    }

    /// Whether the crate was built with the feature's Cargo feature.
    const fn is_built(self) -> bool {
        match self {
            Feature::Async => cfg!(feature = "async"),
            Feature::Namespaces => cfg!(feature = "namespaces"),
            Feature::Generators => cfg!(feature = "generators"),
            Feature::Overloads => cfg!(feature = "overloads"),
            Feature::Symbols => cfg!(feature = "symbols"),
            Feature::Using => cfg!(feature = "using"),
            Feature::TaggedTemplates => cfg!(feature = "tagged-templates"),
            Feature::Labels => cfg!(feature = "labels"),
            Feature::ObjectAccessors => cfg!(feature = "object-accessors"),
            Feature::GenericClosures => cfg!(feature = "generic-closures"),
            Feature::ClassValues => cfg!(feature = "class-values"),
            Feature::TupleRest => cfg!(feature = "tuple-rest"),
            Feature::NestedClasses => cfg!(feature = "nested-classes"),
            Feature::Intersections => cfg!(feature = "intersections"),
            Feature::EnumForms => cfg!(feature = "enum-forms"),
            Feature::RecordKeys => cfg!(feature = "record-keys"),
            Feature::IntrinsicValues => cfg!(feature = "intrinsic-values"),
            Feature::RegexFeatures => cfg!(feature = "regex-features"),
            Feature::Delete => cfg!(feature = "delete"),
        }
    }
}

/// A set of [`Feature`]s: those on in a compile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Features(u32);

impl Features {
    /// No feature: every form of §3 rejected.
    pub const NONE: Features = Features(0);

    /// Every feature: no form of §3 rejected, as `pin` mode checks it.
    pub const ALL: Features = Features::of(&Feature::ALL);

    /// The features the crate was built with, which the product uses.
    pub const BUILT: Features = Features::built();

    /// The set of `features`.
    #[must_use]
    pub const fn of(features: &[Feature]) -> Features {
        let mut bits = 0;
        let mut remaining = features;
        while let [feature, rest @ ..] = remaining {
            bits |= feature.bit();
            remaining = rest;
        }
        Features(bits)
    }

    /// The features the crate was built with.
    const fn built() -> Features {
        let mut bits = 0;
        let mut remaining: &[Feature] = &Feature::ALL;
        while let [feature, rest @ ..] = remaining {
            if feature.is_built() {
                bits |= feature.bit();
            }
            remaining = rest;
        }
        Features(bits)
    }

    /// The set with `feature` on too.
    #[must_use]
    pub const fn with(self, feature: Feature) -> Features {
        Features(self.0 | feature.bit())
    }

    /// The set with `feature` off.
    #[must_use]
    pub const fn without(self, feature: Feature) -> Features {
        Features(self.0 & !feature.bit())
    }

    /// Whether `feature` is on.
    #[must_use]
    pub const fn has(self, feature: Feature) -> bool {
        self.0 & feature.bit() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::{Feature, Features};

    #[test]
    fn the_built_set_is_the_crates_cargo_features() {
        // Run with the default features (the `test` stage) and with every
        // feature (`--all-features`, the same stage): each feature is on
        // exactly when its Cargo feature is.
        for feature in Feature::ALL {
            let built = match feature {
                Feature::Async => cfg!(feature = "async"),
                Feature::Namespaces => cfg!(feature = "namespaces"),
                Feature::Generators => cfg!(feature = "generators"),
                Feature::Overloads => cfg!(feature = "overloads"),
                Feature::Symbols => cfg!(feature = "symbols"),
                Feature::Using => cfg!(feature = "using"),
                Feature::TaggedTemplates => cfg!(feature = "tagged-templates"),
                Feature::Labels => cfg!(feature = "labels"),
                Feature::ObjectAccessors => cfg!(feature = "object-accessors"),
                Feature::GenericClosures => cfg!(feature = "generic-closures"),
                Feature::ClassValues => cfg!(feature = "class-values"),
                Feature::TupleRest => cfg!(feature = "tuple-rest"),
                Feature::NestedClasses => cfg!(feature = "nested-classes"),
                Feature::Intersections => cfg!(feature = "intersections"),
                Feature::EnumForms => cfg!(feature = "enum-forms"),
                Feature::RecordKeys => cfg!(feature = "record-keys"),
                Feature::IntrinsicValues => cfg!(feature = "intrinsic-values"),
                Feature::RegexFeatures => cfg!(feature = "regex-features"),
                Feature::Delete => cfg!(feature = "delete"),
            };
            assert_eq!(Features::BUILT.has(feature), built, "{}", feature.name());
        }
        // `using` needs `symbols` (`Cargo.toml`).
        if Features::BUILT.has(Feature::Using) {
            assert!(Features::BUILT.has(Feature::Symbols));
        }
    }

    #[test]
    fn a_set_holds_what_is_put_in_it() {
        assert_eq!(Features::default(), Features::NONE);
        for feature in Feature::ALL {
            assert!(!Features::NONE.has(feature));
            assert!(Features::ALL.has(feature));
            let one = Features::NONE.with(feature);
            assert!(one.has(feature));
            assert_eq!(one.without(feature), Features::NONE);
            assert!(!Features::ALL.without(feature).has(feature));
            for other in Feature::ALL {
                assert_eq!(one.has(other), other == feature, "{}", other.name());
            }
        }
        assert_eq!(Features::of(&Feature::ALL), Features::ALL);
        assert_eq!(Features::of(&[]), Features::NONE);
    }

    #[test]
    fn each_feature_names_its_cargo_feature_and_row() {
        let manifest = include_str!("../Cargo.toml");
        for feature in Feature::ALL {
            assert_eq!(feature.row(), format!("feature:{}", feature.name()));
            assert!(
                manifest.contains(&format!("\n{} = [", feature.name())),
                "{} is a Cargo feature",
                feature.name()
            );
        }
        // The bits are distinct.
        let bits: std::collections::BTreeSet<u32> =
            Feature::ALL.iter().map(|feature| feature.bit()).collect();
        assert_eq!(bits.len(), Feature::ALL.len());
    }
}
