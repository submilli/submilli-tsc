//! The flag types of the binder, as `flag_set!` types. It re-exports the
//! syntax crate's `flags`, so `crate::flags::` names both.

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

// The Go integer flag and enum consts of microsoft/TypeScript 673a5f17d713
// (tsc/internal: ast, binder, checker and core), ported 1:1. The file is kept
// in step with Go by hand at each pin bump. Change a value only to follow Go.
// a generator that FND-001 deleted made the first copy; it cannot parse the Go
// source at this pin (multi-line const expressions).

use submilli_tsc_core::flag_set;
pub use submilli_tsc_syntax::flags::*;

flag_set!(ContainerFlags, i32 {
    NONE = 0; // ContainerFlagsNone
    IS_CONTAINER = 1; // ContainerFlagsIsContainer
    IS_BLOCK_SCOPED_CONTAINER = 2; // ContainerFlagsIsBlockScopedContainer
    IS_CONTROL_FLOW_CONTAINER = 4; // ContainerFlagsIsControlFlowContainer
    IS_FUNCTION_LIKE = 8; // ContainerFlagsIsFunctionLike
    IS_FUNCTION_EXPRESSION = 16; // ContainerFlagsIsFunctionExpression
    HAS_LOCALS = 32; // ContainerFlagsHasLocals
    IS_INTERFACE = 64; // ContainerFlagsIsInterface
    IS_OBJECT_LITERAL_OR_CLASS_EXPRESSION_METHOD_OR_ACCESSOR = 128; // ContainerFlagsIsObjectLiteralOrClassExpressionMethodOrAccessor
    IS_THIS_CONTAINER = 256; // ContainerFlagsIsThisContainer
    PROPAGATES_THIS_KEYWORD = 512; // ContainerFlagsPropagatesThisKeyword
});
