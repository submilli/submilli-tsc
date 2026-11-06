//! JSON impls for `IndexMap` that must live in `submilli_tsc_core`, the crate of
//! `MarshalerTo` and `UnmarshalerFrom` (orphan rule): the decode of Go
//! `collections.OrderedMap`. The `JsonMapKey` bridge for the LSP's map key
//! types had no implementor left and went with SAF-017.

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

use crate::frontend::json::{JsonDecoder, JsonError, UnmarshalerFrom, json_unmarshal_decode};
use indexmap::IndexMap;
use std::hash::BuildHasher;

// Go: collections/ordered_map.go:263 (*OrderedMap).UnmarshalJSONFrom
// PORT: Go `collections.OrderedMap` is `IndexMap`. `IndexMap::insert` keeps
// the first position and replaces the value, like `OrderedMap.Set`. The map
// is the caller's, with the caller's hasher (a keyed one, D-080).
impl<V: UnmarshalerFrom + Default, S: BuildHasher> UnmarshalerFrom for IndexMap<String, V, S> {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        let token = dec.read_token()?;
        if token.kind() == b'n' {
            // By convention, to approximate the behavior of Unmarshal itself,
            // Unmarshalers implement UnmarshalJSON([]byte("null")) as a no-op.
            return Ok(());
        }
        if token.kind() != b'{' {
            return Err(JsonError::new(
                "cannot unmarshal non-object JSON value into Map",
            ));
        }
        while dec.peek_kind() != b'}' {
            let mut key = String::new();
            let mut value = V::default();
            json_unmarshal_decode(dec, &mut key)?;
            json_unmarshal_decode(dec, &mut value)?;
            self.insert(key, value);
        }
        dec.read_token()?;
        Ok(())
    }
}
