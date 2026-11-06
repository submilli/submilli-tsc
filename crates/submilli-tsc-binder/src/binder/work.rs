//! The binder's work allowance (`Counter::BindWork`, D-072): the scans of the
//! bind whose cost grows faster than their input (each link of a chain tested
//! over the rest, each antecedent of a flow label or declaration of a symbol
//! compared with the others, a diagnostic for each earlier declaration of a
//! conflicting name) charge their work, in units of about the same cost, as
//! the pin runs them. It owns no scan; the scans call it.

use submilli_tsc_core::budget::Counter;

use crate::prelude::*;

/// Units of one compare of an id in a contiguous list (a flow node among a
/// label's antecedents, a node among a symbol's declarations).
pub(crate) const COMPARE: u64 = 1;

/// Units of one step of a walk over nodes or labels, which reads a node, a
/// node list's entry or a label (about 16 compares).
pub(crate) const NODE_STEP: u64 = 16;

/// Units of one node visit of a walk that records each node it visits in a
/// map (`get_module_instance_state`: about 4 node steps).
pub(crate) const VISIT: u64 = 64;

/// Units of one byte of source text that a scan reads or copies (the name of
/// a declaration in each of its conflict diagnostics, a label name that a
/// `break` compares).
pub(crate) const BYTE: u64 = 4;

/// Units of one diagnostic object a scan makes (related information
/// included), which also holds memory, and which the boundary copies and
/// sorts: at the allowance (2^30 units) at most 2^19 of them.
pub(crate) const DIAGNOSTIC: u64 = 2048;

/// `units` per item for `items` items.
#[inline]
pub(crate) fn units(items: usize, per_item: u64) -> u64 {
    u64::try_from(items)
        .unwrap_or(u64::MAX)
        .saturating_mul(per_item)
}

/// The steps at `per_step` units each that the allowance can still pay
/// for, and one more: a walk past them is stopped (its charge latches).
#[inline]
pub(crate) fn steps_left(ast: &Ast, per_step: u64) -> usize {
    let steps = ast
        .budget()
        .remaining(Counter::BindWork)
        .checked_div(per_step)
        .unwrap_or(u64::MAX);
    usize::try_from(steps)
        .unwrap_or(usize::MAX)
        .saturating_add(1)
}

/// Charges `units` to `Counter::BindWork`: true when they fit the
/// allowance and no failure is latched. A charge past the allowance latches
/// the limit, which the budget reports.
#[inline]
pub(crate) fn charge(ast: &Ast, units: u64) -> bool {
    if units == 0 {
        return !stopped(ast);
    }
    ast.budget().charge(Counter::BindWork, units).is_ok()
}

/// True once the budget holds a failure: nothing that the bind makes is
/// published then, so the scans that grow faster than their input stop. They
/// also run as a bind returns from its levels (a flow condition of each link
/// of an optional chain tests the rest of the chain) and in the binary frames
/// that bind the rest of a chain, after the limit stopped the bind from
/// entering more levels.
#[inline]
pub(crate) fn stopped(ast: &Ast) -> bool {
    ast.budget().failure().is_some()
}

/// Runs `walk`, a counted form of a syntax-tree walk (`*_counted`), and
/// charges the steps it counts at `NODE_STEP` each: the ancestor and subtree
/// walks that the bind runs once for a node, which cost up to the depth of
/// the node, or the size of a namespace body, each.
#[inline]
pub(crate) fn counted<T>(ast: &Ast, walk: impl FnOnce(&mut usize) -> T) -> T {
    counted_at(ast, NODE_STEP, walk)
}

/// `counted` at `per_step` units a step.
#[inline]
pub(crate) fn counted_at<T>(ast: &Ast, per_step: u64, walk: impl FnOnce(&mut usize) -> T) -> T {
    let mut steps = 0;
    let answer = walk(&mut steps);
    charge(ast, units(steps, per_step));
    answer
}

/// The steps of one walk, charged at `NODE_STEP` each when the walk ends.
/// The walk gives the pin's answer; past the allowance the limit latches and
/// the bind stops at its next level.
pub(crate) struct Walk<'a> {
    ast: &'a Ast,
    steps: usize,
}

impl<'a> Walk<'a> {
    pub(crate) fn new(ast: &'a Ast) -> Self {
        Self { ast, steps: 0 }
    }

    /// One more step of the walk.
    #[inline]
    pub(crate) fn step(&mut self) {
        self.steps = self.steps.saturating_add(1);
    }

    /// `steps` more steps of the walk (a walk it ran inside a step).
    #[inline]
    pub(crate) fn add(&mut self, steps: usize) {
        self.steps = self.steps.saturating_add(steps);
    }
}

impl Drop for Walk<'_> {
    fn drop(&mut self) {
        if self.steps > 0 {
            charge(self.ast, units(self.steps, NODE_STEP));
        }
    }
}
