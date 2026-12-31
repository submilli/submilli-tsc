//! The syntax gate (PRF-001, the hook table's `gate` placement; D-856 to
//! D-859): the language forms `submilli` mode rejects for their syntax,
//! each an error of its own STC code naming its row of
//! `docs/divergences.md`, reported after the check beside the pin's
//! diagnostics, which it never replaces. A form of a Cargo feature
//! (`features`, §3) is rejected while the feature is off; on, the gate lets
//! it through and the checker is the pin's.
//!
//! What it rejects, and where (D-858):
//!
//! - **design rows** (§2): a decorator (`decorators`, O-82, STC0005); the
//!   `var` keyword (`var`, O-76, STC0007); `import x = …`
//!   (`import-equals`, O-79, STC0009) and `export =` (`export-equals`,
//!   STC0010), beside the pin's TS1202 and TS1203 where TypeScript rejects
//!   the form too; a call of `require`, `module.exports` and a reference
//!   `exports`, by name (`require`, STC0011); a reference `eval` or
//!   `Function` (`runtime-evaluation`, O-78, STC0013); `import(…)`
//!   (`dynamic-import`, O-83, STC0014); a hole of an array literal that is
//!   no assignment pattern, at the comma after it (`array-holes`, O-01,
//!   STC0044); a template part whose escape leaves its cooked string
//!   undefined, in a tagged template (`template-invalid-escape`, O-142,
//!   STC0045; only with `tagged-templates` on: off, the tagged template's
//!   own error is the root); a value binding named `namespace`
//!   (`reserved-namespace`, O-109, STC0046);
//! - **the features** (§3), each at its distinctive token: the `async`
//!   modifier and a top-level `await` (STC0015); the outermost `namespace`
//!   or `module` of an identifier name, a `global` augmentation and
//!   `export as namespace` (STC0006); a generator's asterisk (STC0016); an
//!   overload set, once, at its first signature (STC0018); the `symbol`
//!   keyword and a reference `Symbol` (STC0019); a `using` declaration's
//!   keywords (STC0017; `await using` also STC0015 where `using` is on); a
//!   tagged template's tag (STC0047); a label (STC0048); an object
//!   literal's accessor (STC0049); the type parameters of a function
//!   expression, an arrow, an object literal's method, a function declared
//!   below the top level, a call signature or a function type (STC0050); a
//!   construct signature and a constructor type (STC0051); a written tuple
//!   type the checker gives a rest element (STC0052); a class expression
//!   and a class declared below the top level (STC0053); the constructs of
//!   a regular-expression literal the runtime's engine does not run, the
//!   first of each kind (STC0125, `regex_syntax`), none where the pin
//!   reports an error within the literal; a `delete`, whole (STC0599, row
//!   `feature:delete`, the operator's D-1869), beside the error the pin
//!   reports of its operand.
//!
//! The rows TypeScript rejects itself are the pin's (`with`, TS1101 and
//! TS2410; `jsdoc-types`, TS8020), and a binding named `eval` or
//! `arguments` is its TS1100, so the gate adds no second error there.
//!
//! **Recovery** (D-859): each construct is one error, and the gate keeps
//! its node, so the lowering's refusals inside it, or around its error (the
//! statement, function or type refused for it), are dropped
//! ([`Gate::recover`]); a construct a feature lets through gets, on those
//! refusals, a note that the runtime does not run it yet.
//!
//! The gate reads the syntax of the caller's files, and two checker
//! questions: the element flags of a written tuple type, and the symbol of
//! a function-like declaration (its overload set). Its walk is an explicit
//! stack (a source nests as deep as the parser allows), each node once;
//! each overload set is decided once.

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use crate::ast::Ast;
use crate::diagnostic::{Code, Diagnostic, Help, Stc};
use crate::features::{Feature, Features};
use crate::prelude::{
    Checker, ElementFlags, Node, NodeFlags, SymbolId, SyntaxKind, TokenFlags, TypeData,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_range_of_token_at_position;
use crate::sources::Files;
use crate::span_sets::Inners;
use crate::unavailable::TokenStarts;

mod regex_syntax;

/// What the gate found in a program: its errors, the constructs it
/// rejected and the constructs a feature that is on let through.
#[derive(Default)]
pub(crate) struct Gate {
    diagnostics: Vec<Diagnostic>,
    /// The codes of the gate's errors.
    codes: Vec<Stc>,
    /// The constructs the gate rejected.
    constructs: Holders,
    /// The spans of the gate's errors.
    errors: Inners,
    /// The first error of each rule the gate reported, by rule.
    first: Vec<(Rule, Span)>,
    /// By feature, the distinctive tokens (an overload set's declarations)
    /// of the constructs a feature that is on let through.
    lifted: Vec<(Feature, Inners)>,
}

impl Gate {
    /// Moves the gate's errors, by file and position, to the end of
    /// `reported`.
    pub(crate) fn place(&mut self, reported: &mut Vec<Diagnostic>) {
        reported.append(&mut self.diagnostics);
    }

    /// `reported` without the gate's errors (by their codes, which only the
    /// gate reports): what the lowering's covering reads (D-859), so that
    /// the lowering runs as it runs without the gate, and its refusals
    /// around a rejected construct are then dropped by [`Gate::recover`].
    pub(crate) fn without_errors<'d>(
        &self,
        reported: &'d [Diagnostic],
    ) -> std::borrow::Cow<'d, [Diagnostic]> {
        if self.codes.is_empty() {
            return std::borrow::Cow::Borrowed(reported);
        }
        std::borrow::Cow::Owned(
            reported
                .iter()
                .filter(|diagnostic| {
                    !matches!(diagnostic.code, Code::Stc(stc) if self.codes.contains(&stc))
                })
                .cloned()
                .collect(),
        )
    }

    /// Relates each of the pin's unlocated TS2318 errors in `reported`
    /// ("Cannot find global type 'Promise'.") to the gate's error of the
    /// construct that makes the checker look the type up (I-030): a
    /// related location at that error and a note; the runtime's
    /// declarations have none of these types, which only those constructs
    /// need. A `for await` loop the gate leaves to the pin's own TS1103 (in a
    /// function that is not `async`) is that error's (DIA-005).
    pub(crate) fn relate_global_types(&self, reported: &mut [Diagnostic]) {
        let awaited = reported
            .iter()
            .find(|diagnostic| diagnostic.code == Code::Ts(1103))
            .map(|diagnostic| diagnostic.span);
        if self.first.is_empty() && awaited.is_none() {
            return;
        }
        for diagnostic in reported.iter_mut() {
            if diagnostic.code != Code::Ts(2318) {
                continue;
            }
            // (An unlocated TS2318 has no node to read, and the projection
            // keeps no arguments: its type is told by its whole message,
            // the pin's text for each type a rule needs.)
            let Some((rule, at, name)) = self.first.iter().find_map(|&(rule, at)| {
                global_types(rule)
                    .iter()
                    .find(|name| diagnostic.message == format!("Cannot find global type '{name}'."))
                    .map(|name| (rule, at, *name))
            }) else {
                if let Some(at) = awaited
                    && global_types(Rule::Async).iter().any(|name| {
                        diagnostic.message == format!("Cannot find global type '{name}'.")
                    })
                {
                    diagnostic.help.push(Help::Note {
                        text: "this error follows from the `for await` loop (TS1103): write `for (const item of items)`".to_string(),
                    });
                    diagnostic.related.push(crate::diagnostic::Related {
                        span: at,
                        message: "the `for await` loop is here".to_string(),
                    });
                }
                continue;
            };
            diagnostic.help.push(Help::Note {
                text: format!(
                    "this error follows from the construct the syntax gate rejects: {} ({}); the runtime's declarations have no `{name}`, which the checker looks up for it",
                    rule.message(),
                    rule.code()
                ),
            });
            diagnostic.related.push(crate::diagnostic::Related {
                span: at,
                message: rule.message().to_string(),
            });
        }
    }

    /// The spans of the gate's errors (a rule after the check leaves a
    /// form the gate rejected a part of to that error, `feature_rules`).
    pub(crate) fn errors(&self) -> &Inners {
        &self.errors
    }

    /// Whether `span` lies within a construct the gate rejected (a rule
    /// after the check leaves what is inside it to the gate's error,
    /// `any_rules`).
    pub(crate) fn holds_construct(&self, span: Span) -> bool {
        self.constructs.hold(span)
    }

    /// Whether the gate reported an error at exactly `span` (a reference it
    /// rejects by name, which `unavailable` reports too).
    pub(crate) fn reports_at(&self, span: Span) -> bool {
        self.errors.contains(span)
    }

    /// Drops from `lowered` (the lowering's diagnostics) each STC0025
    /// refusal, and each error of a cast's rows or of a host function's type
    /// argument the lowering reports, that lies within a construct the gate
    /// rejected or holds the gate's error there (D-859); notes on each
    /// refusal that holds the distinctive token of a construct a feature let
    /// through (the construct refused, or what holds it: no refusal of
    /// another cause inside it) that the runtime does not run it yet.
    pub(crate) fn recover(&self, lowered: &mut Vec<Diagnostic>) {
        if self.codes.is_empty() && self.lifted.is_empty() {
            return;
        }
        lowered.retain(|diagnostic| {
            !matches!(
                diagnostic.code,
                Code::Stc(Stc::NotLowered | Stc::ErasedCast | Stc::UntestedCast | Stc::HostGeneric)
            ) || !(self.constructs.hold(diagnostic.span) || self.errors.any_within(diagnostic.span))
        });
        for diagnostic in lowered.iter_mut() {
            if diagnostic.code != Code::Stc(Stc::NotLowered) {
                continue;
            }
            // (A feature's tokens may come in several sets, the gate's and
            // the layer's: one note each.)
            let mut noted: Vec<Feature> = Vec::new();
            for (feature, tokens) in &self.lifted {
                if noted.contains(feature) || !tokens.any_within(diagnostic.span) {
                    continue;
                }
                noted.push(*feature);
                let phrase = feature_phrase(*feature);
                let what = match gap(*feature) {
                    Gap::Lowering => {
                        format!("this compiler does not lower {phrase} yet (owner EXT-001)")
                    }
                    Gap::Runtime | Gap::None | Gap::Soundness => {
                        format!("the runtime does not run {phrase} yet")
                    }
                };
                diagnostic.help.push(Help::Note {
                    text: format!(
                        "{what}: the Cargo feature `{}` lifts this compiler's rejection only (`docs/divergences.md` §3)",
                        feature.name()
                    ),
                });
            }
        }
    }

    /// Adds `tokens`, the distinctive tokens of constructs a feature that
    /// is on let through which a rule of the layer after the check tells
    /// (`feature_rules`): a refusal of the lowering that holds one gets the
    /// note [`Gate::recover`] gives the gate's.
    pub(crate) fn add_lifted(&mut self, mut tokens: Vec<(Feature, Span)>) {
        tokens.sort_unstable();
        let mut by_feature: Vec<(Feature, Vec<Span>)> = Vec::new();
        for (feature, token) in tokens {
            match by_feature.last_mut() {
                Some((last, spans)) if *last == feature => spans.push(token),
                _ => by_feature.push((feature, vec![token])),
            }
        }
        self.lifted.extend(
            by_feature
                .into_iter()
                .map(|(feature, spans)| (feature, Inners::new(spans))),
        );
    }
}

