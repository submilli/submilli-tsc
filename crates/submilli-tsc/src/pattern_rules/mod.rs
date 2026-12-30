//! A read TypeScript types `any` while its type is circular (the
//! operator's O-171, D-497; INT-076): what each such read is, and the rule
//! of row `circular-pattern-read` (STC0039), in the layer after the check
//! (D-231), with its repair.
//!
//! In a default of a destructuring pattern, a read of an earlier name of
//! the same pattern (`const [s, t = id<{ k: number }>(s).k] = id(["x"])`)
//! is checked while that name's type waits for the pattern's initializer,
//! which TypeScript checks for the pattern's implied type
//! (`checkDeclarationInitializer` with the pattern as its contextual
//! type): it reads the name as `any` there, with no error. It checks the
//! default again once the name has its type, but keeps what it made
//! meanwhile: a call's signature, and so nothing checks its arguments
//! again; the type of a computed key; a function's inferred result. The
//! read's `any` then reaches any place there with no error.
//!
//! [`settle`] has TypeScript's own check decide (`again`; INT-104, D-1656):
//! once the program's check is over, the part of the default around each
//! such read that the check kept is checked again, by the checker, with
//! the names' types (`Checker::check_anew`): the arguments against the
//! signature the call resolved to, a cast against its type, a value
//! against the type kept of it.
//!
//! - Where that check has no error, the read is sound: the records of it
//!   take the place of those made of the `any`, and every rule after this
//!   and the lowering read the default as TypeScript types it with the
//!   names' types, the narrowings and the members it resolves among them.
//! - An error of it is one TypeScript would report but for the read's
//!   `any` (`id<number>(s)`, `s * 2` of a string): the rule reports it at
//!   the read ([`CircularRead::Rejected`]).
//! - Where TypeScript made a type that stands of the `any` (`id(s)` is
//!   `id<any>`), the read is row `any-ban`'s ([`CircularRead::AnyTyped`],
//!   `any_rules`).
//!
//! What it does not own: a name whose type the check left `any` (circular
//! in its own initializer), which is the pin's error (TS7022), and the
//! lowering's refusal of a read that is not sound, which the error covers
//! (`lowering::narrowing`, INT-026).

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

mod again;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, get_source_file_of_node};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ElementFlags, Node, TypeData, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};

/// The reads of a program that the check made while their variables' types
/// were circular and that are not sound, each with what it is.
#[derive(Clone, Debug, Default)]
pub(crate) struct CircularReads {
    reads: FxHashMap<Node, CircularRead>,
    /// The calls of such a read, or of a value TypeScript typed `any` from
    /// one, as the callee, the receiver or an argument, whose type holds that
    /// `any`.
    calls: FxHashSet<Node>,
    /// The reads, and the nodes from each to the top of the part the check
    /// kept around it: each stays as the check typed it with the read `any`.
    ways: FxHashSet<Node>,
}

/// What a circular read that is not sound is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CircularRead {
    /// Its value reaches a place that TypeScript's check at its
    /// variable's type rejects (`id<number>(s)`, `s * 2` of a string, `s.k`
    /// of a type of no `k`): the rule of row `circular-pattern-read`'s
    /// (O-171).
    Rejected(Rejection),
    /// TypeScript types what its value reaches `any` from it, for good
    /// (row `any-ban`, the operator's O-04, PRF-015), up to this node.
    AnyTyped(Node),
}

/// What TypeScript's check at the variable's type rejects of a circular
/// read's place, by its error's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// A place of another type (an argument, an operand, a cast, a key).
    OtherType,
    /// A function a condition tests with no use of it in the branch it
    /// guards (TS2774).
    UncalledFunction,
    /// A computed name another member of its object literal or class
    /// already declares (TS1117, TS2783, TS2300).
    Duplicate,
    /// A read-only property it writes or deletes (TS2540, TS2542, TS2704).
    ReadOnly,
    /// A property `delete` removes that is not optional (TS2790).
    NotOptional,
    /// A numeric key its tuple has no element at (TS2493, TS2514).
    NoElement,
    /// `void`, which a condition does not test (TS1345).
    Void,
    /// A property its target does not name (TS2353, TS2561), where it may
    /// hide a value of another type.
    Unnamed,
    /// The name itself, a constant, written (TS2588).
    Constant,
    /// The flow of control before it is past TypeScript's limit (TS2563).
    TooDeep,
}

impl Rejection {
    fn of_code(code: u32) -> Self {
        match code {
            2774 => Rejection::UncalledFunction,
            1117 | 2300 | 2783 => Rejection::Duplicate,
            2540 | 2542 | 2704 => Rejection::ReadOnly,
            2790 => Rejection::NotOptional,
            2493 | 2514 => Rejection::NoElement,
            1345 => Rejection::Void,
            2353 | 2561 => Rejection::Unnamed,
            2588 => Rejection::Constant,
            2563 => Rejection::TooDeep,
            _ => Rejection::OtherType,
        }
    }

