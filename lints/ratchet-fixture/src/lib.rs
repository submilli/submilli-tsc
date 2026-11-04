//! The ratchet fixture: `counted` has one site in `ratchet.tsv`, `clean` is
//! at zero and carries the graduation deny, `macros` defines a macro whose
//! sites count where `user` calls it, `platform` has sites that only one
//! target of the counting pass compiles, `nested` is a directory module at
//! zero and `odd` a module declared with `#[path]`.

pub mod clean;
pub mod counted;
pub mod macros;
pub mod nested;
#[path = "elsewhere/odd.rs"]
pub mod odd;
pub mod platform;
pub mod user;
