//! Access to the program's `RefCell` state without the panicking
//! `borrow` and `borrow_mut` (`lints/README.md`). A program runs on one
//! thread and no method holds a borrow across a call that reaches the same
//! cell, so a borrow does not fail; were it to, the caller gets `None` and
//! decides: a cache reads as a miss and keeps nothing (its answer is the
//! same), other state latches an internal error (`Ast::fail`) where an `Ast`
//! is at hand.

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

use std::cell::RefCell;

use crate::ast::Ast;

/// `read` and `write` on a `RefCell`: `try_borrow` and `try_borrow_mut` that
/// run a closure on the value.
pub(crate) trait CellAccess<T: ?Sized> {
    /// `f` on the value, or `None` when the cell is borrowed mutably.
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R>;
    /// `f` on the value borrowed mutably, or `None` when the cell is borrowed.
    fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R>;
    /// `read`, or the default value with an internal error latched on `ast`.
    fn read_or_fail<R: Default>(&self, ast: &Ast, f: impl FnOnce(&T) -> R) -> R;
    /// `write`, or the default value with an internal error latched on `ast`.
    fn write_or_fail<R: Default>(&self, ast: &Ast, f: impl FnOnce(&mut T) -> R) -> R;
}

impl<T: ?Sized> CellAccess<T> for RefCell<T> {
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.try_borrow().ok().map(|value| f(&value))
    }

    fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.try_borrow_mut().ok().map(|mut value| f(&mut value))
    }

    fn read_or_fail<R: Default>(&self, ast: &Ast, f: impl FnOnce(&T) -> R) -> R {
        self.read(f).unwrap_or_else(|| {
            lent(ast);
            R::default()
        })
    }

    fn write_or_fail<R: Default>(&self, ast: &Ast, f: impl FnOnce(&mut T) -> R) -> R {
        self.write(f).unwrap_or_else(|| {
            lent(ast);
            R::default()
        })
    }
}

/// The internal error of a cell that is lent already.
#[cold]
fn lent(ast: &Ast) {
    ast.fail("cells: a program cell is lent already");
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::CellAccess;
    use std::cell::RefCell;

    #[test]
    fn a_borrowed_cell_gives_none() {
        let cell = RefCell::new(1);
        assert_eq!(cell.read(|v| *v), Some(1));
        assert_eq!(cell.write(|v| std::mem::replace(v, 2)), Some(1));
        let held = cell.borrow();
        assert_eq!(cell.write(|v| *v), None);
        assert_eq!(cell.read(|v| *v), Some(2));
        drop(held);
        let held = cell.borrow_mut();
        assert_eq!(cell.read(|v| *v), None);
        drop(held);
    }

    #[test]
    fn a_lent_cell_latches_and_gives_the_default() {
        let ast = &crate::ast::Ast::for_tests();
        let cell = RefCell::new(3);
        assert_eq!(cell.read_or_fail(ast, |v| *v), 3);
        assert!(ast.budget().failure().is_none());
        let held = cell.borrow_mut();
        assert_eq!(cell.read_or_fail(ast, |v| *v), 0);
        assert!(ast.budget().failure().is_some());
        drop(held);
    }
}
