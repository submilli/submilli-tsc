//! The exports of a package's root module that the runtime calls itself
//! (INT-134), as upstream's `record_finalizer_argument` and
//! `record_function_invoke` record them from the package's declaration:
//!
//! - a `finalizer(key: string, value: T): void`, which the runtime calls
//!   with a value the session stored: the tree's `finalizer_argument`
//!   checks it as `value as T` checks a value, so `T` must be a type the
//!   back end tests (the operator's O-40, as a checked cast's target,
//!   D-399); else the finalizer is refused with the cast rows' help;
//! - the `run` of a `@functions/<name>` package, which the host invokes
//!   with JSON arguments: the tree's `function_invoke` plans the check of
//!   each argument (`Checked` where the back end tests the parameter's
//!   type, else `Uncastable` with the reason, which upstream records
//!   rather than rejects: a caller of another package passes the value
//!   itself) and the encoding of the result.
//!
//! Only a function of the tree is either: a `finalizer` or a `run` of
//! another form (a `const` of a function type, a generic function, another
//! signature) gets no record, as upstream's, and upstream's back end runs
//! its `finalizers` rule on the tree (row `finalizers`, D-125).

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

use std::collections::BTreeMap;

use submilli_front_end::{
    FinalizerArgumentCheck, FunctionArgumentCheck, FunctionInvokePlan, MangledName, Span, Type,
    ValueKind, ValueSymbol,
};

use super::casts::untested_texts;
use super::exports::{Exported, Namespace};
use super::script::{Lowerer, Step, present};

/// The name of a package's export the runtime calls with a stored value.
const FINALIZER: &str = "finalizer";

/// The name of a `@functions/` package's export the host invokes.
const RUN: &str = "run";

/// The prefix of the packages whose `run` the host invokes (upstream's
/// `functions::FUNCTIONS_MODULE_PREFIX`, the interpreter's, which the
/// contract crate does not export).
const FUNCTIONS_PACKAGE_PREFIX: &str = "@functions/";

impl Lowerer<'_, '_> {
    /// Records the runtime's entries among `exported`, the names the
    /// package's root module exports, from `values`, the tree's functions
    /// and globals as the declaration holds them (see the module
    /// documentation).
    pub(super) fn record_runtime_entries(
        &mut self,
        exported: &[Exported],
        values: &BTreeMap<MangledName, ValueSymbol>,
    ) -> Step<()> {
        let functions = self.package_name().starts_with(FUNCTIONS_PACKAGE_PREFIX);
        for name in exported {
            let finalizer = name.public == FINALIZER;
            let run = functions && name.public == RUN;
            if name.namespace != Namespace::Value || !(finalizer || run) {
                continue;
            }
            // (Another package's function was refused where it was
            // exported, CD-041.)
            let Some(value) = self.value_of(name.symbol, values) else {
                continue;
            };
            if finalizer {
                self.record_finalizer_argument(name, &value)?;
            } else {
                self.record_function_invoke(&value, name.at)?;
            }
        }
        Ok(())
    }

    /// The tree's `finalizer_argument` of the exported `finalizer` `value`
    /// (`name`): the check of the value it receives, a type the back end
    /// tests; else its refusal.
    fn record_finalizer_argument(&mut self, name: &Exported, value: &ValueSymbol) -> Step<()> {
        let Some(ty) = finalizer_value_type(&value.kind) else {
            return Ok(());
        };
        if let Some(untested) = self.untested_part(ty) {
            let (help, note) = untested_texts(&untested);
            let help = format!(
                "the runtime checks the value a `finalizer` receives as a cast to its type \
                 checks it: {help}"
            );
            // The type as the program writes it; else as the declaration
            // holds it.
            let ast = self.ast;
            let written = self
                .checker
                .sym(name.symbol)
                .declarations
                .first()
                .and_then(|declaration| declaration.parameters(ast).iter().nth(1))
                .and_then(|parameter| present(parameter.type_(ast)));
            let text = written.map_or_else(|| ty.to_string(), |node| self.source_text(node));
            let construct = format!("a `finalizer` of a value of type `{text}`");
            return Err(self.refuse_rejected(name.node, &construct, help, (name.at, note)));
        }
        self.record_runtime_type_test(ty, name.at)?;
        self.typed_ast.finalizer_argument = Some(FinalizerArgumentCheck {
            target: ty.clone(),
            check: ty.clone(),
        });
        Ok(())
    }

    /// The tree's `function_invoke` of the exported `run` `value` of a
    /// `@functions/` package: of each parameter, its check where the back
    /// end tests its type, else the reason it does not; and the type of
    /// the result, each test recorded at `at`, the export. A generic `run`
    /// has none.
    fn record_function_invoke(&mut self, value: &ValueSymbol, at: Span) -> Step<()> {
        let ValueKind::Function {
            generics,
            params,
            ret,
            ..
        } = &value.kind
        else {
            return Ok(());
        };
        if !generics.is_empty() {
            return Ok(());
        }
        let mut arguments = Vec::with_capacity(params.len());
        for param in params {
            match self.untested_part(&param.ty) {
                None => {
                    self.record_runtime_type_test(&param.ty, at)?;
                    arguments.push(FunctionArgumentCheck::Checked(Box::new(
                        FinalizerArgumentCheck {
                            target: param.ty.clone(),
                            check: param.ty.clone(),
                        },
                    )));
                }
                Some(untested) => {
                    let (_, reason) = untested_texts(&untested);
                    arguments.push(FunctionArgumentCheck::Uncastable { reason });
                }
            }
        }
        self.typed_ast.function_invoke = Some(FunctionInvokePlan {
            arguments,
            return_type: ret.clone(),
        });
        Ok(())
    }
}

/// The type of the value a `finalizer` of the signature
/// `finalizer(key: string, value: T): void` receives, `T`; `None` for a
/// value of another form (upstream's `finalizers::value_type`).
fn finalizer_value_type(kind: &ValueKind) -> Option<&Type> {
    let ValueKind::Function {
        generics,
        params,
        ret,
        ..
    } = kind
    else {
        return None;
    };
    let [key, value] = params.as_slice() else {
        return None;
    };
    let plain = params
        .iter()
        .all(|param| !param.optional && !param.rest && param.default.is_none());
    (generics.is_empty() && key.ty == Type::String && plain && *ret == Type::Void)
        .then_some(&value.ty)
}
