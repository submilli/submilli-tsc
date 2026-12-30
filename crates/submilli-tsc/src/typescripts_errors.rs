//! TypeScript's own errors of a program that a read by a key types wider
//! (D-1626).
//!
//! A read by a key of the value of an `Object.assign` is of the named members'
//! types too (rows `object-assign-record-source`, O-596, and
//! `object-assign-instance-source`, O-217), and so is all that TypeScript
//! infers from it. What takes such a value then takes more than TypeScript
//! has it take, `r[j] = "s"` onto an array's numbers or a `v: (typeof
//! r)[number]`, and a type that TypeScript finds circular may be none. The
//! checker tells most of these by the program's text where they are written
//! (`profile::held_reads`); the rest only TypeScript's types tell. So a program
//! that has such a read is checked once more by a checker that types each as
//! TypeScript does, and what that check alone reports is an error of the
//! program: TypeScript is the target (D-173).
//!
//! Not every such error is. The rows give a read the type of what it may hold,
//! and a program that asks which it is, `typeof r[k] === "string"`, has nothing
//! there by TypeScript's types. So these are left out:
//!
//! - an error of another kind than that of an assignment or of a circular
//!   type ([`is_asked`]): a comparison with a text that TypeScript says the
//!   value is not (TS2367), a member read of a `never` (TS2339);
//! - one of a value that is of another type in each check, and is checked
//!   against the same: the value is what TypeScript types otherwise, not what
//!   takes it. (Where both are the same by their names, `interface I { v: (typeof
//!   r)[number] }`, what a name is of differs, and TypeScript's error stays.)
//! - one of a relation of the profile's own, at types that are not the
//!   program's here;
//! - one where the program's own check has an error.
//!
//! The first check says whether it typed anything otherwise than TypeScript
//! (`Checker::reads_more_than_typescript`), so no other program is checked
//! twice. Where TypeScript's check finds such errors, the program is checked
//! and lowered again with them among its own.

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

use submilli_front_end::compiler_error::CompilerFailure;

use crate::diagnostic::Diagnostic;
use crate::global_scope::GlobalScope;
use crate::hints::Misfit;
use crate::modules::Resolution;
use crate::program::{CheckerPool, Program};
use crate::sources::Files;
use crate::span_sets::Meeting;

/// The codes of a value of a type that is not taken: TS2322, TS2345, TS2353,
/// TS2559, TS2561, TS2739 to TS2741 and TS2769.
const OF_AN_ASSIGNMENT: [i32; 9] = [2322, 2345, 2353, 2559, 2561, 2739, 2740, 2741, 2769];

/// The codes of a type that is inferred from itself.
const OF_A_CYCLE: [i32; 3] = [7022, 7023, 7024];

/// The errors that TypeScript's check of a program found, each with its hints
/// and what its value is and is checked against.
#[derive(Default)]
pub(crate) struct TypeScriptsErrors {
    reported: Vec<crate::prelude::Diagnostic>,
    projected: Vec<Diagnostic>,
    misfits: Vec<Option<Misfit>>,
}

/// Whether an error of the code `code` is one that TypeScript has of a program
/// that this compiler would else accept.
fn is_asked(code: i32) -> bool {
    OF_AN_ASSIGNMENT.contains(&code) || OF_A_CYCLE.contains(&code)
}

impl TypeScriptsErrors {
    /// Of `reported`, what the check of `pool`, by TypeScript's reads, found.
    ///
    /// # Errors
    ///
    /// An internal failure for a span outside its file.
    pub(crate) fn of(
        program: &Program,
        pool: &mut CheckerPool<'_>,
        files: &Files<'_>,
        scope: &GlobalScope<'_>,
        resolution: &Resolution,
        reported: &[crate::prelude::Diagnostic],
    ) -> Result<Self, CompilerFailure> {
        let mut asked = reported.to_vec();
        asked.retain(|error| {
            is_asked(error.code) && error.submilli_rule.is_none() && files.is_source(error.file)
        });
        if asked.is_empty() {
            return Ok(Self::default());
        }
        pool.checker().settle_typed_facts();
        let mut projected = files.project_all(&asked)?;
        crate::hints::attach(
            program,
            pool,
            files,
            scope,
            resolution,
            &asked,
            &mut projected,
        )?;
        let misfits = crate::hints::targets(program, pool, files, scope, resolution, &asked);
        Ok(Self {
            reported: asked,
            projected,
            misfits,
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.reported.is_empty()
    }

    /// Those that the program's own check, of `pool`, has not, where it found
    /// `own`.
    pub(crate) fn beside(
        &self,
        program: &Program,
        pool: &mut CheckerPool<'_>,
        files: &Files<'_>,
        scope: &GlobalScope<'_>,
        resolution: &Resolution,
        own: &[&Diagnostic],
    ) -> Vec<Diagnostic> {
        let own_misfits =
            crate::hints::targets(program, pool, files, scope, resolution, &self.reported);
        let own = own.iter().filter(|error| error.is_error());
        let own = Meeting::new(own.map(|error| error.span).collect());
        let errors = self.projected.iter().zip(&self.misfits).zip(own_misfits);
        errors
            .filter(|((error, misfit), own_misfit)| {
                let is_of_the_value =
                    misfit
                        .as_ref()
                        .zip(own_misfit.as_ref())
                        .is_some_and(|(misfit, own)| {
                            misfit.target == own.target && misfit.source != own.source
                        });
                let is_of_a_cycle = error
                    .code
                    .ts()
                    .is_some_and(|code| OF_A_CYCLE.contains(&code));
                (is_of_a_cycle || !is_of_the_value) && !own.any_meets(error.span)
            })
            .map(|((error, _), _)| error.clone())
            .collect()
    }
}
