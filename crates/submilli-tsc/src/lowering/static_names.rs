//! The names of the functions and globals the lowering makes beside a
//! class's statics.
//!
//! A static of the name `s` of the class `C` is `C#static#s`
//! (`mangle::static_member`). What the lowering makes of its own for one is
//! that name with a mark in a segment of its own: a static accessor's half
//! `C#static#s#<get>` (the contract's `StaticAccessorSig::function`), an own
//! property's presence `C#static#s#<present>`. `mangle` escapes the
//! separator within each segment (SUB-2639), so a marked name is no
//! static's, whatever name the source writes (`static "s#<get>"()` is
//! `C#static#s%23<get>`), nor an instance's method's (`"static#s"()` is
//! `C#static%23s`): no name is tried twice.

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

use submilli_front_end::{MangledName, mangle};

/// A static accessor's getter, as upstream's contract names it.
const GETTER: &str = "<get>";
/// A static accessor's setter, by which the validator knows a setter's
/// call ([`is_setter`]).
const SETTER: &str = "<set>";
/// An own property over an inherited static (`static_shadows`): its value's
/// global, and, before a half's mark, the halves its reads and writes call.
pub(super) const OWN: &str = "<own>";
/// The global of whether an own property is present (`static_shadows`).
pub(super) const PRESENT: &str = "<present>";
/// The function that defines an own property over an accessor, between
/// [`OWN`] and the setter's mark (`ShadowOver::Accessor`).
pub(super) const DEFINE: &str = "<define>";
/// The function of a static method a write names, whose static is a field
/// that holds it (`static_shadows`).
pub(super) const HELD: &str = "<held>";
/// A class's copy of a static that reads `this`, before an accessor's
/// half's mark (`static_copies`).
pub(super) const COPY: &str = "<copy>";
/// The global of whether a class is defined, of the empty name
/// (`outer_bindings`).
pub(super) const DEFINED: &str = "<defined>";

/// The mark of a static accessor's getter where `is_getter` says, else its
/// setter's.
pub(super) fn half(is_getter: bool) -> &'static str {
    if is_getter { GETTER } else { SETTER }
}

/// The name of the static `name` of the class `class` with `marks` after
/// it, each a segment of its own.
pub(super) fn marked(class: &MangledName, name: &str, marks: &[&str]) -> MangledName {
    marks
        .iter()
        .fold(mangle::static_member(class, name), |name, mark| {
            mangle::extend(&name, mark)
        })
}

/// Whether `function` is named as a static accessor's setter: its last
/// segment is the setter's mark.
pub(super) fn is_setter(function: &MangledName) -> bool {
    function
        .as_str()
        .rsplit_once(mangle::SEP)
        .is_some_and(|(_, last)| last == SETTER)
}

/// The name a tree's node shows for the global of the mark `mark` beside
/// the static shown as `label` (`C.s#<present>`).
pub(super) fn label(label: &str, mark: &str) -> String {
    format!("{label}{}{mark}", mangle::SEP)
}

#[cfg(test)]
mod tests {
    use super::{COPY, half, is_setter, marked};
    use submilli_front_end::mangle;

    #[test]
    fn a_marked_name_is_no_name_a_source_writes() {
        let class = mangle::package_symbol("main", "C");
        let setter = marked(&class, "s", &[COPY, half(false)]);
        assert_eq!(setter.as_str(), "main#C#static#s#<copy>#<set>");
        assert!(is_setter(&setter));
        assert!(!is_setter(&marked(&class, "s", &[half(true)])));
        // A static and an instance's method the source names so.
        let written = mangle::static_member(&class, "s#<copy>#<set>");
        assert_ne!(written, setter);
        assert!(!is_setter(&written));
        let method = mangle::extend(&class, "static#s");
        assert_ne!(method, mangle::static_member(&class, "s"));
        // A static named as the mark alone is the static's own name.
        assert!(is_setter(&mangle::static_member(&class, "<set>")));
    }
}