/// Spans sorted by file and start, each with the greatest end of its
/// file's spans up to it: whether one holds a span, in logarithmic time.
#[derive(Default)]
struct Holders {
    spans: Vec<Span>,
    greatest_end: Vec<u32>,
}

impl Holders {
    fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_unstable();
        let mut greatest_end = Vec::with_capacity(spans.len());
        let mut previous: Option<(FileId, u32)> = None;
        for span in &spans {
            let end = match previous {
                Some((file, end)) if file == span.file => end.max(span.end),
                _ => span.end,
            };
            greatest_end.push(end);
            previous = Some((span.file, end));
        }
        Self {
            spans,
            greatest_end,
        }
    }

    /// Whether one of the spans holds `inner`: of those of its file that
    /// start at or before it, one ends at or after it.
    fn hold(&self, inner: Span) -> bool {
        let after = self
            .spans
            .partition_point(|span| (span.file, span.start) <= (inner.file, inner.start));
        let Some(last) = after.checked_sub(1) else {
            return false;
        };
        matches!(
            (self.spans.get(last), self.greatest_end.get(last)),
            (Some(span), Some(&end)) if span.file == inner.file && end >= inner.end
        )
    }
}

/// The global types the checker looks up for a construct of `rule`,
/// which the runtime's declarations do not hold (I-030): the pin's lookups
/// for the construct, some of which no program reaches in `submilli` mode,
/// kept as the pin's list: `PromiseLike`; `AsyncIterator`, `Generator` and
/// `AsyncGenerator`, which the pin looks up without reporting; and
/// `AsyncIterable`, which it reports only for a `[Symbol.asyncIterator]`
/// method the runtime's `SymbolConstructor` cannot name.
const fn global_types(rule: Rule) -> &'static [&'static str] {
    match rule {
        Rule::Async => &[
            "Promise",
            "PromiseLike",
            "AsyncIterable",
            "AsyncIterator",
            "AsyncIterableIterator",
            "Awaited",
        ],
        Rule::DynamicImport => &["Promise", "ImportCallOptions"],
        Rule::Generator => &[
            "IterableIterator",
            "Generator",
            "AsyncGenerator",
            "AsyncIterableIterator",
        ],
        Rule::Using => &["Disposable", "AsyncDisposable"],
        // (A decorator's context types the pin looks up without reporting
        // one missing.)
        Rule::Decorator
        | Rule::Var
        | Rule::ImportEquals
        | Rule::ExportEquals
        | Rule::Require
        | Rule::ModuleExports
        | Rule::RuntimeEvaluation
        | Rule::ArrayHole
        | Rule::InvalidTemplateEscape
        | Rule::ReservedNamespace
        | Rule::Namespace
        | Rule::Overloads
        | Rule::Symbol
        | Rule::TaggedTemplate
        | Rule::Label
        | Rule::ObjectAccessor
        | Rule::GenericClosure
        | Rule::ConstructSignature
        | Rule::TupleRest
        | Rule::NestedClass
        | Rule::RegexSyntax
        | Rule::Delete => &[],
    }
}

/// What keeps the construct of a feature from running, which the notes
/// of its error (off) and of the refusals around it (on) state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    /// The runtime does not run it yet.
    Runtime,
    /// The runtime's contract has its nodes and this compiler does not
    /// lower it yet (construct signatures since `3f7ba121`, owner EXT-001).
    Lowering,
    /// Nothing: the lowering lowers it (labels since INT-058, tagged
    /// templates since INT-045, generic closures since INT-038, a
    /// `Record` of generic keys as any generic mapped type, an intrinsic's
    /// value since INT-052), so a
    /// refusal around one is of another cause and gets no note; such a
    /// feature is on by default (D-862, `Cargo.toml`).
    None,
    /// Nothing either: the lowering lowers it and the runtime runs it, and
    /// the operator keeps it off until it is proven sound (`delete`, D-1869).
    Soundness,
}

