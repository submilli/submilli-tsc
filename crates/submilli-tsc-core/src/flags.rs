//! The Go enum types of compiler options and of a file's kind and format,
//! as `int_enum!` types. `options.rs` adds their Go methods.
//!
//! The crates above extend this module with their own flag types
//! (`flags.rs` of the syntax, binder and checker crates).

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

use crate::int_enum;

int_enum!(ModuleDetectionKind, i32 {
    NONE = 0; // ModuleDetectionKindNone
    AUTO = 1; // ModuleDetectionKindAuto
    LEGACY = 2; // ModuleDetectionKindLegacy
    FORCE = 3; // ModuleDetectionKindForce
});

// Go `core.ModuleKind` as the format of one file (`ResolutionMode`): the
// module kind itself is ESNext (D-025), and a `.cts` file or a CommonJS
// package scope still has the CommonJS format.
int_enum!(ModuleKind, i32 {
    NONE = 0; // ModuleKindNone
    COMMON_JS = 1; // ModuleKindCommonJS
    ES_NEXT = 99; // ModuleKindESNext
});

int_enum!(NewLineKind, i32 {
    NONE = 0; // NewLineKindNone
    CRLF = 1; // NewLineKindCRLF
    LF = 2; // NewLineKindLF
});

int_enum!(LanguageVariant, i32 {
    STANDARD = 0; // LanguageVariantStandard
    JSX = 1; // LanguageVariantJSX
});

int_enum!(ScriptKind, i32 {
    UNKNOWN = 0; // ScriptKindUnknown
    // Values 1 and 2 were ScriptKindJS and ScriptKindJSX (JavaScript input is deleted, R-13).
    TS = 3; // ScriptKindTS
    // Value 4 was ScriptKindTSX (JSX input is deleted, R-11).
    // Value 5 is reserved (formerly ScriptKindExternal).
    JSON = 6; // ScriptKindJSON
    // Value 7 is reserved (formerly ScriptKindDeferred).
});