    const fn place(self) -> &'static str {
        match self {
            Rejection::OtherType => "the value reaches a place of another type",
            Rejection::UncalledFunction => {
                "the value is a function its condition tests and its branch does not use"
            }
            Rejection::Duplicate => "the value names a member its object or class already declares",
            Rejection::ReadOnly => "the value names a read-only property it writes or deletes",
            Rejection::NotOptional => {
                "the value names a property `delete` removes that is not optional"
            }
            Rejection::NoElement => "the value is an index its tuple has no element at",
            Rejection::Void => "the value is `void`, which a condition does not test",
            Rejection::Unnamed => "the value names a property its target does not declare",
            Rejection::Constant => "the default writes it, a constant",
            Rejection::TooDeep => {
                "the control flow around it is too large for TypeScript to analyze at its type"
            }
        }
    }
}

impl CircularReads {
    /// What the read `node` is; `None` of a sound one and of any other
    /// node.
    pub(crate) fn of(&self, node: Node) -> Option<CircularRead> {
        self.reads.get(&node).copied()
    }

    /// Whether the call `node` is of an `any` a circular read made, whose
    /// error is the call's too.
    pub(crate) fn makes_call(&self, node: Node) -> bool {
        self.calls.contains(&node)
    }

    /// Whether `node` is such a read or on the way of its value: an `any` in
    /// its type is the read's.
    pub(crate) fn is_on_way(&self, node: Node) -> bool {
        self.ways.contains(&node)
    }

    /// Notes that TypeScript types `any` from the read `node`, up to
    /// `reached`, unless something else rejects it.
    fn any_typed(&mut self, node: Node, reached: Node) {
        self.reads
            .entry(node)
            .or_insert(CircularRead::AnyTyped(reached));
    }

    /// Notes that TypeScript's check rejects the read `node`; its first
    /// reason stands, but a place of another type, which an error of the
    /// place itself may leave (an element of no type).
    fn reject(&mut self, node: Node, rejection: Rejection) {
        let stands = match self.of(node) {
            Some(CircularRead::Rejected(reason)) => reason != Rejection::OtherType,
            Some(CircularRead::AnyTyped(_)) | None => false,
        };
        if !stands {
            self.reads.insert(node, CircularRead::Rejected(rejection));
        }
    }
}

/// Has TypeScript's check decide each read of the caller's sources that it
/// made while the variable's type was circular (the module documentation):
/// the sound ones are in the typed facts from then on, and the others are
/// the result. Called once the program's check is over, before any rule
/// reads the facts, with the errors of that check, `reported`.
///
/// # Errors
///
/// An internal failure when an error's range is outside its file.
pub(crate) fn settle(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    reported: &[Diagnostic],
) -> Result<CircularReads, CompilerFailure> {
    let ast: &Ast = program.ast();
    let checker = pool.checker();
    let mut reads = CircularReads::default();
    let mut reported: FxHashSet<again::Place> = reported
        .iter()
        .filter_map(|error| Some((error.code.ts()?, error.span)))
        .collect();
    for root in files.roots() {
        again::settle((checker, ast, files), root, &mut reported, &mut reads)?;
    }
    Ok(reads)
}

/// The STC0039 errors of the caller's sources, in the caller's order and
/// by position in each: the rejected reads of `reads`.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    files: &Files<'_>,
    reads: &CircularReads,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let mut rejected: FxHashMap<Node, Vec<(Node, Rejection)>> = FxHashMap::default();
    for (node, read) in &reads.reads {
        if let CircularRead::Rejected(rejection) = read {
            rejected
                .entry(get_source_file_of_node(ast, *node))
                .or_default()
                .push((*node, *rejection));
        }
    }
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut rejected = rejected.remove(&root).unwrap_or_default();
        rejected.sort_by_key(|(node, _)| (node.pos(ast), node.end(ast)));
        for (node, rejection) in rejected {
            let name = text_of(&get_text_of_node(ast, node));
            let place = rejection.place();
            let start = get_token_pos_of_node(ast, node, root, false);
            diagnostics.push(
                Diagnostic::stc(
                    Stc::CircularPatternRead,
                    files.span(root, start, node.end(ast))?,
                    format!(
                        "`{name}` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and {place}"
                    ),
                )
                .with_note(format!(
                    "TypeScript checks this default before `{name}` has its type, and checks nothing of where the value goes"
                ))
                .with_note(format!(
                    "destructure in two statements (declare `{name}` first, then read it), or annotate the pattern"
                )),
            );
        }
    }
    Ok(diagnostics)
}

/// The element flags of the tuple `t` (a reference to a tuple target), by
/// its data: `None` for any other type. The rule of row
/// `array-length-constructor` (`array_rules`) reads it alike.
pub(crate) fn tuple_element_flags(checker: &Checker<'_>, t: TypeId) -> Option<Vec<ElementFlags>> {
    let TypeData::TypeReference(reference) = &checker.ty(t).data else {
        return None;
    };
    let TypeData::Tuple(tuple) = &checker.ty(reference.object.target).data else {
        return None;
    };
    Some(tuple.element_infos.iter().map(|info| info.flags).collect())
}