/// What keeps the construct of `feature` from running.
const fn gap(feature: Feature) -> Gap {
    match feature {
        Feature::Labels
        | Feature::TaggedTemplates
        | Feature::GenericClosures
        | Feature::Intersections
        | Feature::RecordKeys
        | Feature::IntrinsicValues => Gap::None,
        Feature::ClassValues => Gap::Lowering,
        Feature::Async
        | Feature::Namespaces
        | Feature::Generators
        | Feature::Overloads
        | Feature::Symbols
        | Feature::Using
        | Feature::ObjectAccessors
        | Feature::TupleRest
        | Feature::EnumForms
        | Feature::NestedClasses
        | Feature::RegexFeatures => Gap::Runtime,
        Feature::Delete => Gap::Soundness,
    }
}

/// What a feature's construct is, as a refusal's note names it.
const fn feature_phrase(feature: Feature) -> &'static str {
    match feature {
        Feature::Async => "async functions and `await`",
        Feature::Namespaces => "namespaces",
        Feature::Generators => "generators",
        Feature::Overloads => "overload signatures",
        Feature::Symbols => "symbols",
        Feature::Using => "`using` declarations",
        Feature::TaggedTemplates => "tagged templates",
        Feature::Labels => "labeled statements",
        Feature::ObjectAccessors => "accessors of object literals",
        Feature::GenericClosures => "generic function expressions and call signatures",
        Feature::ClassValues => "construct signatures and classes read as values",
        Feature::TupleRest => "rest elements of tuple types",
        Feature::NestedClasses => "class expressions and nested classes",
        Feature::Intersections => "intersections of no object types",
        Feature::EnumForms => "enums of number and string members and reverse mappings",
        Feature::RecordKeys => "`Record` keys of a type parameter",
        Feature::IntrinsicValues => "compiler intrinsics read as values",
        Feature::RegexFeatures => "this regular-expression syntax",
        Feature::Delete => "`delete`",
    }
}

/// A rule of the gate: its code, message and repair, and the feature
/// that lifts it (none for a design row).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rule {
    Decorator,
    Var,
    ImportEquals,
    ExportEquals,
    Require,
    ModuleExports,
    RuntimeEvaluation,
    DynamicImport,
    ArrayHole,
    InvalidTemplateEscape,
    ReservedNamespace,
    Async,
    Namespace,
    Generator,
    Overloads,
    Symbol,
    Using,
    TaggedTemplate,
    Label,
    ObjectAccessor,
    GenericClosure,
    ConstructSignature,
    TupleRest,
    NestedClass,
    RegexSyntax,
    Delete,
}

impl Rule {
    /// The rule's code; the code's one row is the diagnostic's row.
    const fn code(self) -> Stc {
        match self {
            Rule::Decorator => Stc::Decorators,
            Rule::Var => Stc::Var,
            Rule::ImportEquals => Stc::ImportEquals,
            Rule::ExportEquals => Stc::ExportEquals,
            Rule::Require | Rule::ModuleExports => Stc::Require,
            Rule::RuntimeEvaluation => Stc::RuntimeEvaluation,
            Rule::DynamicImport => Stc::DynamicImport,
            Rule::ArrayHole => Stc::ArrayHole,
            Rule::InvalidTemplateEscape => Stc::InvalidTemplateEscape,
            Rule::ReservedNamespace => Stc::ReservedNamespace,
            Rule::Async => Stc::AsyncAwait,
            Rule::Namespace => Stc::Namespaces,
            Rule::Generator => Stc::Generators,
            Rule::Overloads => Stc::Overloads,
            Rule::Symbol => Stc::Symbols,
            Rule::Using => Stc::Using,
            Rule::TaggedTemplate => Stc::TaggedTemplates,
            Rule::Label => Stc::Labels,
            Rule::ObjectAccessor => Stc::ObjectAccessors,
            Rule::GenericClosure => Stc::GenericClosures,
            Rule::ConstructSignature => Stc::ConstructSignatures,
            Rule::TupleRest => Stc::TupleRest,
            Rule::NestedClass => Stc::NestedClasses,
            Rule::RegexSyntax => Stc::RegexFeatures,
            Rule::Delete => Stc::DeleteOff,
        }
    }

    /// The feature that lifts the rule, if any.
    const fn feature(self) -> Option<Feature> {
        match self {
            Rule::Async => Some(Feature::Async),
            Rule::Namespace => Some(Feature::Namespaces),
            Rule::Generator => Some(Feature::Generators),
            Rule::Overloads => Some(Feature::Overloads),
            Rule::Symbol => Some(Feature::Symbols),
            Rule::Using => Some(Feature::Using),
            Rule::TaggedTemplate => Some(Feature::TaggedTemplates),
            Rule::Label => Some(Feature::Labels),
            Rule::ObjectAccessor => Some(Feature::ObjectAccessors),
            Rule::GenericClosure => Some(Feature::GenericClosures),
            Rule::ConstructSignature => Some(Feature::ClassValues),
            Rule::TupleRest => Some(Feature::TupleRest),
            Rule::NestedClass => Some(Feature::NestedClasses),
            Rule::RegexSyntax => Some(Feature::RegexFeatures),
            Rule::Delete => Some(Feature::Delete),
            Rule::Decorator
            | Rule::Var
            | Rule::ImportEquals
            | Rule::ExportEquals
            | Rule::Require
            | Rule::ModuleExports
            | Rule::RuntimeEvaluation
            | Rule::DynamicImport
            | Rule::ArrayHole
            | Rule::InvalidTemplateEscape
            | Rule::ReservedNamespace => None,
        }
    }

