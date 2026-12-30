//! What a value that may be missing may be: `undefined`, `null`, or either (PRF-278, D-1696).
//! A test for one tells nothing of the other, so each is followed for itself: by what is
//! stored, what a mark or a cast hides, and what a function is given.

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

use std::ops::{BitAnd, BitOr};

use crate::predicate_rules::Rules;
use crate::prelude::{Node, TypeFlags, TypeId};

/// What a value that is missing is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lack {
    Undefined,
    Null,
}

impl Lack {
    pub(super) const EACH: [Self; 2] = [Self::Undefined, Self::Null];

    /// Its `typeof`.
    pub(super) const fn kind(self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "object",
        }
    }
}

/// Which of the two a value may be, though its type says that it is neither.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(in crate::predicate_rules) struct Lacks {
    pub(in crate::predicate_rules) undefined: bool,
    pub(in crate::predicate_rules) null: bool,
}

impl Lacks {
    /// The value is there.
    pub(super) const NONE: Self = Self {
        undefined: false,
        null: false,
    };
    pub(super) const UNDEFINED: Self = Self {
        undefined: true,
        null: false,
    };
    pub(super) const NULL: Self = Self {
        undefined: false,
        null: true,
    };
    /// It is not told which.
    pub(in crate::predicate_rules) const EITHER: Self = Self {
        undefined: true,
        null: true,
    };

    pub(in crate::predicate_rules) const fn any(self) -> bool {
        self.undefined || self.null
    }

    pub(super) const fn has(self, lack: Lack) -> bool {
        match lack {
            Lack::Undefined => self.undefined,
            Lack::Null => self.null,
        }
    }

    /// Those of `lack` that are not of `other`.
    pub(super) const fn without(self, other: Self) -> Self {
        Self {
            undefined: self.undefined && !other.undefined,
            null: self.null && !other.null,
        }
    }

    pub(super) const fn only(lack: Lack) -> Self {
        match lack {
            Lack::Undefined => Self::UNDEFINED,
            Lack::Null => Self::NULL,
        }
    }

    pub(super) fn when(self, is_so: bool) -> Self {
        if is_so { self } else { Self::NONE }
    }
}

impl BitOr for Lacks {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            undefined: self.undefined || other.undefined,
            null: self.null || other.null,
        }
    }
}

impl BitAnd for Lacks {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self {
            undefined: self.undefined && other.undefined,
            null: self.null && other.null,
        }
    }
}

impl FromIterator<Self> for Lacks {
    fn from_iter<I: IntoIterator<Item = Self>>(all: I) -> Self {
        all.into_iter().fold(Self::NONE, Self::bitor)
    }
}

/// What each parameter of a function that is run may be given that is missing, though its
/// type says not: a bit for each, by its place; the last is that of each one past it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(in crate::predicate_rules) struct Given {
    undefined: u32,
    null: u32,
}

impl Given {
    /// Each is given what its type says.
    pub(in crate::predicate_rules) const THERE: Self = Self {
        undefined: 0,
        null: 0,
    };

    /// Any may be given what `lacks` says.
    pub(in crate::predicate_rules) fn each(lacks: Lacks) -> Self {
        Self {
            undefined: if lacks.undefined { u32::MAX } else { 0 },
            null: if lacks.null { u32::MAX } else { 0 },
        }
    }

    pub(in crate::predicate_rules) const fn is_there(self) -> bool {
        self.undefined == 0 && self.null == 0
    }

    /// The bit of the parameter at `place`.
    fn bit(place: usize) -> u32 {
        let place = u32::try_from(place).unwrap_or(u32::MAX).min(31);
        1_u32.checked_shl(place).unwrap_or(0)
    }

    /// Adds that the parameter at `place` may be given what `lacks` says.
    pub(super) fn add(&mut self, place: usize, lacks: Lacks) {
        let bit = Self::bit(place);
        if lacks.undefined {
            self.undefined |= bit;
        }
        if lacks.null {
            self.null |= bit;
        }
    }

    pub(super) fn at(self, place: usize) -> Lacks {
        let bit = Self::bit(place);
        Lacks {
            undefined: self.undefined & bit != 0,
            null: self.null & bit != 0,
        }
    }
}

impl BitOr for Given {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            undefined: self.undefined | other.undefined,
            null: self.null | other.null,
        }
    }
}

impl Rules<'_, '_, '_> {
    /// What the type `ty` says that a value of it may be; nothing of one that does not say what
    /// its values are.
    pub(super) fn lacks_typed(&self, ty: TypeId) -> Lacks {
        let undefined = TypeFlags::UNDEFINED.union(TypeFlags::VOID);
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .map(|part| {
                let flags = self.checker.ty(part).flags;
                Lacks {
                    undefined: flags.intersects(undefined),
                    null: flags.intersects(TypeFlags::NULL),
                }
            })
            .collect()
    }

    /// [`Self::lacks_typed`], of the type of `node`.
    pub(super) fn lacks_by_type(&self, node: Node) -> Lacks {
        self.type_of(node)
            .map_or(Lacks::NONE, |ty| self.lacks_typed(ty))
    }

    /// Whether a value of the type `ty` is of no type that is told: any, or a parameter's.
    pub(super) fn is_untold_type(&self, ty: TypeId) -> bool {
        let untold = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .any(|part| self.checker.ty(part).flags.intersects(untold))
    }

    /// Whether `part`, no union, says nothing of which object a value of it is: `NonNullable<T>`
    /// (`T & {}`) says no more than that there is one.
    pub(super) fn is_of_any_object(&self, part: TypeId) -> bool {
        let untold = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
        self.parts_of(part, TypeFlags::INTERSECTION)
            .into_iter()
            .any(|one| self.checker.ty(one).flags.intersects(untold))
    }
}
