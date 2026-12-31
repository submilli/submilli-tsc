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
//! Only a function is either: a `finalizer` or a `run` of another form (a
//! `const` of a function type, a generic function, another signature) gets
//! no record, as upstream's, and upstream's back end runs its `finalizers`
//! rule on the tree (row `finalizers`, D-125).
//!
//! The runtime calls the package's own Wasm export `<package>#finalizer` or
//! `<package>#run`, and another package's function that the package exports
//! under the name has none (CD-041). So the tree gets a function of the
//! package that passes its parameters on to that one, and the entry is of it
//! (I-1315, D-1792). The declaration holds the other package's function, as
//! of any re-export: a consumer's `run` is that function itself.
//!
//! A script's generic `main` is an entry too: the runtime's entry call
//! passes it a type argument for each type parameter, its bound, or
//! `unknown` where it has none or the bound names a type parameter
//! (upstream's `entry_type_arguments`, `codegen/runtime_descriptors.rs`).
//! Each is tested as a generic call's type argument is, so its runtime
//! test is recorded, as upstream's `add_typed_function` records it
//! (`infer/mod.rs`; INT-009).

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

use submilli_front_end::typed_ast::{ExportEntry, ExportKind};
use submilli_front_end::{
    FinalizerArgumentCheck, FunctionArgumentCheck, FunctionInvokePlan, GenericParameters, Ident,
    MangledName, Span, Type, ValueKind, ValueSymbol, mangle,
};

use super::casts::untested_texts;
use super::exports::{Exported, Exports, Namespace, Origin, go_on};
use super::function_values::{Adapted, adapter_takes, added_function, fills_defaults};
use super::script::{Lowerer, Step, Stop, present};

/// The name of a package's export the runtime calls with a stored value.
const FINALIZER: &str = "finalizer";

/// The name of a `@functions/` package's export the host invokes.
const RUN: &str = "run";

/// The prefix of the packages whose `run` the host invokes (upstream's
/// `functions::FUNCTIONS_MODULE_PREFIX`, the interpreter's, which the
/// contract crate does not export).
const FUNCTIONS_PACKAGE_PREFIX: &str = "@functions/";

/// The segment of the functions of the tree that are the runtime's entries
/// of another package's ([`added_function`]).
const ENTRY: &str = "<entry>";

/// An export of a package that the runtime calls itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeEntry {
    Finalizer,
    Run,
}

impl RuntimeEntry {
    /// Whether the runtime calls a value of `kind` as this entry: it gives
    /// any other an error of its own (see the module documentation).
    fn is_called_as(self, kind: &ValueKind) -> bool {
        match self {
            Self::Finalizer => finalizer_value_type(kind).is_some(),
            Self::Run => {
                matches!(kind, ValueKind::Function { generics, .. } if generics.is_empty())
            }
        }
    }
}

/// The name of the function the runtime's entry call runs.
pub(super) const MAIN: &str = "main";