    /// The message: submilli-tsc2's text for the codes it has (STC0005 to
    /// STC0019), the same form for the others.
    const fn message(self) -> &'static str {
        match self {
            Rule::Decorator => "Decorators are excluded from this language profile.",
            Rule::Var => "'var' declarations are excluded from this language profile.",
            Rule::ImportEquals => {
                "'import =' declarations are excluded from this language profile."
            }
            Rule::ExportEquals => "'export =' assignments are excluded from this language profile.",
            Rule::Require => "CommonJS 'require' calls are excluded from this language profile.",
            Rule::ModuleExports => {
                "CommonJS 'module.exports' and 'exports' are excluded from this language profile."
            }
            Rule::RuntimeEvaluation => {
                "Runtime source evaluation is excluded from this language profile."
            }
            Rule::DynamicImport => "Dynamic imports are excluded from this language profile.",
            Rule::ArrayHole => "Array literal holes are excluded from this language profile.",
            Rule::InvalidTemplateEscape => {
                "Invalid escape sequences in tagged templates are excluded from this language profile."
            }
            Rule::ReservedNamespace => {
                "'namespace' is reserved and cannot name a binding in this language profile."
            }
            Rule::Async => "Async functions and await are deferred in this language profile.",
            Rule::Namespace => {
                "Namespaces and global augmentations are excluded from this language profile."
            }
            Rule::Generator => "Generators and yield are deferred in this language profile.",
            Rule::Overloads => "Overload signatures are deferred in this language profile.",
            Rule::Symbol => {
                "Symbols and symbol index signatures are deferred in this language profile."
            }
            Rule::Using => {
                "Resource management declarations are deferred in this language profile."
            }
            Rule::TaggedTemplate => "Tagged templates are deferred in this language profile.",
            Rule::Label => "Labeled statements are deferred in this language profile.",
            Rule::ObjectAccessor => {
                "Accessors in object literals are deferred in this language profile."
            }
            Rule::GenericClosure => {
                "Generic function expressions, nested generic functions and generic call signatures are deferred in this language profile."
            }
            Rule::ConstructSignature => {
                "Construct signatures and constructor types are deferred in this language profile."
            }
            Rule::TupleRest => {
                "Rest elements in tuple types are deferred in this language profile."
            }
            Rule::NestedClass => {
                "Class expressions and classes below the top level are deferred in this language profile."
            }
            Rule::RegexSyntax => {
                "Regular-expression syntax the runtime's engine does not run is deferred in this language profile."
            }
            Rule::Delete => "'delete' is deferred in this language profile.",
        }
    }

    /// The repair, the help of the row in `docs/divergences.md`.
    const fn repair(self) -> &'static str {
        match self {
            Rule::Decorator => "express it with ordinary functions",
            Rule::Var => "use `let` or `const`",
            Rule::ImportEquals => "use an ESM import (`import { x } from \"m\"`)",
            Rule::ExportEquals => "use named exports",
            Rule::Require => "use a static import (`import { x } from \"m\"`)",
            Rule::ModuleExports => "use named exports (`export const x = …`)",
            Rule::RuntimeEvaluation => "write the code itself: Submilli runs no source at run time",
            Rule::DynamicImport => "use a static import (`import { x } from \"m\"`)",
            Rule::ArrayHole => "write `undefined` explicitly, or build the array",
            Rule::InvalidTemplateEscape => {
                "escape the backslash (`\\\\`): a template part with an invalid escape has no cooked string"
            }
            Rule::ReservedNamespace => "rename it (`ns`)",
            Rule::Async => "write synchronous code (stdlib calls return synchronously)",
            Rule::Namespace => "use modules",
            Rule::Generator => "return an array, or write an `Iterable<T>` class with `iterator()`",
            Rule::Overloads => {
                "declare one signature with a union or optional parameters, or functions of distinct names"
            }
            Rule::Symbol => "use string keys; `iterator()` replaces `Symbol.iterator`",
            Rule::Using => "use `try`/`finally`",
            Rule::TaggedTemplate => "call a function with the parts",
            Rule::Label => "extract a function and `return`",
            Rule::ObjectAccessor => "use a class, or a plain field",
            Rule::GenericClosure => "declare a top-level generic function",
            Rule::ConstructSignature => "pass a factory function",
            Rule::TupleRest => "use an object with an array field",
            Rule::NestedClass => "declare the class at the top level",
            // (Each construct has its own, `regex_syntax`.)
            Rule::RegexSyntax => "write the expression without it",
            Rule::Delete => {
                "to remove an entry by its key, keep the entries in a `Map` and call `map.delete(key)`; for an optional property, assign `undefined` where its type takes it (`p?: T | undefined`), or build a new object without the property (`const { p, ...rest } = object;`); for an element of an array, call `splice`"
            }
        }
    }
}

/// A finding: its rule, the span of its error and the spans of its
/// constructs (several for an overload set), in the file `root`; of a
/// regular expression's, the construct and its text as a message quotes it.
struct Finding {
    rule: Rule,
    at: (i32, i32),
    constructs: Vec<(i32, i32)>,
    regex: Option<(regex_syntax::Construct, String)>,
}

/// The gate's errors over the caller's files (`files`), with the features
/// `features` lifted; `pin_errors` are the spans of the pin's.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    features: Features,
    pin_errors: &Inners,
) -> Result<Gate, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut gate = Gate::default();
    let mut constructs: Vec<Span> = Vec::new();
    let mut errors: Vec<Span> = Vec::new();
    let mut lifted: Vec<(Feature, Span)> = Vec::new();
    let sources: Vec<Node> = files.roots().collect();
    let mut sets = OverloadSets::default();
    let mut owned = FxHashMap::default();
    for &root in &sources {
        // The overload sets decided in this file: a set is reported in each
        // file that holds one of its signatures.
        let mut overloads: FxHashSet<SymbolId> = FxHashSet::default();
        let mut found = Vec::new();
        let mut walk = Walk {
            ast,
            checker: &mut *checker,
            root,
            files,
            owned: &mut owned,
            features,
            overloads: &mut overloads,
            sets: &mut sets,
            patterns: FxHashMap::default(),
            found: &mut found,
            starts: TokenStarts::default(),
        };
        walk.file();
        found.sort_by_key(|finding| (finding.at, finding.rule));
        for finding in found {
            let at = files.span(root, finding.at.0, finding.at.1)?;
            if finding.regex.is_some()
                && let Some(&(start, end)) = finding.constructs.first()
                && pin_errors.any_within(files.span(root, start, end)?)
            {
                continue;
            }
            let mut found_constructs = Vec::with_capacity(finding.constructs.len());
            for (start, end) in finding.constructs {
                found_constructs.push(files.span(root, start, end)?);
            }
            match finding.rule.feature() {
                Some(feature) if features.has(feature) => {
                    // A feature whose construct the lowering lowers gives
                    // no refusal a note (D-859).
                    if is_lowered(feature) {
                        continue;
                    }
                    // An overload set's every declaration is its own token.
                    lifted.push((feature, at));
                    if finding.rule == Rule::Overloads {
                        lifted.extend(
                            found_constructs
                                .into_iter()
                                .map(|construct| (feature, construct)),
                        );
                    }
                }
                feature => {
                    if !gate.first.iter().any(|(rule, _)| *rule == finding.rule) {
                        gate.first.push((finding.rule, at));
                    }
                    gate.diagnostics
                        .push(diagnostic(finding.rule, feature, at, finding.regex));
                    let code = finding.rule.code();
                    if !gate.codes.contains(&code) {
                        gate.codes.push(code);
                    }
                    errors.push(at);
                    constructs.extend(found_constructs);
                }
            }
        }
    }
    gate.constructs = Holders::new(constructs);
    gate.errors = Inners::new(errors);
    lifted.sort_unstable();
    let mut by_feature: Vec<(Feature, Vec<Span>)> = Vec::new();
    for (feature, token) in lifted {
        match by_feature.last_mut() {
            Some((last, tokens)) if *last == feature => tokens.push(token),
            _ => by_feature.push((feature, vec![token])),
        }
    }
    gate.lifted = by_feature
        .into_iter()
        .map(|(feature, tokens)| (feature, Inners::new(tokens)))
        .collect();
    Ok(gate)
}

/// The error of `rule` at `at`, of the feature `feature` (off): the
/// feature's name and that this build has it off, with why where the
/// runtime lacks the construct or it is not proven sound, then the repair (`docs/diagnostics.md`,
/// "Cargo features off"). A `var` gets no rewrite to `let`: a `let` is
/// scoped to its block, so a read after the block or a second declaration
/// of the name would no longer compile. A regular expression's construct
/// (`regex`) is named after the feature, and its repair is its own.
fn diagnostic(
    rule: Rule,
    feature: Option<Feature>,
    at: Span,
    regex: Option<(regex_syntax::Construct, String)>,
) -> Diagnostic {
    let mut diagnostic = Diagnostic::stc(rule.code(), at, rule.message());
    if let Some(feature) = feature {
        diagnostic = diagnostic.with_note(feature_off_note(feature));
    }
    if let Some((construct, text)) = &regex {
        diagnostic = diagnostic.with_note(format!(
            "{} {}",
            crate::quoting::code(text),
            construct.phrase()
        ));
    }
    let repair = regex.map_or(rule.repair(), |(construct, _)| construct.repair());
    diagnostic.with_note(repair)
}

