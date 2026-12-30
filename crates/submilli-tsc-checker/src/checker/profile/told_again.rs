//! What one check of a program tells the next one of the values of
//! `Object.assign` with a `Record` (I-2817; D-1686).
//!
//! What a text of a key reads, and whether a value takes what a key reads, hang
//! on the types of what the program writes (`texts_of_keys`, `record_uses`). The
//! check asks while it infers types, so one of those may be what is being
//! inferred, and is not asked for: the read is then given the wider type, and the
//! write is an error. That is sound, but it hangs on the order of the program's
//! functions, and TypeScript accepts what it refuses.
//!
//! So the check notes where it guessed. Once it is over every type is known: each
//! guess is asked again, and where one may be wrong the program is checked by a new
//! checker, which is given the answers. They are assumptions at first, as the type
//! that says otherwise may itself come of a guess (``r[a] = first([r[`x${a}`]])``).
//! What makes them right is asked at the end of each such check: by the types that
//! it found, no write puts more than TypeScript's type where a text was taken to
//! read no more, and no one reads a value by its signature that was taken to be
//! read by keys alone. A value that breaks one of them would have to come of a
//! write that these types tell. An assumption that fails is left out, and the
//! program is checked once more without it.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::record_uses::Followed;
use super::texts_of_keys::TextsOfKeys;
use crate::prelude::*;

/// What the checks of a program told of its values, for the next one.
#[derive(Debug, Clone, Default)]
pub struct ToldValues {
    /// The accesses by a text of a key that no write by a key meets.
    texts: FxHashSet<Node>,
    /// By the declaration of a variable whose value no one reads by its signature,
    /// the accesses by a text of that value.
    names: FxHashMap<Node, Rc<FxHashSet<Node>>>,
}

impl ToldValues {
    fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.names.is_empty()
    }
}

impl Checker<'_> {
    /// Gives the checker, before it checks anything, what the checks of the program
    /// before told.
    pub(crate) fn take_told_values(&mut self, told: ToldValues) {
        let known = &mut self.typed_facts.object_assign;
        known.texts.take_as_unmet(told.texts.iter().copied());
        known.told_before = Some(told);
    }

    /// The accesses by a text of the value of the variable `symbol`, where a check
    /// before told that no one reads it by its signature.
    pub(super) fn told_to_be_read_by_keys(
        &mut self,
        symbol: SymbolId,
    ) -> Option<Rc<FxHashSet<Node>>> {
        let told = self.typed_facts.object_assign.told_before.as_ref()?;
        if told.names.is_empty() {
            return None;
        }
        let declaration = self.sym(symbol).value_declaration;
        let told = self.typed_facts.object_assign.told_before.as_ref()?;
        told.names.get(&declaration).cloned()
    }

    /// What another check of the program is to be given, asked once this one is
    /// over; none where this one stands: it guessed nothing that may be otherwise,
    /// and what it was given holds. A write that was taken for an error matters only
    /// where the check has errors (`has_errors`).
    pub fn values_for_another_check(&mut self, has_errors: bool) -> Option<ToldValues> {
        let known = &mut self.typed_facts.object_assign;
        if !has_errors {
            known.names_not_told.clear();
        }
        let is_asked = match &known.told_before {
            Some(told) => !told.is_empty(),
            None => known.texts.is_guessed || !known.names_not_told.is_empty(),
        };
        if !is_asked {
            return None;
        }
        // (Asked of the types alone; what the check answered stays its own.)
        let told = known.told_before.take();
        let fresh = known.texts.of_the_same_writes();
        let texts = std::mem::replace(&mut known.texts, fresh);
        let alone = std::mem::take(&mut known.read_by_keys_alone);
        let next = match &told {
            Some(told) => self.values_that_fail(told, &texts),
            None => self.values_guessed(&texts),
        };
        let known = &mut self.typed_facts.object_assign;
        known.told_before = told;
        known.texts = texts;
        known.read_by_keys_alone = alone;
        next
    }

    /// What may be otherwise than the first check, which asked for `texts`, guessed.
    fn values_guessed(&mut self, texts: &TextsOfKeys) -> Option<ToldValues> {
        let mut next = ToldValues::default();
        next.texts.extend(self.texts_to_read_as_typescript(texts));
        for symbol in self.typed_facts.object_assign.names_not_told.clone() {
            if let Some(accesses) = self.accesses_by_texts(symbol) {
                let declaration = self.sym(symbol).value_declaration;
                next.names.insert(declaration, accesses);
            }
        }
        (!next.is_empty()).then_some(next)
    }

    /// What is left of `told`, which this check was given and which asked for
    /// `texts`, without what does not hold by its types; none where all of it does.
    fn values_that_fail(&mut self, told: &ToldValues, texts: &TextsOfKeys) -> Option<ToldValues> {
        let mut next = told.clone();
        next.texts
            .retain(|&access| !self.is_met_after_all(access, texts));
        next.names.retain(|&declaration, accesses| {
            let symbol = self.get_symbol_of_declaration(declaration);
            let found = self.accesses_by_texts(symbol);
            found.is_some_and(|found| found == *accesses)
        });
        let is_less = next.texts.len() < told.texts.len() || next.names.len() < told.names.len();
        is_less.then_some(next)
    }

    /// The accesses by a text of the value of the variable `symbol`, where no one
    /// reads it by its signature.
    fn accesses_by_texts(&mut self, symbol: SymbolId) -> Option<Rc<FxHashSet<Node>>> {
        let held = self.get_type_of_symbol(symbol);
        let held = self.get_non_nullable_type(held);
        match self.followed_from(symbol, held, true) {
            Followed::ToKeys(accesses) => Some(accesses),
            Followed::ToAReader | Followed::NotTold => None,
        }
    }
}
