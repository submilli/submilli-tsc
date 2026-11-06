//! Keyed hashing for maps whose keys a source chooses (submilli-tsc2's
//! `crates/core/src/hashing.rs` at `5dd7095`, its D-077).
//!
//! A source can choose texts whose Fx hashes collide, which puts them all in
//! one probe chain of a map and makes its operations linear (D-058). A
//! [`KeyedState`] hashes with SipHash-1-3, std's algorithm, under 128 bits
//! of key that the program draws from the OS when it starts, so a source
//! cannot know which texts collide. The keys belong to one program and go
//! with it: no global or thread-local state, and no fallback to fixed keys
//! when the OS gives none; that failure is an [`InternalError`], which the
//! program boundary reports.
//!
//! `getrandom` is pinned with `linux_disable_fallback`: Linux uses its
//! direct system call and macOS `getentropy`, both returning errors, and
//! the file fallback, which has debug assertions around OS calls, is not
//! built. std's `RandomState` is not used, as its key initialization panics
//! when the OS gives no entropy (`lints/production/clippy.toml`).
//!
//! A keyed map's iteration order depends on its keys, so a keyed hash map
//! or set is a lookup structure only: nothing may iterate one into output.
//! A map that is iterated where the order can reach output is a
//! [`KeyedIndexMap`] or [`KeyedIndexSet`], which iterate in insertion order
//! whatever the keys (D-080).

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

use std::hash::BuildHasher;

use siphasher::sip::SipHasher13;

use crate::failure::InternalError;

/// A hash map whose keys are hashed under a program's [`KeyedState`].
pub type KeyedHashMap<K, V> = std::collections::HashMap<K, V, KeyedState>;

/// A hash set whose keys are hashed under a program's [`KeyedState`].
pub type KeyedHashSet<K> = std::collections::HashSet<K, KeyedState>;

/// An insertion-ordered map whose keys are hashed under a program's
/// [`KeyedState`]: its iteration order does not depend on the keys.
pub type KeyedIndexMap<K, V> = indexmap::IndexMap<K, V, KeyedState>;

/// An insertion-ordered set whose keys are hashed under a program's
/// [`KeyedState`]: its iteration order does not depend on the keys.
pub type KeyedIndexSet<K> = indexmap::IndexSet<K, KeyedState>;

/// The private SipHash keys of one program. A clone shares the keys.
///
/// There is no `Default`: drawing fresh keys can fail.
#[derive(Clone, PartialEq, Eq)]
pub struct KeyedState {
    first: u64,
    second: u64,
}

impl KeyedState {
    /// Fresh keys from the OS.
    ///
    /// # Errors
    ///
    /// An internal error when the OS gives no entropy.
    pub fn from_entropy() -> Result<Self, InternalError> {
        Self::from_fill(getrandom::getrandom)
    }

    /// Keys from `fill`, which writes 16 random bytes or fails.
    fn from_fill(
        fill: impl FnOnce(&mut [u8]) -> Result<(), getrandom::Error>,
    ) -> Result<Self, InternalError> {
        let mut bytes = [0u8; 16];
        fill(&mut bytes)
            .map_err(|error| InternalError::new(format!("cannot draw hash keys: {error}")))?;
        let (first, second) = bytes
            .split_first_chunk::<8>()
            .ok_or_else(|| InternalError::new("the program's hash seed has no first 64-bit key"))?;
        let second = second.first_chunk::<8>().ok_or_else(|| {
            InternalError::new("the program's hash seed has no second 64-bit key")
        })?;
        Ok(Self {
            first: u64::from_le_bytes(*first),
            second: u64::from_le_bytes(*second),
        })
    }

    /// Fixed keys, so a test's hashes repeat. Production code draws its keys
    /// (`from_entropy`).
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub const fn for_tests() -> Self {
        Self {
            first: 0x0123_4567_89ab_cdef,
            second: 0xfedc_ba98_7654_3210,
        }
    }

    /// A 64-bit value derived from the keys for `purpose`, for a hash that
    /// is not SipHash but needs a key of the same program (the symbol
    /// table hash, `core::names::TableKey`). SipHash is a pseudorandom
    /// function, so values for different purposes are independent.
    #[must_use]
    pub fn derive(&self, purpose: u64) -> u64 {
        self.hash_one(purpose)
    }

    /// An empty [`KeyedHashMap`] under these keys.
    #[must_use]
    pub fn hash_map<K, V>(&self) -> KeyedHashMap<K, V> {
        KeyedHashMap::with_hasher(self.clone())
    }

    /// An empty [`KeyedHashSet`] under these keys.
    #[must_use]
    pub fn hash_set<K>(&self) -> KeyedHashSet<K> {
        KeyedHashSet::with_hasher(self.clone())
    }

    /// An empty [`KeyedIndexMap`] under these keys.
    #[must_use]
    pub fn index_map<K, V>(&self) -> KeyedIndexMap<K, V> {
        KeyedIndexMap::with_hasher(self.clone())
    }

    /// An empty [`KeyedIndexSet`] under these keys.
    #[must_use]
    pub fn index_set<K>(&self) -> KeyedIndexSet<K> {
        KeyedIndexSet::with_hasher(self.clone())
    }
}

impl std::fmt::Debug for KeyedState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("KeyedState").finish_non_exhaustive()
    }
}

impl BuildHasher for KeyedState {
    type Hasher = SipHasher13;

    fn build_hasher(&self) -> Self::Hasher {
        SipHasher13::new_with_keys(self.first, self.second)
    }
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
    use super::*;

    // Two draws give different keys, so a text's hash differs between
    // programs; a clone hashes as its original.
    #[test]
    fn programs_draw_their_own_keys() {
        let one = KeyedState::from_entropy().unwrap();
        let other = KeyedState::from_entropy().unwrap();
        assert_ne!(one, other);
        assert_ne!(one.hash_one("a"), other.hash_one("a"));
        assert_eq!(one.clone().hash_one("a"), one.hash_one("a"));
        assert_ne!(one.derive(0), one.derive(1));
    }

    // The keys are the 16 bytes the OS gave, little-endian.
    #[test]
    fn keys_are_the_drawn_bytes() {
        let state = KeyedState::from_fill(|bytes| {
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::try_from(index).unwrap();
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(state.first, 0x0706_0504_0302_0100);
        assert_eq!(state.second, 0x0f0e_0d0c_0b0a_0908);
    }

    // A failed draw is an internal error, never fixed keys.
    #[test]
    fn a_failed_draw_is_an_internal_error() {
        let error = KeyedState::from_fill(|_| Err(getrandom::Error::UNSUPPORTED)).unwrap_err();
        assert!(
            error.message().starts_with("cannot draw hash keys"),
            "{error}"
        );
    }
}