/// The note of an error of a construct of the feature `feature`, off: the
/// feature's name and that this build has it off, with why where the
/// runtime lacks the construct or it is not proven sound
/// (`docs/diagnostics.md`, "Cargo features off"). Shared with the rules of the layer after the check that reject
/// a feature's forms the checker tells (`feature_rules`).
pub(crate) fn feature_off_note(feature: Feature) -> String {
    let why = match gap(feature) {
        Gap::Runtime => format!(": the runtime does not run {} yet", feature_phrase(feature)),
        Gap::Soundness => {
            ": a `delete` may take away a property that another type of the object requires"
                .to_string()
        }
        Gap::Lowering | Gap::None => String::new(),
    };
    format!(
        "this build of the compiler has the Cargo feature `{}` off{why} (`docs/divergences.md` §3)",
        feature.name()
    )
}

/// Whether the lowering lowers the construct of `feature` (on), so that a
/// refusal around one is of another cause and gets no note.
pub(crate) const fn is_lowered(feature: Feature) -> bool {
    matches!(gap(feature), Gap::None | Gap::Soundness)
}

/// Where a node lies, which the walk carries down.
#[derive(Clone, Copy, Default)]
struct Context {
    /// Inside a namespace the gate reports (whose inner namespaces are no
    /// errors of their own).
    in_namespace: bool,
    /// Inside a function-like declaration, a class static block or field, a
    /// namespace's body or an enum member, where an `await` is no top-level
    /// `await`.
    in_function: bool,
    /// The declaration that set `in_function` (none at the top level).
    opener: Option<Node>,
}

/// The walk of one file.
struct Walk<'w, 'c> {
    ast: &'w Ast,
    checker: &'w mut Checker<'c>,
    root: Node,
    /// The caller's files.
    files: &'w Files<'w>,
    /// Whether each merged symbol has a declaration in a caller's file,
    /// decided once for the program.
    owned: &'w mut FxHashMap<SymbolId, bool>,
    features: Features,
    /// The overload sets decided in this file, by their symbol.
    overloads: &'w mut FxHashSet<SymbolId>,
    /// The program's overload sets, each decided once for every file.
    sets: &'w mut OverloadSets,
    /// Whether each array literal of the file decided is an assignment
    /// target.
    patterns: FxHashMap<Node, bool>,
    found: &'w mut Vec<Finding>,
    /// The token starts of the file's nodes: the nodes of a chain that
    /// start at one position (a tagged template that is the tag of the
    /// next) share its leading trivia, which is so skipped once.
    starts: TokenStarts,
}

impl Walk<'_, '_> {
    /// Visits every node of the file, each once, with its [`Context`].
    fn file(&mut self) {
        let ast = self.ast;
        let mut stack = vec![(self.root, Context::default())];
        while let Some((node, context)) = stack.pop() {
            let in_namespace = self.visit(node, context);
            let outer = Context {
                in_namespace,
                ..context
            };
            // (A class field's initializer, a namespace's body and an enum
            // member's initializer are no top level either: an `await`
            // there is the pin's TS1308 alone.)
            let opens_function = !context.in_function
                && (crate::ast::is_function_like_or_class_static_block_declaration(ast, node)
                    || matches!(
                        node.kind(ast),
                        SyntaxKind::PropertyDeclaration
                            | SyntaxKind::ModuleBlock
                            | SyntaxKind::EnumMember
                    ));
            let inner = if opens_function {
                Context {
                    in_namespace,
                    in_function: true,
                    opener: Some(node),
                }
            } else {
                outer
            };
            // A member's computed name and its decorators run where the
            // member is declared, not in its body (`class K { [await k()]()
            // {} }` is a top-level `await`), and so do the decorators of
            // the parameters of the declaration that set `in_function`.
            let name = opens_function.then(|| node.name(ast));
            let parameter_of_opener =
                node.kind(ast) == SyntaxKind::Parameter && context.opener == Some(node.parent(ast));
            let top = Context {
                in_namespace,
                in_function: false,
                opener: None,
            };
            node.for_each_child(ast, |child| {
                let decorator = child.kind(ast) == SyntaxKind::Decorator;
                // (`name` is none where the node opens no function.)
                let at = if (decorator && opens_function) || Some(child) == name {
                    outer
                } else if parameter_of_opener && decorator {
                    top
                } else {
                    inner
                };
                stack.push((child, at));
                false
            });
        }
    }

    /// The start of the first token of `node`.
    fn token_pos(&mut self, node: Node) -> i32 {
        self.starts.of(self.ast, node, self.root)
    }

    /// The span of `node` from its first token.
    fn token_span(&mut self, node: Node) -> (i32, i32) {
        (self.token_pos(node), node.end(self.ast))
    }

    /// The span of the token at `pos` (its trivia skipped).
    fn token_at(&self, pos: i32) -> (i32, i32) {
        let range = get_range_of_token_at_position(self.ast, self.root, pos);
        (range.pos(), range.end())
    }

    fn report(&mut self, rule: Rule, at: (i32, i32), constructs: Vec<(i32, i32)>) {
        self.found.push(Finding {
            rule,
            at,
            constructs,
            regex: None,
        });
    }

    /// Reports `node` itself, the construct and its error.
    fn report_node(&mut self, rule: Rule, node: Node) {
        let span = self.token_span(node);
        self.report(rule, span, vec![span]);
    }

    /// Checks `node`; returns whether its children lie inside a rejected
    /// namespace.
    fn visit(&mut self, node: Node, context: Context) -> bool {
        let ast = self.ast;
        let in_namespace = context.in_namespace;
        match node.kind(ast) {
            SyntaxKind::Decorator => self.report_node(Rule::Decorator, node),
            SyntaxKind::VariableDeclarationList => self.declaration_list(node, context),
            SyntaxKind::ImportEqualsDeclaration => self.report_node(Rule::ImportEquals, node),
            SyntaxKind::ExportAssignment if node.is_export_equals(ast) => {
                self.report_node(Rule::ExportEquals, node);
            }
            SyntaxKind::Identifier => self.identifier(node),
            SyntaxKind::PropertyAccessExpression => self.module_exports(node),
            SyntaxKind::ElementAccessExpression => self.module_exports(node),
            SyntaxKind::CallExpression
                if node.expression(ast).kind(ast) == SyntaxKind::ImportKeyword =>
            {
                self.report_node(Rule::DynamicImport, node);
            }
            SyntaxKind::OmittedExpression => self.array_hole(node),
            SyntaxKind::ModuleDeclaration => return self.namespace(node, in_namespace),
            SyntaxKind::NamespaceExportDeclaration => self.report_node(Rule::Namespace, node),
            SyntaxKind::AwaitExpression if !context.in_function => {
                self.top_level_await(node, node);
            }
            SyntaxKind::ForOfStatement if !context.in_function => {
                let modifier = node.await_modifier(ast);
                if !modifier.is_nil() {
                    self.top_level_await(node, modifier);
                }
            }
            // With its feature on, an `await` in a function and a `yield`
            // are tokens of the construct the feature lets through, so a
            // refusal of one alone gets the runtime's note; off, the
            // function's `async` or asterisk is the construct that holds
            // them.
            SyntaxKind::AwaitExpression if self.features.has(Feature::Async) => {
                self.lifted_keyword(Rule::Async, node);
            }
            SyntaxKind::ForOfStatement if self.features.has(Feature::Async) => {
                let modifier = node.await_modifier(ast);
                if !modifier.is_nil() {
                    self.lifted_keyword(Rule::Async, modifier);
                }
            }
            SyntaxKind::YieldExpression if self.features.has(Feature::Generators) => {
                self.lifted_keyword(Rule::Generator, node);
            }
            SyntaxKind::SymbolKeyword => self.report_node(Rule::Symbol, node),
            SyntaxKind::DeleteExpression => self.report_node(Rule::Delete, node),
            SyntaxKind::TaggedTemplateExpression => self.tagged_template(node),
            SyntaxKind::LabeledStatement => {
                let label = self.token_span(node.label(ast));
                let construct = self.token_span(node);
                self.report(Rule::Label, label, vec![construct]);
            }
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                if node.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression =>
            {
                let construct = self.token_span(node);
                let at = (construct.0, node.name(ast).end(ast));
                self.report(Rule::ObjectAccessor, at, vec![construct]);
            }
            SyntaxKind::ConstructSignature => {
                self.report_node(Rule::ConstructSignature, node);
                self.generic_signature(node);
                self.overload_set(node);
            }
            SyntaxKind::ConstructorType => {
                self.report_node(Rule::ConstructSignature, node);
                self.generic_signature(node);
            }
            SyntaxKind::TupleType => self.tuple_rest(node),
            SyntaxKind::RegularExpressionLiteral => self.regular_expression(node),
            SyntaxKind::ClassExpression => self.nested_class(node),
            SyntaxKind::ClassDeclaration if !is_top_level(ast, node) => self.nested_class(node),
            _ => {}
        }
        if is_function_like_declaration(node.kind(ast)) {
            self.function_like(node);
        }
        in_namespace
    }