impl<'l> Lowerer<'l, '_> {
    /// Records the runtime tests of the type arguments the entry call
    /// passes a script's generic `main` (see the module documentation):
    /// the tree's first function of the name, as the back end finds it. A
    /// package's `main` is no entry.
    pub(super) fn record_entry_type_arguments(&mut self) -> Step<()> {
        if self.modules.root_module().is_some() {
            return Ok(());
        }
        let Some(main) = self
            .typed_ast
            .functions
            .iter()
            .find(|function| function.name.name == MAIN)
        else {
            return Ok(());
        };
        let span = main.name.span;
        let arguments: Vec<Type> = main
            .generics
            .iter()
            .map(|name| match main.generics.constraints.get(name) {
                Some(bound) if !names_free_type_parameter(bound) => bound.clone(),
                _ => Type::Unknown,
            })
            .collect();
        for argument in &arguments {
            self.record_runtime_type_test(argument, span)?;
        }
        Ok(())
    }

    /// Records the runtime's entries among `exported`, the names the
    /// package's root module exports, from `values`, the tree's functions
    /// and globals as the declaration holds them (see the module
    /// documentation). A name exported as a type alone is none: the runtime
    /// finds no value of it (`PackageDeclaration::exported_value`).
    pub(super) fn record_runtime_entries(
        &mut self,
        exported: &[Exported],
        values: &BTreeMap<MangledName, ValueSymbol>,
    ) -> Step<()> {
        let functions = self.package_name().starts_with(FUNCTIONS_PACKAGE_PREFIX);
        for name in exported {
            let entry = match name.public.as_str() {
                FINALIZER => RuntimeEntry::Finalizer,
                RUN if functions => RuntimeEntry::Run,
                _ => continue,
            };
            if name.namespace != Namespace::Value || name.what == Exports::TypeOnly {
                continue;
            }
            if let Some(value) = self.value_of(name.symbol, values) {
                self.record_entry(entry, name, &value)?;
            } else if let Some(value) = self.global_value(name.symbol)
                && entry.is_called_as(&value.kind)
            {
                match self.export_foreign_entry(name, value) {
                    Ok(()) => self.record_entry(entry, name, value)?,
                    Err(stop) => go_on(stop)?,
                }
            }
        }
        Ok(())
    }

    /// The record of the entry `entry` of the export `name`, of `value`.
    fn record_entry(
        &mut self,
        entry: RuntimeEntry,
        name: &Exported,
        value: &ValueSymbol,
    ) -> Step<()> {
        match entry {
            RuntimeEntry::Finalizer => self.record_finalizer_argument(name, value),
            RuntimeEntry::Run => self.record_function_invoke(value, name.at),
        }
    }

    /// Adds to the tree the function of the package that calls `value`,
    /// another package's function, and its export under the name of
    /// `name`, by which the runtime finds it.
    fn export_foreign_entry(&mut self, name: &Exported, value: &'l ValueSymbol) -> Step<()> {
        let ValueKind::Function {
            overloads,
            params,
            ret,
            ..
        } = &value.kind
        else {
            return Ok(());
        };
        let public = &name.public;
        // (Only a declaration no source gives has the last two forms.)
        let untaken = if !overloads.is_empty() {
            Some("an overloaded function, of which the runtime's call takes one signature")
        } else if fills_defaults(params) {
            Some("whose parameter's default the runtime's call cannot fill in")
        } else if !adapter_takes(params, name.at) {
            Some("whose parameters no function of the package takes")
        } else if params
            .iter()
            .map(|param| &param.ty)
            .chain([ret])
            .any(names_free_type_parameter)
        {
            Some("whose signature names a type parameter it does not declare")
        } else {
            None
        };
        if let Some(untaken) = untaken {
            return Err(self.refuse_with_note(
                name.node,
                &format!(
                    "the export of another package's function as the package's `{public}`, \
                     {untaken}"
                ),
                format!(
                    "declare `export function {public}(…)` here and call the other package's \
                     function in it"
                ),
            ));
        }
        let callee = match self.library.virtual_function(&value.mangled_name) {
            Some((dispatch, tool)) => {
                if !matches!(ret.peel(), Type::Unknown) && self.untested_part(ret).is_some() {
                    return Err(self.refuse_untested_tool(
                        name.node,
                        (dispatch, tool),
                        &format!(
                            "the export of a function of a virtual package whose result the back \
                             end cannot test as the package's `{public}`"
                        ),
                    ));
                }
                Adapted::Virtual(dispatch, tool)
            }
            None => Adapted::Package(&value.mangled_name),
        };
        let mangled = added_function(self.package_name(), ENTRY, public);
        let ident = Ident {
            name: public.clone(),
            span: name.at,
        };
        let function = self.adapter((ident, mangled.clone()), callee, (params, ret))?;
        self.typed_ast.functions.push(function);
        self.typed_ast.exports.push(ExportEntry {
            public_name: mangle::package_symbol(self.package_name(), public),
            target: mangled,
            kind: ExportKind::Function,
            span: name.at,
        });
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
            // The type as the program writes it; else (another package's
            // function) as the declaration holds it.
            let ast = self.ast;
            let own = self.export_origin(name.symbol) == Origin::Own;
            let written = self
                .checker
                .sym(name.symbol)
                .declarations
                .first()
                .filter(|_| own)
                .and_then(|declaration| declaration.parameters(ast).iter().nth(1))
                .and_then(|parameter| present(parameter.type_(ast)));
            let text = written.map_or_else(|| ty.to_string(), |node| self.source_text(node));
            let message =
                format!("a `finalizer`'s value of type `{text}` cannot be checked at run time");
            return Err(self.reject(name.node, untested.code(), message, help, (name.at, note)));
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

/// Whether `ty` names a type parameter that no function type within it
/// declares (upstream's `runtime_descriptors::parameters` is not empty):
/// through aliases, refinements and `readonly`, into arrays, tuples,
/// unions, the arguments of references, objects' fields and index
/// signatures, and functions' parameters and results. Iterative and
/// linear: a type is as deep as the type limits allow, and the names the
/// function types around a part declare are counted as the walk enters
/// and leaves them.
fn names_free_type_parameter(ty: &Type) -> bool {
    enum Walk<'t> {
        Visit(&'t Type),
        Leave(&'t GenericParameters),
    }
    // How many of the function types around the visited part declare
    // each name.
    let mut declared: rustc_hash::FxHashMap<&str, usize> = rustc_hash::FxHashMap::default();
    let mut pending: Vec<Walk<'_>> = vec![Walk::Visit(ty)];
    while let Some(step) = pending.pop() {
        let ty = match step {
            Walk::Visit(ty) => ty,
            Walk::Leave(generics) => {
                for name in generics.iter() {
                    if let Some(count) = declared.get_mut(name.as_str()) {
                        *count = count.saturating_sub(1);
                    }
                }
                continue;
            }
        };
        match ty.peel() {
            Type::TypeVar(name) | Type::GenericParam { name, .. } => {
                if declared.get(name.as_str()).is_none_or(|count| *count == 0) {
                    return true;
                }
            }
            Type::Array(element) => pending.push(Walk::Visit(element)),
            Type::Tuple(tuple) => pending.extend(tuple.all_types().map(Walk::Visit)),
            Type::Union(members) => pending.extend(members.iter().map(Walk::Visit)),
            Type::ClassRef { args, .. }
            | Type::InterfaceRef { args, .. }
            | Type::AliasRef { args, .. } => pending.extend(args.iter().map(Walk::Visit)),
            Type::Object {
                fields,
                index,
                more_indexes,
            } => {
                pending.extend(
                    submilli_front_end::stored_index_signatures(index, more_indexes)
                        .map(|index| Walk::Visit(index.value.as_ref())),
                );
                pending.extend(fields.values().map(|field| Walk::Visit(&field.ty)));
            }
            Type::Function {
                generics,
                params,
                ret,
                ..
            } => {
                for name in generics.iter() {
                    let count = declared.entry(name.as_str()).or_default();
                    *count = count.saturating_add(1);
                }
                pending.push(Walk::Leave(generics));
                pending.extend(params.iter().map(Walk::Visit));
                pending.push(Walk::Visit(ret));
            }
            _ => {}
        }
    }
    false
}
