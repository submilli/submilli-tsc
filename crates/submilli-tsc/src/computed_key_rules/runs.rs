//! The run through an object literal: what it has written by a computed name,
//! what it surely writes again after it, and which members are known to take
//! the values of a type.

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

use rustc_hash::FxHashMap;

use super::names::Written;
use super::writes::{Key, Member};
use crate::prelude::{Name, TypeId};

/// The state of the run through a literal.
pub(super) struct Run {
    /// The names that each literal surely writes, by its number.
    sure: Vec<Vec<Name>>,
    /// How many of the writes still to come surely write each name.
    later: FxHashMap<Name, usize>,
    /// The members written by now, each with its number in their order.
    pub(super) before: Vec<(usize, Member)>,
    /// The number of the next one.
    next: usize,
    /// Where each literal that a spread copies, and the run is in, begins
    /// among them: what it writes is of its own way alone.
    ways: Vec<usize>,
    /// The number of the first member not known to take each value of a type
    /// by each key of some names.
    told: FxHashMap<Told, usize>,
}

/// What a key's value and its names have alike with another's.
type Told = (TypeId, (TypeId, Written));

/// The members that are not yet known to take the values of a key's type.
pub(super) struct Untold {
    told: Told,
    /// Where they begin among those written by now.
    pub(super) from: usize,
    /// The number of the first.
    first: usize,
    /// Whether one before those that are asked now is still not known.
    is_stopped: bool,
}

impl Untold {
    /// The member of the number `number` is known to take them.
    pub(super) fn take(&mut self, number: usize) {
        if !self.is_stopped {
            self.first = number.saturating_add(1);
        }
    }

    /// The member at hand, and so none after it, is not known to.
    pub(super) fn stop(&mut self) {
        self.is_stopped = true;
    }
}

impl Run {
    pub(super) fn new(sure: Vec<Vec<Name>>) -> Run {
        let mut run = Run {
            sure,
            later: FxHashMap::default(),
            before: Vec::new(),
            next: 0,
            ways: Vec::new(),
            told: FxHashMap::default(),
        };
        run.expect(0);
        run
    }

    /// Adds the names that the literal of the number `way` surely writes to
    /// those still to come.
    fn expect(&mut self, way: usize) {
        for name in self.sure.get(way).into_iter().flatten() {
            let count = self.later.entry(*name).or_default();
            *count = count.saturating_add(1);
        }
    }

    /// Comes to what surely writes `names`.
    pub(super) fn reach(&mut self, names: &[Name]) {
        for name in names {
            if let Some(count) = self.later.get_mut(name) {
                *count = count.saturating_sub(1);
            }
        }
    }

    /// Writes `members`.
    pub(super) fn write(&mut self, members: Vec<Member>) {
        for member in members {
            self.before.push((self.next, member));
            self.next = self.next.saturating_add(1);
        }
    }

    /// Goes into the literal of the number `way`, which a spread copies.
    pub(super) fn enter(&mut self, way: usize) {
        self.expect(way);
        self.ways.push(self.before.len());
    }

    /// Goes out of it: what the literal has of it follows, as the spread's.
    pub(super) fn leave(&mut self) {
        self.before.truncate(self.ways.pop().unwrap_or_default());
    }

    /// Whether the run is in a literal that a spread copies.
    pub(super) fn is_in_a_way(&self) -> bool {
        !self.ways.is_empty()
    }

    /// Whether a write still to come surely writes `name`.
    pub(super) fn writes_again(&self, name: Name) -> bool {
        self.later.get(&name).is_some_and(|count| *count > 0)
    }

    /// The members to ask of `key`.
    pub(super) fn untold(&self, key: &Key) -> Untold {
        let told = (key.ty, key.names.told_by());
        let first = self.told.get(&told).copied().unwrap_or_default();
        Untold {
            told,
            from: self.before.partition_point(|(number, _)| *number < first),
            first,
            is_stopped: false,
        }
    }

    /// Keeps what is known of the members after a key has asked them.
    pub(super) fn tell(&mut self, untold: Untold) {
        self.told.insert(untold.told, untold.first);
    }
}