    /// `var` (and `using`, `await using`) of the list `node`.
    fn declaration_list(&mut self, node: Node, context: Context) {
        let flags = node.flags(self.ast) & NodeFlags::BLOCK_SCOPED;
        let start = self.token_pos(node);
        let keyword = self.token_at(start);
        let construct = self.token_span(node);
        if flags == NodeFlags::AWAIT_USING {
            // `await using`: the two keywords; with `using` on, a top-level
            // one is a top-level `await` too (O-88: it needs `async`; one
            // in a function is the pin's TS2852 or its `async`'s error).
            let using = self.token_at(keyword.1);
            if self.features.has(Feature::Using) && !context.in_function {
                self.report(Rule::Async, keyword, vec![construct]);
            }
            self.report(Rule::Using, (keyword.0, using.1), vec![construct]);
        } else if flags == NodeFlags::USING {
            self.report(Rule::Using, keyword, vec![construct]);
        } else if flags.is_empty() {
            self.report(Rule::Var, keyword, vec![construct]);
        }
    }

    /// A reference by name: `require`, `exports`, `eval`, `Function` or
    /// `Symbol`; or the name of a value binding `namespace`.
    fn identifier(&mut self, node: Node) {
        let ast = self.ast;
        let rule = match node.text(ast) {
            "require" => Rule::Require,
            "exports" => Rule::ModuleExports,
            "eval" | "Function" => Rule::RuntimeEvaluation,
            "Symbol" => Rule::Symbol,
            "namespace" => {
                if is_binding_name(ast, node) {
                    self.report_node(Rule::ReservedNamespace, node);
                }
                return;
            }
            _ => return,
        };
        if !is_reference(ast, node) {
            return;
        }
        // `require` and `exports` by name, even shadowed (row `require`);
        // the others where they name no binding of the caller's files (a
        // global, or nothing): a class of the program's own named
        // `Function` is no runtime evaluation.
        if matches!(rule, Rule::RuntimeEvaluation | Rule::Symbol) && self.is_own_binding(node) {
            return;
        }
        // A `require` is rejected as the callee of a call (through
        // parentheses, assertions and `.call`/`.apply`/`.bind`) or as any
        // other reference; the call is the construct.
        let construct = if rule == Rule::Require {
            enclosing_call(ast, node).unwrap_or(node)
        } else {
            node
        };
        let at = self.token_span(node);
        let construct = self.token_span(construct);
        self.report(rule, at, vec![construct]);
    }

    /// Whether the reference `node` names a binding a caller's file
    /// declares (an import's local name too).
    fn is_own_binding(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        self.checker.begin_query();
        let symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
            && parent.name(ast) == node
        {
            self.checker.get_shorthand_assignment_value_symbol(parent)
        } else {
            self.checker.get_symbol_at_location(node, true)
        };
        if symbol.is_nil() {
            return false;
        }
        let merged = self.checker.get_merged_symbol(symbol);
        let checker = &*self.checker;
        let files = self.files;
        *self.owned.entry(merged).or_insert_with(|| {
            checker.sym(merged).declarations.iter().any(|declaration| {
                files.is_source(crate::ast::get_source_file_of_node(ast, *declaration))
            })
        })
    }

    /// `module.exports` or `module["exports"]`.
    fn module_exports(&mut self, node: Node) {
        let ast = self.ast;
        // (`(module).exports`, `module!.exports` and `(module as M).exports`
        // too: by name, row `require`.)
        let object = crate::ast::skip_outer_expressions(
            ast,
            node.expression(ast),
            crate::prelude::OuterExpressionKinds::OEK_ALL,
        );
        if object.kind(ast) != SyntaxKind::Identifier || object.text(ast) != "module" {
            return;
        }
        let name = if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
            node.name(ast)
        } else {
            node.argument_expression(ast)
        };
        // (A key `module[exports]` reads the variable `exports`, which is
        // its own error.)
        let names_exports = match name.kind(ast) {
            SyntaxKind::Identifier => node.kind(ast) == SyntaxKind::PropertyAccessExpression,
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => true,
            _ => false,
        } && name.text(ast) == "exports";
        if names_exports {
            self.report_node(Rule::ModuleExports, node);
        }
    }

    /// A hole of an array literal that is no assignment pattern, at the
    /// comma after it.
    fn array_hole(&mut self, node: Node) {
        let ast = self.ast;
        let literal = node.parent(ast);
        if literal.kind(ast) != SyntaxKind::ArrayLiteralExpression
            || self.is_assignment_pattern(literal)
        {
            return;
        }
        let comma = self.token_at(node.end(ast));
        self.report(Rule::ArrayHole, comma, vec![(node.end(ast), comma.1)]);
    }

    /// Whether the array literal `literal` is an assignment target (`[a, ,
    /// b] = …`): the pin's `is_assignment_target`, asked once for each chain
    /// of literals nested in one another (through parentheses, spreads and
    /// `!`, which its walk climbs alike), so the holes of a deep literal
    /// cost no climb each.
    fn is_assignment_pattern(&mut self, literal: Node) -> bool {
        let ast = self.ast;
        let mut chain = Vec::new();
        let mut node = literal;
        let answer = loop {
            if let Some(&known) = self.patterns.get(&node) {
                break known;
            }
            if node.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                chain.push(node);
            }
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ArrayLiteralExpression => node = parent,
                _ => break crate::ast::is_assignment_target(ast, node),
            }
        };
        for literal in chain {
            self.patterns.insert(literal, answer);
        }
        answer
    }

    /// A namespace (a `namespace` or `module` of an identifier name, or a
    /// `global` augmentation) not inside another; returns whether its
    /// children are inside one.
    fn namespace(&mut self, node: Node, in_namespace: bool) -> bool {
        let ast = self.ast;
        if node.name(ast).kind(ast) != SyntaxKind::Identifier {
            return in_namespace;
        }
        if !in_namespace {
            let construct = self.token_span(node);
            let at = (construct.0, node.name(ast).end(ast));
            self.report(Rule::Namespace, at, vec![construct]);
        }
        true
    }

    /// An `await` (of an expression or a `for await`) in no function and
    /// no class static block (the caller's test): top-level `await`. One in
    /// a function of no `async` or in a static block is the pin's error
    /// (TS1308, TS18037), and one in an `async` function is that
    /// function's.
    fn top_level_await(&mut self, construct: Node, keyword: Node) {
        let start = self.token_pos(keyword);
        let at = self.token_at(start);
        let construct = self.token_span(construct);
        self.report(Rule::Async, at, vec![construct]);
    }

    /// The keyword `node` starts with, a token of the construct of
    /// `rule`'s feature (on): no construct of its own.
    fn lifted_keyword(&mut self, rule: Rule, node: Node) {
        let start = self.token_pos(node);
        let at = self.token_at(start);
        self.report(rule, at, Vec::new());
    }

    /// A tagged template, at its tag; with `tagged-templates` on, each part
    /// of its template whose escape leaves its cooked string undefined
    /// (row `template-invalid-escape`).
    fn tagged_template(&mut self, node: Node) {
        let ast = self.ast;
        let tag = self.token_span(node.tag(ast));
        let construct = self.token_span(node);
        self.report(Rule::TaggedTemplate, tag, vec![construct]);
        if !self.features.has(Feature::TaggedTemplates) {
            return;
        }
        let template = node.template(ast);
        let parts: Vec<Node> = match template.kind(ast) {
            SyntaxKind::TemplateExpression => std::iter::once(template.head(ast))
                .chain(
                    template
                        .template_spans(ast)
                        .nodes(ast)
                        .iter()
                        .map(|span| span.literal(ast)),
                )
                .collect(),
            _ => vec![template],
        };
        for part in parts {
            if part
                .template_flags(ast)
                .contains(TokenFlags::CONTAINS_INVALID_ESCAPE)
            {
                self.report_node(Rule::InvalidTemplateEscape, part);
            }
        }
    }

    /// A tuple type the checker gives a rest element (a variadic element
    /// of a type parameter is none).
    fn tuple_rest(&mut self, node: Node) {
        // (A question of its own, as every layer rule's: no count of the
        // check's last statement carries into it.)
        self.checker.begin_query();
        let ty = self.checker.get_type_from_type_node(node);
        let target = match &self.checker.ty(ty).data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => return,
        };
        let rest = match &self.checker.ty(target).data {
            TypeData::Tuple(tuple) => tuple
                .element_infos
                .iter()
                .any(|info| info.flags.intersects(ElementFlags::REST)),
            _ => false,
        };
        if rest {
            self.report_node(Rule::TupleRest, node);
        }
    }

    /// The constructs of the regular-expression literal `node` that the
    /// runtime's engine does not run, each at its own text.
    fn regular_expression(&mut self, node: Node) {
        let text = node.text(self.ast);
        let literal = self.token_span(node);
        for found in regex_syntax::unsupported(text) {
            // (Defences: a place of the literal's text is one of its file,
            // whose positions are `i32`s.)
            let place = |offset: usize| {
                i32::try_from(offset)
                    .ok()
                    .and_then(|offset| literal.0.checked_add(offset))
            };
            let (Some(start), Some(end)) = (place(found.start), place(found.end)) else {
                continue;
            };
            let quoted = text.get(found.start..found.end).unwrap_or_default();
            self.found.push(Finding {
                rule: Rule::RegexSyntax,
                at: (start, end),
                constructs: vec![literal],
                regex: Some((
                    found.construct,
                    crate::quoting::shortened(&crate::sources::text_of(quoted)),
                )),
            });
        }
    }

    /// A class expression, or a class declared below the top level, at its
    /// `class` keyword (after its modifiers and decorators) and name.
    fn nested_class(&mut self, node: Node) {
        let ast = self.ast;
        let construct = self.token_span(node);
        let after = node
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .last()
            .map_or(construct.0, |modifier| modifier.end(ast));
        let keyword = self.token_at(after);
        let name = node.name(ast);
        let end = if name.is_nil() {
            keyword.1
        } else {
            name.end(ast)
        };
        self.report(Rule::NestedClass, (keyword.0, end), vec![construct]);
    }

    /// The forms of a function-like declaration: `async`, a generator's
    /// asterisk, its type parameters where it is a closure or a call
    /// signature, and its overload set.
    fn function_like(&mut self, node: Node) {
        let ast = self.ast;
        let construct = self.token_span(node);
        if let Some(modifier) = node
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::AsyncKeyword)
        {
            let at = self.token_span(modifier);
            self.report(Rule::Async, at, vec![construct]);
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration
        ) {
            let asterisk = node.asterisk_token(ast);
            if !asterisk.is_nil() {
                let at = self.token_span(asterisk);
                self.report(Rule::Generator, at, vec![construct]);
            }
        }
        self.generic_signature(node);
        if is_overloadable(node.kind(ast)) {
            self.overload_set(node);
        }
    }

    /// The type parameters of `node` where it is a generic closure or
    /// signature (`is_generic_closure`), at the parameters.
    fn generic_signature(&mut self, node: Node) {
        let ast = self.ast;
        let parameters = node.type_parameters(ast);
        if let (Some(first), Some(last)) = (parameters.iter().next(), parameters.iter().last())
            && is_generic_closure(ast, node)
        {
            let at = (self.token_span(first).0, last.end(ast));
            let construct = self.token_span(node);
            self.report(Rule::GenericClosure, at, vec![construct]);
        }
    }

    /// The overload set of the declaration `node`, once per set and file:
    /// its symbol's function-like declarations, two or more, one of them a
    /// signature of no body in the caller's file; reported at that file's
    /// first such signature, every declaration of the set in the file its
    /// construct.
    fn overload_set(&mut self, node: Node) {
        let ast = self.ast;
        self.checker.begin_query();
        let symbol = self.checker.get_symbol_of_declaration(node);
        if symbol.is_nil() || !self.overloads.insert(symbol) {
            return;
        }
        let checker = &*self.checker;
        let set = self.sets.entry(symbol).or_insert_with(|| {
            let declarations: Vec<Node> = checker
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .filter(|declaration| is_overloadable(declaration.kind(ast)))
                .collect();
            (declarations.len() >= 2).then(|| {
                let mut by_file: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
                for declaration in declarations {
                    by_file
                        .entry(crate::ast::get_source_file_of_node(ast, declaration))
                        .or_default()
                        .push(declaration);
                }
                by_file
            })
        });
        let Some(declarations) = set.as_ref().and_then(|by_file| by_file.get(&self.root)) else {
            return;
        };
        let Some(signature) = declarations
            .iter()
            .copied()
            .find(|declaration| declaration.body(ast).is_nil())
        else {
            return;
        };
        let declarations = declarations.clone();
        let constructs = declarations
            .iter()
            .map(|declaration| self.token_span(*declaration))
            .collect();
        let at = self.token_span(signature);
        self.report(Rule::Overloads, at, constructs);
    }
}

/// The program's overload sets, by symbol: the declarations of each, by
/// their file, in declaration order; none for a symbol whose declarations
/// make no set (fewer than two of a function-like kind).
type OverloadSets = FxHashMap<SymbolId, Option<FxHashMap<Node, Vec<Node>>>>;

/// Whether `kind` is of a function-like declaration the gate reads (a
/// signature too).
fn is_function_like_declaration(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::CallSignature
            | SyntaxKind::FunctionType
    )
}

/// Whether a declaration of `kind` may be one of an overload set.
fn is_overloadable(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
    )
}

/// Whether the function-like `node`, of type parameters, is a generic
/// closure or call signature (row `generic-function-expressions`): a
/// function expression, an arrow, an object literal's method, a function
/// declared with a body below the top level (a namespace's body is its top
/// level), a call or construct signature, a function type or a constructor
/// type. A method of a class or an interface is none.
fn is_generic_closure(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::CallSignature
        | SyntaxKind::FunctionType
        | SyntaxKind::ConstructSignature
        | SyntaxKind::ConstructorType => true,
        SyntaxKind::MethodDeclaration => {
            node.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
        }
        SyntaxKind::FunctionDeclaration => !node.body(ast).is_nil() && !is_top_level(ast, node),
        _ => false,
    }
}

/// Whether the declaration `node` is at the top level of its file or of a
/// namespace's body.
fn is_top_level(ast: &Ast, node: Node) -> bool {
    matches!(
        node.parent(ast).kind(ast),
        SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
    )
}

/// Whether the identifier `node` is an expression's reference to a name:
/// not a property's or a declaration's name, nor a type's.
fn is_reference(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::PropertyAccessExpression if parent.name(ast) == node => false,
        // `typeof Symbol.iterator` reads `Symbol`; a type's qualified name,
        // and a name right of a dot, read none.
        SyntaxKind::QualifiedName => is_type_query_root(ast, node),
        // `{ exports }` reads `exports`, as `{ a = exports }` does.
        SyntaxKind::ShorthandPropertyAssignment => true,
        _ => crate::ast::is_expression_node(ast, node),
    }
}

/// Whether the identifier `node` is the leftmost name of a type query's
/// qualified name (`typeof Symbol.iterator`).
fn is_type_query_root(ast: &Ast, node: Node) -> bool {
    let mut name = node;
    loop {
        let parent = name.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::QualifiedName if parent.left(ast) == name => name = parent,
            // (`name` is a qualified name here: `node`'s parent is one.)
            SyntaxKind::TypeQuery => return true,
            _ => return false,
        }
    }
}

/// Whether the identifier `node` names a value binding: a variable, a
/// parameter, a binding element, a function, a class, an enum or an
/// import's local name.
fn is_binding_name(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    matches!(
        parent.kind(ast),
        SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ImportClause
            | SyntaxKind::NamespaceImport
            | SyntaxKind::ImportSpecifier
            | SyntaxKind::ImportEqualsDeclaration
    ) && parent.name(ast) == node
}

/// The call whose callee is the reference `node`, through parentheses,
/// assertions, the right of a comma and `.call`, `.apply` or `.bind`; none
/// for another reference.
fn enclosing_call(ast: &Ast, node: Node) -> Option<Node> {
    let mut callee = node;
    loop {
        let parent = callee.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
                if parent.expression(ast) == callee =>
            {
                return Some(parent);
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::ExpressionWithTypeArguments => callee = parent,
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                    && parent.right(ast) == callee =>
            {
                callee = parent;
            }
            // (The callee is its expression: a reference, or what holds
            // one, is no property's name.)
            SyntaxKind::PropertyAccessExpression
                if matches!(parent.name(ast).text(ast), "call" | "apply" | "bind") =>
            {
                callee = parent;
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Gap, Holders, Rule, feature_phrase, gap};
    use crate::features::Feature;
    use submilli_front_end::{FileId, Span};

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span {
            file: FileId(file),
            start,
            end,
        }
    }

    #[test]
    fn holders_hold_a_span_only_within_one_of_their_file() {
        // An outer span before a short one: the greatest end so far holds.
        let holders = Holders::new(vec![span(1, 0, 100), span(1, 10, 12), span(2, 50, 60)]);
        assert!(holders.hold(span(1, 20, 30)));
        assert!(holders.hold(span(1, 0, 100)));
        assert!(holders.hold(span(1, 10, 12)));
        assert!(!holders.hold(span(1, 90, 101)));
        // The other file's span ends past it, but is not of its file.
        assert!(!holders.hold(span(3, 55, 56)));
        assert!(!holders.hold(span(2, 40, 55)));
        assert!(holders.hold(span(2, 55, 60)));
        // Before every span, and with none.
        assert!(!Holders::new(vec![span(1, 5, 9)]).hold(span(1, 0, 1)));
        assert!(!Holders::default().hold(span(1, 0, 1)));
        // A greatest end does not carry over into the next file.
        let holders = Holders::new(vec![span(1, 0, 1000), span(2, 0, 1)]);
        assert!(!holders.hold(span(2, 0, 500)));
    }

    const RULES: [Rule; 26] = [
        Rule::Decorator,
        Rule::Var,
        Rule::ImportEquals,
        Rule::ExportEquals,
        Rule::Require,
        Rule::ModuleExports,
        Rule::RuntimeEvaluation,
        Rule::DynamicImport,
        Rule::ArrayHole,
        Rule::InvalidTemplateEscape,
        Rule::ReservedNamespace,
        Rule::Async,
        Rule::Namespace,
        Rule::Generator,
        Rule::Overloads,
        Rule::Symbol,
        Rule::Using,
        Rule::TaggedTemplate,
        Rule::Label,
        Rule::ObjectAccessor,
        Rule::GenericClosure,
        Rule::ConstructSignature,
        Rule::TupleRest,
        Rule::NestedClass,
        Rule::RegexSyntax,
        Rule::Delete,
    ];

    #[test]
    fn a_rules_error_names_its_features_row_or_its_own() {
        for rule in RULES {
            let row = rule.code().row();
            match rule.feature() {
                Some(feature) => assert_eq!(row, Some(feature.row()), "{rule:?}"),
                None => assert!(
                    row.is_some_and(|row| !row.starts_with("feature:")),
                    "{rule:?}"
                ),
            }
            assert!(
                rule.message().ends_with(" this language profile."),
                "{rule:?}"
            );
            assert!(!rule.repair().is_empty(), "{rule:?}");
        }
    }

    #[test]
    fn every_feature_has_its_rule_and_its_phrase() {
        // (`intersections`, `enum-forms`, `record-keys` and
        // `intrinsic-values` are only the checker's to tell: their rules
        // are `feature_rules`', PRF-013.)
        let checkers = [
            Feature::Intersections,
            Feature::EnumForms,
            Feature::RecordKeys,
            Feature::IntrinsicValues,
        ];
        for feature in Feature::ALL {
            assert_eq!(
                RULES.iter().any(|rule| rule.feature() == Some(feature)),
                !checkers.contains(&feature),
                "{feature:?}"
            );
            assert!(!feature_phrase(feature).is_empty());
        }
    }

    #[test]
    fn the_features_on_by_default_are_those_the_lowering_lowers() {
        // D-862: a feature is on by default exactly when the construct its
        // gate lifts lowers and runs (`Gap::None`), as `Cargo.toml`'s
        // `default` lists it. (`delete` lowers and runs, and is off until it
        // is proven sound, D-1869.)
        let manifest = include_str!("../Cargo.toml");
        let defaults: Vec<&str> = manifest
            .lines()
            .find_map(|line| line.strip_prefix("default = ["))
            .and_then(|list| list.strip_suffix(']'))
            .map(|list| {
                list.split(", ")
                    .map(|name| name.trim_matches('"'))
                    .collect()
            })
            .unwrap_or_default();
        for feature in Feature::ALL {
            assert_eq!(
                defaults.contains(&feature.name()),
                gap(feature) == Gap::None,
                "{}",
                feature.name()
            );
        }
        let lowered = Feature::ALL
            .iter()
            .filter(|feature| gap(**feature) == Gap::None)
            .count();
        assert_eq!(defaults.len(), lowered, "{defaults:?}");
    }
}
