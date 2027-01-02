//! The budget of one program: the limits that bound its work, and the
//! per-program state that enforces them (submilli-tsc2's `Budget`,
//! `crates/core/src/budget.rs` at `5dd7095`).
//!
//! A [`Bound`] caps a measured size or depth: the code that measures it
//! passes the value, including the level or item it is about to add, to
//! [`Budget::check`]. A [`Counter`] is an allowance spent over the whole
//! program through [`Budget::charge`]. Either one running out is a
//! [`LimitExceeded`] and, at the program boundary, a
//! `CompilerFailure::Limit`.
//!
//! The first failure latches: every later check and charge fails with it,
//! so a caller that dropped the error cannot keep compiling, and
//! [`Budget::checkpoint`] reports it where a phase can stop. Code that meets
//! a broken invariant and cannot return a `Result` yet latches an
//! [`InternalError`] the same way ([`Budget::fail`]): it goes on with a
//! neutral value, and the boundary reports the failure and publishes
//! nothing that the value reached.
//!
//! A `Budget` is shared by `&`, as every phase reads the program's `Ast` by
//! `&` (`docs/architecture.md`), so its state is in cells; no method can
//! panic.
//!
//! The limits: `NameCount` is the interner's id space (the pin has no such
//! limit; the port's ids are 31 bits, D-058). Each area issue added the depth
//! and work limits of its own recursions, with maxima measured at its sites:
//! SAF-003 the parser's nesting (`ParserNesting`), the regular-expression
//! scanner's (`RegExpNesting`) and the size of a scanned text
//! (`SourceTextBytes`), which `pin` mode charges too (D-070); SAF-004 the syntax
//! tree's walks (`SyntaxVisitDepth`, `DynamicImportWalk`, D-071); SAF-005 the
//! binder's (`BindDepth`, `BindWork`, D-072); HRD-001 the checks of an
//! expression within each other (`CheckDepth`, D-2055). `ProgramWork` and
//! `ProgramMemory` are of everything after the bind together, the checks, the
//! rules, the hints and the lowering (HRD-002, D-2112): what ends each walk
//! that has no bound of its own. These two have their limit again for each so
//! many bytes of the program's own text, so that no long program meets them
//! for its length. The sizes of a type and of the typed tree are the contract's
//! limits, which the lowering holds itself (`lowering::types`).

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

use std::cell::{Cell, OnceCell};

use crate::failure::{Fatal, InternalError, LimitExceeded, LimitReason, Span};

/// The limit constants. A value may be tightened, never loosened, relative
/// to the runtime's.
pub mod limits {
    /// Distinct names of one program: the sequence numbers of
    /// `core::names` are 31 bits, and 0 is the empty name.
    pub const MAX_NAMES: u64 = (1 << 31) - 1;
    /// Guarded recursion levels of the parser: every cycle of the
    /// grammar's recursion (statements, expressions, types, binding
    /// patterns, JSDoc names and tags) enters at least one, so the bound
    /// caps the parser's stack (D-070).
    pub const MAX_PARSER_NESTING: u64 = 4096;
    /// Nesting of groups and of class sets in one regular expression,
    /// which the scanner's regular-expression check walks recursively
    /// (D-070).
    pub const MAX_REGEXP_NESTING: u64 = 256;
    /// Bytes of one text the scanner reads: its positions are `i32`, as
    /// the pin's Go `int` positions are in this port (D-070).
    pub const MAX_SOURCE_TEXT_BYTES: u64 = (1 << 31) - 1;
    /// Nested visits of one syntax visitor (`ast::NodeVisitor`): each
    /// level of a visit callback that visits the children of its node
    /// enters one (D-071).
    pub const MAX_SYNTAX_VISIT_DEPTH: u64 = 4096;
    /// Steps of the dynamic-import scan of one file
    /// (`ast::for_each_dynamic_import_or_require_call`): each `import` or
    /// `require` word costs the depth of the node at it (D-071, I-018).
    pub const MAX_DYNAMIC_IMPORT_WALK: u64 = 1 << 24;
    /// Nested levels of the binder's walk of one file (`Binder::bind`):
    /// each node it binds inside another enters one, and the binder's work
    /// stack binds a chain of binary expressions in one (D-072).
    pub const MAX_BIND_DEPTH: u64 = 4096;
    /// Checks of an expression within each other (`check_expression_ex`): of
    /// its parts, and of each declaration whose type it reads, which the pin
    /// bounds by nothing but Go's stack. The heaviest chain measured takes
    /// 3.5 KiB of the compile thread's 1 GiB for each, and the limit leaves 8
    /// (D-2055).
    pub const MAX_CHECK_DEPTH: u64 = 1 << 17;
    /// Units of the binder's scans over one program whose cost grows faster
    /// than their input, weighted by cost (`binder::work`): 1 for an id compare
    /// in a list (a label's antecedents, a symbol's declarations), 4 for a byte
    /// of source text read or copied, 16 for a node or label step of a walk, 64
    /// for a node visit that a walk records in a map, 2,048 for a diagnostic
    /// object (D-072).
    pub const MAX_BIND_WORK: u64 = 1 << 30;
    /// Nested levels of one module resolution
    /// (`ResolutionState::load_module_from_target_export_or_import`): each
    /// target of a package.json `exports` or `imports` entry that the
    /// resolver enters, inside a condition, an array or the resolution of an
    /// `imports` target that names another specifier, is one (SAF-006, I-014).
    pub const MAX_MODULE_RESOLUTION_DEPTH: u64 = 256;
    /// Bytes that the position conversions of one program walk from a line
    /// start (`scanner_util`): the UTF-16 column of a position walks its line
    /// up to it, and the end of a line walks the line (SAF-006, I-022).
    pub const MAX_LINE_WALK: u64 = 1 << 30;
    /// Resolutions that `imports` targets naming another specifier start
    /// within one outermost module resolution
    /// (`DefaultResolver::enter_nested_resolution`): the only place where a
    /// resolution starts another, so a fan-out of such targets, which tries
    /// 2^n resolutions, stops within a constant times one resolution's work
    /// (SAF-006, D-076).
    pub const MAX_NESTED_MODULE_RESOLUTIONS: u64 = 32;
    /// Bytes of the names and paths that package.json `exports` and
    /// `imports` targets and `paths` or `typesVersions` substitutions map a
    /// specifier to within one outermost module resolution
    /// (`ResolutionState::charge_name_bytes`): a pattern target puts the
    /// subpath at each of its stars, so a target of many stars, or a chain of
    /// them, made names that grew without bound; an array of targets makes,
    /// normalizes and probes one for each; and each substitution loads the
    /// package's directory, which tries every substitution again. Each name
    /// also counts 256 bytes for the probes that follow it, which an empty
    /// name costs too, and each load of a package's directory counts the
    /// size of the `typesVersions` table it builds and scans again (SAF-006,
    /// D-076, D-077).
    pub const MAX_RESOLUTION_NAME_BYTES: u64 = 1 << 20;
    /// Include reasons of one program that the loader copies to check a
    /// file name's casing and that diagnostics explaining why a file is in
    /// the program render (`Counter::IncludeReasonCopies`): each casing of a
    /// file's name copies and explains every reason the file has, so n
    /// casings made n diagnostics of n reasons each (SAF-006, D-076).
    pub const MAX_INCLUDE_REASON_COPIES: u64 = 1 << 16;
    /// The files of a program (`Counter::LoadedFiles`), each of which adds its text
    /// to the allowances that grow with it: a reference through a directory's
    /// link to itself names a file more at each step, without an end (I-050). Of
    /// no text they take 1.3 GB.
    pub const MAX_LOADED_FILES: u64 = 1 << 16;
    /// Units of work of the flow walk's charged loop analyses in one flow
    /// container, a function or a module: the most of a program's
    /// containers (`Counter::FlowLoopWork`, row `loop-incomplete-narrowing`,
    /// O-130). A loop whose type read the union so far of an enclosing
    /// loop still being analysed is no final answer and is not cached, so
    /// each question an enclosing analysis asks walks the loop again, and
    /// loops nested in loops whose variables are assigned from one another
    /// multiply the walks at each level (PRF-026, D-974); and an analysis
    /// makes passes until its reads saw its final union, one for each type
    /// a variable's union gains in the loop (D-975). A loop the pin would
    /// have cached may be analysed again twice, and an analysis may make
    /// two passes, uncharged; past them the analysis is charged, and every
    /// node it walks costs a unit, eight for one that may narrow (weighing
    /// one more for each 16 members of the variable's declared union), and
    /// a label one more for each antecedent; eight kept types compared, or
    /// scanned at the end, a unit; a union the walk builds four for each
    /// member it gathers (D-981); an
    /// assignment's reduction of a declared union two for each pair of
    /// members; an expression checked 32; a type made 32, and two more
    /// for each member of a union or an intersection made; a symbol made
    /// 16; a mapper made 2, and two more for each type of its list; an
    /// inference context made 16, and 8 more for each of its inferences;
    /// a signature made 16; a pair of types the relater visits, or an
    /// inference from one type to another, 4; an overload a call tries 2;
    /// a relation query, or a member added to an intersection, a unit;
    /// eight members gathered for a union, or eight sources a mapper
    /// compares, a unit; a step of the walks up to a contextual type or a
    /// const context 4; a member of a union a walk of its members visits
    /// (mapping, filtering, a property's lookup in each) 4; and a member
    /// such a walk tests (`for_each_type`, `some_type`, `every_type`,
    /// `every_contained_type`, `map_constituents`) a unit; and eight types
    /// read, by any walk, a unit (D-978 to D-983). Once the budget failed,
    /// nothing more is charged.
    /// Each container's work (that of the
    /// references whose walks did it) counts by itself, so many functions
    /// each charged a little meet no limit, and the work grows with the
    /// functions only. Charged work ran at 50 to 200 million units a second
    /// where PRF-026 measured it (D-981), so the limit ends a function's
    /// within about 3 s, holding at most about 1.3 GB where its checks make
    /// symbols; an analysis past 64 passes, or past the members of a
    /// larger declared union, spends the rest (D-975, D-977).
    pub const MAX_FLOW_LOOP_WORK: u64 = 1 << 27;
    /// Units of work of the flow walk's charged loop analyses in the whole
    /// program, priced as `MAX_FLOW_LOOP_WORK`'s
    /// (`Counter::FlowLoopProgramWork`, row `loop-incomplete-narrowing`,
    /// O-130): copies of a function near that limit each check by
    /// themselves, so without it the program's work would grow with its
    /// functions without end; about five functions near that limit meet
    /// it, so it ends a program's charged work within some seconds;
    /// programs of many functions each charged a little (1,400 six-level
    /// rotations, each spending a few hundred thousand units) spend up to
    /// about 480 million, and meet none, and from about 1,600 such
    /// functions they meet it, as 3,200 copies of a 60-state machine do
    /// (D-980, D-981, D-983). A program's charged work may hold about four times
    /// a function's memory before it.
    pub const MAX_FLOW_LOOP_PROGRAM_WORK: u64 = 1 << 29;
    /// Steps of the work on one program after its bind: its checks, the
    /// rules, the hints and the lowering (`Counter::ProgramWork`, D-2112).
    pub const MAX_PROGRAM_WORK: u64 = 6 << 27;
    /// Bytes that one check of a program and what follows it make and keep
    /// (`Counter::ProgramMemory`, D-2112).
    pub const MAX_PROGRAM_MEMORY: u64 = 3 << 29;

    /// The most steps that the work on a program of any length takes: what 1.6 MB of
    /// text, comments too, allow. The largest program measured, a file of 3 MB,
    /// takes a sixtieth.
    pub const MOST_PROGRAM_WORK: u64 = MAX_PROGRAM_WORK << 4;
    /// The most bytes that the memory of a program of any length takes: a host has
    /// so much, however long the text.
    pub const MOST_PROGRAM_MEMORY: u64 = 1 << 32;

    /// The bytes of a program's own text that its work has its allowance again
    /// for.
    pub const TEXT_OF_A_WORK_ALLOWANCE: u64 = 112 << 10;
    /// The bytes of a program's own text that its memory has its allowance
    /// again for: a host that compiles has less room for memory than for time.
    pub const TEXT_OF_A_MEMORY_ALLOWANCE: u64 = 384 << 10;
}

/// A cap on a measured size or depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bound {
    NameCount,
    ParserNesting,
    RegExpNesting,
    SourceTextBytes,
    SyntaxVisitDepth,
    DynamicImportWalk,
    BindDepth,
    CheckDepth,
    ModuleResolutionDepth,
    NestedModuleResolutions,
    ResolutionNameBytes,
}

impl Bound {
    pub const ALL: [Bound; 11] = [
        Bound::NameCount,
        Bound::ParserNesting,
        Bound::RegExpNesting,
        Bound::SourceTextBytes,
        Bound::SyntaxVisitDepth,
        Bound::DynamicImportWalk,
        Bound::BindDepth,
        Bound::CheckDepth,
        Bound::ModuleResolutionDepth,
        Bound::NestedModuleResolutions,
        Bound::ResolutionNameBytes,
    ];

    /// The constant's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Bound::NameCount => "MAX_NAMES",
            Bound::ParserNesting => "MAX_PARSER_NESTING",
            Bound::RegExpNesting => "MAX_REGEXP_NESTING",
            Bound::SourceTextBytes => "MAX_SOURCE_TEXT_BYTES",
            Bound::SyntaxVisitDepth => "MAX_SYNTAX_VISIT_DEPTH",
            Bound::DynamicImportWalk => "MAX_DYNAMIC_IMPORT_WALK",
            Bound::BindDepth => "MAX_BIND_DEPTH",
            Bound::CheckDepth => "MAX_CHECK_DEPTH",
            Bound::ModuleResolutionDepth => "MAX_MODULE_RESOLUTION_DEPTH",
            Bound::NestedModuleResolutions => "MAX_NESTED_MODULE_RESOLUTIONS",
            Bound::ResolutionNameBytes => "MAX_RESOLUTION_NAME_BYTES",
        }
    }

    /// The largest value the product admits.
    #[must_use]
    pub const fn maximum(self) -> u64 {
        match self {
            Bound::NameCount => limits::MAX_NAMES,
            Bound::ParserNesting => limits::MAX_PARSER_NESTING,
            Bound::RegExpNesting => limits::MAX_REGEXP_NESTING,
            Bound::SourceTextBytes => limits::MAX_SOURCE_TEXT_BYTES,
            Bound::SyntaxVisitDepth => limits::MAX_SYNTAX_VISIT_DEPTH,
            Bound::DynamicImportWalk => limits::MAX_DYNAMIC_IMPORT_WALK,
            Bound::BindDepth => limits::MAX_BIND_DEPTH,
            Bound::CheckDepth => limits::MAX_CHECK_DEPTH,
            Bound::ModuleResolutionDepth => limits::MAX_MODULE_RESOLUTION_DEPTH,
            Bound::NestedModuleResolutions => limits::MAX_NESTED_MODULE_RESOLUTIONS,
            Bound::ResolutionNameBytes => limits::MAX_RESOLUTION_NAME_BYTES,
        }
    }

    /// The message for this limit, the runtime's where it has the limit.
    #[must_use]
    pub fn message(self, max: u64) -> String {
        match self {
            Bound::NameCount => {
                format!("the program has more than the compiler limit of {max} distinct names")
            }
            Bound::ParserNesting => {
                format!("syntax nests deeper than the parser's limit of {max} levels")
            }
            Bound::RegExpNesting => format!(
                "regular expression nesting exceeds the compiler limit of {max} groups and classes"
            ),
            Bound::SourceTextBytes => {
                format!("source text is larger than the compiler limit of {max} bytes")
            }
            Bound::SyntaxVisitDepth => {
                format!(
                    "syntax nests deeper than the compiler's limit of {max} levels for a syntax walk"
                )
            }
            Bound::DynamicImportWalk => format!(
                "finding the dynamic imports of a file takes more than the compiler limit of {max} steps"
            ),
            Bound::BindDepth => format!(
                "syntax nests deeper than the compiler's limit of {max} levels for declaring names"
            ),
            Bound::CheckDepth => format!(
                "the type of an expression depends on a chain of more than the compiler's limit \
                 of {max} others"
            ),
            Bound::ModuleResolutionDepth => format!(
                "resolving a module nests deeper than the compiler's limit of {max} package.json \
                 targets"
            ),
            Bound::NestedModuleResolutions => format!(
                "resolving one module through package.json `imports` targets that name other \
                 specifiers starts more than the compiler limit of {max} resolutions"
            ),
            Bound::ResolutionNameBytes => format!(
                "resolving one module through package.json targets and substitutions makes \
                 names of more than the compiler limit of {max} bytes, counting 256 for each name"
            ),
        }
    }

    /// The help for this limit, the runtime's where it has the limit.
    #[must_use]
    pub fn help(self) -> Vec<String> {
        let help: &[&str] = match self {
            Bound::NameCount => &[
                "every identifier, property name, string literal type and computed type text \
                 is a name; split the program into smaller ones, or compute fewer distinct \
                 template literal and string types",
            ],
            Bound::ParserNesting => &[
                "split deeply nested expressions, types, statements or patterns into \
                 intermediate declarations; write a long `else if` or `?:` chain as a \
                 `switch` or early returns",
                "parenthesize the `<` comparisons and `<<` shifts of a long list, sequence \
                 or chain, `(a < b),` or `(F << 1) |`: each bare `<` or `<<` is tried as type \
                 arguments that hold what follows",
            ],
            Bound::RegExpNesting => &[
                "split the regular expression into several, or build it with `new RegExp` from \
                 smaller patterns",
            ],
            Bound::SourceTextBytes => &["split the source into smaller files"],
            Bound::SyntaxVisitDepth => &[
                "split long chains (`a.b.c...`, `f()()...`, `a + b + ...`, `T[][]...`) and \
                 deeply nested code into intermediate declarations",
            ],
            Bound::DynamicImportWalk => &[
                "each `import` or `require` word, also in a comment or a string, is looked up \
                 through every level of syntax around it; move such words out of deeply \
                 nested code, or split the file",
            ],
            Bound::BindDepth => &[
                "split long chains (`a.b.c...`, `f()()...`, `a[0][0]...`, `T[][]...`) and \
                 deeply nested code into intermediate declarations",
            ],
            Bound::CheckDepth => &[
                "a value whose type depends on itself asks for it without an end: annotate the \
                 variables and the results that the expression reads, and split nested code into \
                 intermediate declarations",
            ],
            Bound::ModuleResolutionDepth => &[
                "each condition, array and `imports` target of a package.json `exports` or \
                 `imports` entry that a resolution enters adds a level; an `imports` target \
                 that names another `#` specifier resolves that one too, so a cycle of them \
                 never ends: make each target a path",
            ],
            Bound::NestedModuleResolutions => &[
                "an `imports` target that names another `#` specifier resolves that one too, \
                 and an array of such targets resolves each of them; map each specifier to \
                 a path, or to fewer specifiers",
            ],
            Bound::ResolutionNameBytes => &[
                "a pattern target puts the matched part of the specifier at each of its `*`, \
                 an array of targets makes a name for each, and a target that names another \
                 specifier passes the result on; each `paths` or `typesVersions` substitution \
                 tries every substitution of the package again, and each name, even an empty \
                 one, counts 256 bytes for the files it looks up; each load of a package's \
                 directory reads its whole `typesVersions` table again; use one `*` a target, \
                 short arrays of targets and substitutions, and small `typesVersions` tables",
            ],
        };
        help.iter().map(|line| (*line).to_string()).collect()
    }
}

/// An allowance spent over the whole program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Counter {
    BindWork,
    LineWalk,
    IncludeReasonCopies,
    LoadedFiles,
    FlowLoopWork,
    FlowLoopProgramWork,
    ProgramWork,
    ProgramMemory,
}

impl Counter {
    pub const ALL: [Counter; 8] = [
        Counter::BindWork,
        Counter::LineWalk,
        Counter::IncludeReasonCopies,
        Counter::LoadedFiles,
        Counter::FlowLoopWork,
        Counter::FlowLoopProgramWork,
        Counter::ProgramWork,
        Counter::ProgramMemory,
    ];

    /// The constant's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Counter::BindWork => "MAX_BIND_WORK",
            Counter::LineWalk => "MAX_LINE_WALK",
            Counter::IncludeReasonCopies => "MAX_INCLUDE_REASON_COPIES",
            Counter::LoadedFiles => "MAX_LOADED_FILES",
            Counter::FlowLoopWork => "MAX_FLOW_LOOP_WORK",
            Counter::FlowLoopProgramWork => "MAX_FLOW_LOOP_PROGRAM_WORK",
            Counter::ProgramWork => "MAX_PROGRAM_WORK",
            Counter::ProgramMemory => "MAX_PROGRAM_MEMORY",
        }
    }

    /// The whole allowance the product grants.
    #[must_use]
    pub const fn maximum(self) -> u64 {
        match self {
            Counter::BindWork => limits::MAX_BIND_WORK,
            Counter::LineWalk => limits::MAX_LINE_WALK,
            Counter::IncludeReasonCopies => limits::MAX_INCLUDE_REASON_COPIES,
            Counter::LoadedFiles => limits::MAX_LOADED_FILES,
            Counter::FlowLoopWork => limits::MAX_FLOW_LOOP_WORK,
            Counter::FlowLoopProgramWork => limits::MAX_FLOW_LOOP_PROGRAM_WORK,
            Counter::ProgramWork => limits::MAX_PROGRAM_WORK,
            Counter::ProgramMemory => limits::MAX_PROGRAM_MEMORY,
        }
    }

    /// The bytes of the program's text ([`Budget::grow_by`]) that the
    /// allowance has the limit again for, where it grows with the text.
    const fn text_of_an_allowance(self) -> Option<u64> {
        match self {
            Counter::ProgramWork => Some(limits::TEXT_OF_A_WORK_ALLOWANCE),
            Counter::ProgramMemory => Some(limits::TEXT_OF_A_MEMORY_ALLOWANCE),
            _ => None,
        }
    }

    /// The most that the allowance grows to with the program's text.
    const fn most(self) -> u64 {
        match self {
            Counter::ProgramWork => limits::MOST_PROGRAM_WORK,
            Counter::ProgramMemory => limits::MOST_PROGRAM_MEMORY,
            _ => 0,
        }
    }

    /// The runtime's message for this limit.
    #[must_use]
    pub fn message(self, max: u64) -> String {
        match self {
            Counter::BindWork => {
                format!("declaring names takes more than the compiler limit of {max} steps")
            }
            Counter::IncludeReasonCopies => format!(
                "explaining why files are in the program copies more than the compiler limit of \
                 {max} reasons a file is included"
            ),
            Counter::LoadedFiles => {
                format!("the program loads more files than the compiler limit of {max}")
            }
            Counter::LineWalk => format!(
                "locating diagnostics reads more than the compiler limit of {max} bytes of their \
                 lines"
            ),
            Counter::FlowLoopWork => format!(
                "typing the variables of loops in one function or module takes more than the \
                 compiler limit of {max} units of work"
            ),
            Counter::FlowLoopProgramWork => format!(
                "typing the variables of loops in the whole program takes more than the compiler \
                 limit of {max} units of work"
            ),
            Counter::ProgramWork => format!(
                "checking and lowering the program takes more than the compiler limit of {max} \
                 steps"
            ),
            Counter::ProgramMemory => format!(
                "the types and the typed tree of the program take more than the compiler limit of \
                 {max} bytes"
            ),
        }
    }

    /// The runtime's help for this limit.
    #[must_use]
    pub fn help(self) -> Vec<String> {
        match self {
            Counter::BindWork => vec![
                "each link of a member, element or optional chain is tested over the rest of the \
                 chain; each branch of a long `&&`, `||` or `??` condition, each `case` of a \
                 `switch` that breaks or falls through, each assignment in a `try` block and each \
                 declaration of one name are compared with the ones before them; each \
                 conflicting declaration makes diagnostics, which count against it too"
                    .into(),
                "split long chains, conditions, `switch` statements and `try` blocks, and names \
                 declared many times, into intermediate declarations, functions or lookup tables"
                    .into(),
            ],
            Counter::IncludeReasonCopies => vec![
                "each file name that differs from another only in casing is reported with every \
                 import or reference that includes the file, so many casings of one name report \
                 each other many times"
                    .into(),
                "write each file name with one casing".into(),
            ],
            Counter::LoadedFiles => vec![
                "each file that an import or a `/// <reference path>` names is loaded, and a \
                 path through a directory's symbolic link to one around it names another file at \
                 each step: name each file by one path, without the link"
                    .into(),
            ],
            Counter::LineWalk => vec![
                "the column of each diagnostic is counted from the start of its line, so many \
                 diagnostics on one long line read that line many times"
                    .into(),
                "break long lines, or fix the errors that repeat on one".into(),
            ],
            Counter::FlowLoopWork => vec![
                "a variable read in a loop whose type depends on a variable of an enclosing loop \
                 is typed again each time the enclosing loop's type grows, so loops nested in \
                 loops that assign their variables from one another type the inner loops many \
                 times; and a loop is typed again for each type a variable's union gains in it, \
                 so a variable stepped through many states types a long loop body many times"
                    .into(),
                "assign fewer variables from one another across nested loops, move a long loop \
                 body into a function, or give the variables narrower declared types"
                    .into(),
            ],
            Counter::FlowLoopProgramWork => vec![
                "each function or module whose loops are typed again many times (loops nested in \
                 loops that assign their variables from one another, or a variable stepped \
                 through many states) counts against one budget for the whole program, so many \
                 such functions meet it together"
                    .into(),
                "assign fewer variables from one another across nested loops, move long loop \
                 bodies into functions, or give the variables narrower declared types"
                    .into(),
            ],
            Counter::ProgramWork => vec![
                "the work is counted for the whole program, and a place named here is where it ran \
                 out: what stands there, or before it, takes far more steps than its length, as a \
                 type that is built again at each of many levels or uses does, a long chain of \
                 operators, calls or classes, or very many reads of one variable in one function"
                    .into(),
                "write the types of the variables and the results here, declare repeated shapes as \
                 an `interface`, and split long chains and long functions"
                    .into(),
            ],
            Counter::ProgramMemory => vec![
                "the memory is counted for the whole program, and a place named here is where it \
                 ran out: every use of a value whose type has no name writes that type out, so a \
                 large object or union type used many times, or nested within others, takes its \
                 size at each use"
                    .into(),
                "declare large or repeated shapes as an `interface` (interface references are not \
                 copied), and use a dictionary in place of very many members"
                    .into(),
            ],
        }
    }
}

/// The maxima a [`Budget`] enforces: the product's, or lower ones for a
/// test that needs a limit to run out on a small program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    names: u64,
    parser_nesting: u64,
    regexp_nesting: u64,
    source_text_bytes: u64,
    syntax_visit_depth: u64,
    dynamic_import_walk: u64,
    bind_depth: u64,
    check_depth: u64,
    module_resolution_depth: u64,
    nested_module_resolutions: u64,
    resolution_name_bytes: u64,
    bind_work: u64,
    line_walk: u64,
    include_reason_copies: u64,
    loaded_files: u64,
    flow_loop_work: u64,
    flow_loop_program_work: u64,
    program_work: u64,
    program_memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self::PRODUCT
    }
}

impl Limits {
    /// The product's maxima.
    pub const PRODUCT: Limits = Limits {
        names: Bound::NameCount.maximum(),
        parser_nesting: Bound::ParserNesting.maximum(),
        regexp_nesting: Bound::RegExpNesting.maximum(),
        source_text_bytes: Bound::SourceTextBytes.maximum(),
        syntax_visit_depth: Bound::SyntaxVisitDepth.maximum(),
        dynamic_import_walk: Bound::DynamicImportWalk.maximum(),
        bind_depth: Bound::BindDepth.maximum(),
        check_depth: Bound::CheckDepth.maximum(),
        module_resolution_depth: Bound::ModuleResolutionDepth.maximum(),
        nested_module_resolutions: Bound::NestedModuleResolutions.maximum(),
        resolution_name_bytes: Bound::ResolutionNameBytes.maximum(),
        bind_work: Counter::BindWork.maximum(),
        line_walk: Counter::LineWalk.maximum(),
        include_reason_copies: Counter::IncludeReasonCopies.maximum(),
        loaded_files: Counter::LoadedFiles.maximum(),
        flow_loop_work: Counter::FlowLoopWork.maximum(),
        flow_loop_program_work: Counter::FlowLoopProgramWork.maximum(),
        program_work: Counter::ProgramWork.maximum(),
        program_memory: Counter::ProgramMemory.maximum(),
    };

    /// These limits with `bound` at most `max`. A limit is only ever
    /// lowered, so code may rely on the product's maximum as a hard bound.
    #[must_use]
    pub fn with_bound(mut self, bound: Bound, max: u64) -> Self {
        let slot = self.bound_mut(bound);
        *slot = (*slot).min(max);
        self
    }

    /// These limits with `counter` at most `max`.
    #[must_use]
    pub fn with_counter(mut self, counter: Counter, max: u64) -> Self {
        let slot = self.counter_mut(counter);
        *slot = (*slot).min(max);
        self
    }

    #[must_use]
    pub const fn bound(&self, bound: Bound) -> u64 {
        match bound {
            Bound::NameCount => self.names,
            Bound::ParserNesting => self.parser_nesting,
            Bound::RegExpNesting => self.regexp_nesting,
            Bound::SourceTextBytes => self.source_text_bytes,
            Bound::SyntaxVisitDepth => self.syntax_visit_depth,
            Bound::DynamicImportWalk => self.dynamic_import_walk,
            Bound::BindDepth => self.bind_depth,
            Bound::CheckDepth => self.check_depth,
            Bound::ModuleResolutionDepth => self.module_resolution_depth,
            Bound::NestedModuleResolutions => self.nested_module_resolutions,
            Bound::ResolutionNameBytes => self.resolution_name_bytes,
        }
    }

    #[must_use]
    pub const fn counter(&self, counter: Counter) -> u64 {
        match counter {
            Counter::BindWork => self.bind_work,
            Counter::LineWalk => self.line_walk,
            Counter::IncludeReasonCopies => self.include_reason_copies,
            Counter::LoadedFiles => self.loaded_files,
            Counter::FlowLoopWork => self.flow_loop_work,
            Counter::FlowLoopProgramWork => self.flow_loop_program_work,
            Counter::ProgramWork => self.program_work,
            Counter::ProgramMemory => self.program_memory,
        }
    }

    const fn bound_mut(&mut self, bound: Bound) -> &mut u64 {
        match bound {
            Bound::NameCount => &mut self.names,
            Bound::ParserNesting => &mut self.parser_nesting,
            Bound::RegExpNesting => &mut self.regexp_nesting,
            Bound::SourceTextBytes => &mut self.source_text_bytes,
            Bound::SyntaxVisitDepth => &mut self.syntax_visit_depth,
            Bound::DynamicImportWalk => &mut self.dynamic_import_walk,
            Bound::BindDepth => &mut self.bind_depth,
            Bound::CheckDepth => &mut self.check_depth,
            Bound::ModuleResolutionDepth => &mut self.module_resolution_depth,
            Bound::NestedModuleResolutions => &mut self.nested_module_resolutions,
            Bound::ResolutionNameBytes => &mut self.resolution_name_bytes,
        }
    }

    const fn counter_mut(&mut self, counter: Counter) -> &mut u64 {
        match counter {
            Counter::BindWork => &mut self.bind_work,
            Counter::LineWalk => &mut self.line_walk,
            Counter::IncludeReasonCopies => &mut self.include_reason_copies,
            Counter::LoadedFiles => &mut self.loaded_files,
            Counter::FlowLoopWork => &mut self.flow_loop_work,
            Counter::FlowLoopProgramWork => &mut self.flow_loop_program_work,
            Counter::ProgramWork => &mut self.program_work,
            Counter::ProgramMemory => &mut self.program_memory,
        }
    }
}

/// What each counter of a budget had spent at one time
/// ([`Budget::spent_so_far`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spent([u64; Counter::ALL.len()]);

/// The limit state of one program: what each counter has spent, and the
/// first failure, which latches.
#[derive(Debug, Default)]
pub struct Budget {
    limits: Limits,
    bind_work_spent: Cell<u64>,
    line_walk_spent: Cell<u64>,
    include_reason_copies_spent: Cell<u64>,
    loaded_files_spent: Cell<u64>,
    flow_loop_work_spent: Cell<u64>,
    flow_loop_program_work_spent: Cell<u64>,
    program_work_spent: Cell<u64>,
    program_memory_spent: Cell<u64>,
    /// The bytes of the program's own text ([`Budget::grow_by`]).
    text: Cell<u64>,
    failure: OnceCell<Fatal>,
    /// Where the first located check met a latched limit of the binder's
    /// work (`Counter::BindWork`), which a charge latches with no span: the
    /// next node the bind enters checks its depth there, so it is where the
    /// bind stopped (I-027, DIA-001). Another limit of no span keeps none:
    /// what checks next need not be where its work ran out.
    late_span: OnceCell<Span>,
    /// Whether work whose failure is none of the program's runs
    /// ([`Budget::try_out`]).
    trying: Cell<bool>,
    /// The first failure of such work.
    trial_failure: OnceCell<Fatal>,
}

impl Budget {
    /// A budget with the product's limits.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A budget with `limits`.
    #[must_use]
    pub fn with_limits(limits: Limits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    /// Admits `value` if it is at most `bound`'s maximum. `value` counts the
    /// level or item about to be added, so a measure at the maximum passes
    /// and one more fails.
    ///
    /// # Errors
    ///
    /// The latched failure, or the bound's limit, which latches.
    pub fn check(&self, bound: Bound, value: u64) -> Result<(), Fatal> {
        self.checkpoint()?;
        let max = self.limits.bound(bound);
        if value > max {
            return Err(self.latch(LimitExceeded::new(LimitReason::Bound { bound, max }).into()));
        }
        Ok(())
    }

    /// [`Budget::check`], with the limit, if it latches, located at the
    /// `span` that `locate` gives: the place in the source where the
    /// measure passed the bound.
    ///
    /// # Errors
    ///
    /// The latched failure, or the bound's limit, which latches.
    pub fn check_at(
        &self,
        bound: Bound,
        value: u64,
        locate: impl FnOnce() -> Span,
    ) -> Result<(), Fatal> {
        if let Some(failure) = self.failure() {
            // The binder's work limit is located at the first place that
            // checks after it: the next node the bind enters.
            if let Fatal::Limit(limit) = failure
                && limit.span().is_none()
                && matches!(
                    limit.reason(),
                    LimitReason::Counter {
                        counter: Counter::BindWork,
                        ..
                    }
                )
            {
                let _ = self.late_span.get_or_init(locate);
            }
            return self.checkpoint();
        }
        let max = self.limits.bound(bound);
        if value > max {
            let limit = LimitExceeded::new(LimitReason::Bound { bound, max }).with_span(locate());
            return Err(self.latch(limit.into()));
        }
        Ok(())
    }

    /// Spends `units` of `counter`'s allowance. Spending exactly the whole
    /// allowance succeeds; a charge that would pass it spends nothing and
    /// fails.
    ///
    /// # Errors
    ///
    /// The latched failure, or the counter's limit, which latches.
    pub fn charge(&self, counter: Counter, units: u64) -> Result<(), Fatal> {
        self.checkpoint()?;
        self.spend(counter, units)
            .map_err(|limit| self.latch(limit.into()))
    }

    /// Latches `error` unless a failure is latched already, and gives the
    /// latched failure: for code that meets a broken invariant and cannot
    /// return it.
    pub fn fail(&self, error: InternalError) -> Fatal {
        self.latch(Fatal::Internal(error))
    }

    #[must_use]
    pub fn spent(&self, counter: Counter) -> u64 {
        self.spent_cell(counter).get()
    }

    /// What is left of `counter`'s allowance: for a walk that must stop once
    /// it has spent it, before it can charge.
    #[must_use]
    pub fn remaining(&self, counter: Counter) -> u64 {
        self.allowance(counter).saturating_sub(self.spent(counter))
    }

    /// Lets the allowances that grow with the program's text
    /// ([`Counter::text_of_an_allowance`]) grow by `bytes` of it: one of the
    /// caller's files, as its parse starts.
    pub fn grow_by(&self, bytes: usize) {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.text.set(self.text.get().saturating_add(bytes));
    }

    /// The allowance of `counter`: its limit, and where it grows with the
    /// program's text, its share of that as well.
    fn allowance(&self, counter: Counter) -> u64 {
        let limit = self.limits.counter(counter);
        let Some(text) = counter.text_of_an_allowance() else {
            return limit;
        };
        let share = u128::from(limit)
            .saturating_mul(u128::from(self.text.get()))
            .checked_div(u128::from(text))
            .unwrap_or(0);
        limit
            .saturating_add(u64::try_from(share).unwrap_or(u64::MAX))
            .min(counter.most().max(limit))
    }

    /// The first failure, if any, as it was latched: the binder's work
    /// limit without the location a later located check gave it, which
    /// [`Self::checkpoint`] adds.
    #[must_use]
    pub fn failure(&self) -> Option<&Fatal> {
        self.failure_cell().get()
    }

    /// Runs `work`, which answers a question about a program whose result is
    /// known (a hint's), on allowances of its own: its counters start at
    /// zero, those of the program are as they were after it, and a failure
    /// it meets is none of the program's. `None` where it failed, where the
    /// program has failed, and within other such work. A program has one
    /// such failure at most: after it no other work is tried.
    pub fn try_out<R>(&self, work: impl FnOnce() -> R) -> Option<R> {
        if self.trying.get() || self.failure.get().is_some() || self.trial_failure.get().is_some() {
            return None;
        }
        let spent = Counter::ALL.map(|counter| self.spent_cell(counter).replace(0));
        self.trying.set(true);
        let result = work();
        self.trying.set(false);
        for (counter, spent) in Counter::ALL.into_iter().zip(spent) {
            self.spent_cell(counter).set(spent);
        }
        self.trial_failure.get().is_none().then_some(result)
    }

    /// What the counters have spent, for [`Self::return_to`].
    #[must_use]
    pub fn spent_so_far(&self) -> Spent {
        Spent(Counter::ALL.map(|counter| self.spent(counter)))
    }

    /// Gives back what the counters spent since `spent`: a program checked
    /// again has, for each check, the allowances of its first. A failure
    /// stays latched.
    pub fn return_to(&self, spent: &Spent) {
        for (counter, spent) in Counter::ALL.into_iter().zip(spent.0) {
            self.spent_cell(counter).set(spent);
        }
    }

    /// Where the failure of the work that runs latches.
    const fn failure_cell(&self) -> &OnceCell<Fatal> {
        if self.trying.get() {
            &self.trial_failure
        } else {
            &self.failure
        }
    }

    /// Fails with the first failure, if any: the binder's work limit is
    /// located where a located check met it after (`check_at`), once one
    /// did.
    ///
    /// # Errors
    ///
    /// The latched failure.
    pub fn checkpoint(&self) -> Result<(), Fatal> {
        match self.failure() {
            Some(failure) => Err(match (failure, self.late_span.get()) {
                (Fatal::Limit(limit), Some(span)) => Fatal::Limit(limit.with_span(*span)),
                _ => failure.clone(),
            }),
            None => Ok(()),
        }
    }

    /// [`Budget::charge`], with the limit, if it latches, located at the
    /// `span` that `locate` gives: the place in the source whose work
    /// spent the rest of the allowance.
    ///
    /// # Errors
    ///
    /// The latched failure, or the counter's limit, which latches.
    pub fn charge_at(
        &self,
        counter: Counter,
        units: u64,
        locate: impl FnOnce() -> Span,
    ) -> Result<(), Fatal> {
        self.checkpoint()?;
        self.spend(counter, units)
            .map_err(|limit| self.latch(limit.with_span(locate()).into()))
    }

    /// Spends `units` of `counter`'s allowance, or nothing and gives the
    /// counter's limit where they would pass it.
    fn spend(&self, counter: Counter, units: u64) -> Result<(), LimitExceeded> {
        let max = self.allowance(counter);
        let spent = self.spent_cell(counter);
        let total = spent
            .get()
            .checked_add(units)
            .filter(|total| *total <= max)
            .ok_or_else(|| LimitExceeded::new(LimitReason::Counter { counter, max }))?;
        spent.set(total);
        Ok(())
    }

    const fn spent_cell(&self, counter: Counter) -> &Cell<u64> {
        match counter {
            Counter::BindWork => &self.bind_work_spent,
            Counter::LineWalk => &self.line_walk_spent,
            Counter::IncludeReasonCopies => &self.include_reason_copies_spent,
            Counter::LoadedFiles => &self.loaded_files_spent,
            Counter::FlowLoopWork => &self.flow_loop_work_spent,
            Counter::FlowLoopProgramWork => &self.flow_loop_program_work_spent,
            Counter::ProgramWork => &self.program_work_spent,
            Counter::ProgramMemory => &self.program_memory_spent,
        }
    }

    /// Keeps `failure` unless one is kept already, and gives the kept one.
    fn latch(&self, failure: Fatal) -> Fatal {
        self.failure_cell().get_or_init(|| failure).clone()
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
    use crate::failure::{CompilerFailure, CompilerStage};

    fn bound_limit(bound: Bound, max: u64) -> Fatal {
        LimitExceeded::new(LimitReason::Bound { bound, max }).into()
    }

    // Work that is tried out has allowances and a failure of its own.
    #[test]
    fn work_tried_out_leaves_the_program_s_state_as_it_was() {
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::BindWork, 10));
        assert_eq!(budget.charge(Counter::BindWork, 8), Ok(()));
        let tried = budget.try_out(|| {
            assert_eq!(budget.try_out(|| 1), None);
            (
                budget.charge(Counter::BindWork, 9),
                budget.spent(Counter::BindWork),
            )
        });
        assert_eq!(tried, Some((Ok(()), 9)));
        assert_eq!(budget.spent(Counter::BindWork), 8);
        let failed = budget.try_out(|| {
            assert!(budget.charge(Counter::BindWork, 11).is_err());
            assert!(budget.failure().is_some());
            assert!(budget.checkpoint().is_err());
        });
        assert_eq!(failed, None);
        assert_eq!(budget.failure(), None);
        assert_eq!(budget.checkpoint(), Ok(()));
        assert_eq!(budget.spent(Counter::BindWork), 8);
        assert_eq!(budget.charge(Counter::BindWork, 2), Ok(()));
        assert_eq!(budget.try_out(|| 1), None);
        // Nor is any tried once the program failed.
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::BindWork, 10));
        assert!(budget.charge(Counter::BindWork, 11).is_err());
        assert_eq!(budget.try_out(|| 1), None);
        assert!(budget.failure().is_some());
    }

    // What was spent since is given back; a failure is not.
    #[test]
    fn a_budget_returns_to_what_it_had_spent() {
        let limits = Limits::PRODUCT
            .with_counter(Counter::BindWork, 10)
            .with_counter(Counter::LineWalk, 10);
        let budget = Budget::with_limits(limits);
        assert_eq!(budget.charge(Counter::BindWork, 3), Ok(()));
        let before = budget.spent_so_far();
        assert_eq!(budget.charge(Counter::BindWork, 7), Ok(()));
        assert_eq!(budget.charge(Counter::LineWalk, 2), Ok(()));
        budget.return_to(&before);
        assert_eq!(budget.spent(Counter::BindWork), 3);
        assert_eq!(budget.spent(Counter::LineWalk), 0);
        assert_eq!(budget.charge(Counter::BindWork, 7), Ok(()));
        assert!(budget.charge(Counter::BindWork, 1).is_err());
        budget.return_to(&before);
        assert!(budget.failure().is_some());
    }

    // A measure at the maximum passes, and one more fails.
    #[test]
    fn a_bound_admits_its_maximum() {
        let budget = Budget::with_limits(Limits::PRODUCT.with_bound(Bound::CheckDepth, 4));
        assert_eq!(budget.check(Bound::CheckDepth, 4), Ok(()));
        assert_eq!(budget.failure(), None);
        assert_eq!(
            budget.check(Bound::CheckDepth, 5),
            Err(bound_limit(Bound::CheckDepth, 4))
        );
    }

    // A charge to the whole allowance passes; one that would pass it spends
    // nothing and fails.
    #[test]
    fn a_counter_spends_up_to_its_allowance() {
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::BindWork, 10));
        assert_eq!(budget.charge(Counter::BindWork, 7), Ok(()));
        assert_eq!(budget.remaining(Counter::BindWork), 3);
        assert_eq!(budget.charge(Counter::BindWork, 3), Ok(()));
        assert_eq!(budget.spent(Counter::BindWork), 10);
        assert_eq!(budget.remaining(Counter::BindWork), 0);
        let limit: Fatal = LimitExceeded::new(LimitReason::Counter {
            counter: Counter::BindWork,
            max: 10,
        })
        .into();
        assert_eq!(budget.charge(Counter::BindWork, 1), Err(limit));
        assert_eq!(budget.spent(Counter::BindWork), 10);
        // An overflowing charge fails too.
        let budget = Budget::new();
        assert!(budget.charge(Counter::BindWork, u64::MAX).is_err());
        assert_eq!(budget.spent(Counter::BindWork), 0);
    }

    // The program's work and memory have their limit again for each so many
    // bytes of its text, a part of them for a part.
    #[test]
    fn an_allowance_grows_with_the_programs_text() {
        for (counter, text) in [
            (Counter::ProgramWork, limits::TEXT_OF_A_WORK_ALLOWANCE),
            (Counter::ProgramMemory, limits::TEXT_OF_A_MEMORY_ALLOWANCE),
        ] {
            let budget = Budget::with_limits(Limits::PRODUCT.with_counter(counter, 100));
            let text = usize::try_from(text).unwrap();
            assert_eq!(budget.remaining(counter), 100);
            budget.grow_by(text / 4);
            assert_eq!(budget.remaining(counter), 125);
            budget.grow_by(text - text / 4);
            assert_eq!(budget.charge(counter, 200), Ok(()));
            let limit = LimitExceeded::new(LimitReason::Counter { counter, max: 200 });
            assert_eq!(budget.charge(counter, 1), Err(limit.into()));
        }
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::LineWalk, 100));
        budget.grow_by(usize::MAX);
        assert_eq!(budget.remaining(Counter::LineWalk), 100);
        // However long its text, a program has the most that one may take.
        let budget = Budget::with_limits(Limits::PRODUCT);
        for length in [1_usize << 26, usize::MAX] {
            budget.grow_by(length);
            for (counter, most) in [
                (Counter::ProgramWork, limits::MOST_PROGRAM_WORK),
                (Counter::ProgramMemory, limits::MOST_PROGRAM_MEMORY),
            ] {
                assert_eq!(budget.remaining(counter), most);
            }
        }
    }

    // A located charge spends as `charge` does; one that would pass the
    // allowance spends nothing and latches the limit at the place `locate`
    // gives, which is asked only then; after a failure it fails with that
    // one.
    #[test]
    fn a_located_charge_is_located_where_it_latches() {
        use crate::failure::FileId;
        let at = |start| Span::new(FileId(0), start, start + 1).unwrap();
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::FlowLoopWork, 10));
        assert_eq!(
            budget.charge_at(Counter::FlowLoopWork, 10, || panic!("not asked")),
            Ok(())
        );
        let Err(Fatal::Limit(limit)) = budget.charge_at(Counter::FlowLoopWork, 1, || at(4)) else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), Some(at(4)));
        assert_eq!(budget.spent(Counter::FlowLoopWork), 10);
        let Err(Fatal::Limit(later)) = budget.charge_at(Counter::FlowLoopWork, 0, || at(8)) else {
            panic!("the latched limit");
        };
        assert_eq!(later.span(), Some(at(4)));
    }

    // The first failure latches: later checks and charges that would pass
    // fail with it, and a later failure does not replace it.
    #[test]
    fn the_first_failure_latches() {
        let budget = Budget::with_limits(Limits::PRODUCT.with_bound(Bound::NameCount, 2));
        let first = budget.check(Bound::NameCount, 3).unwrap_err();
        assert_eq!(first, bound_limit(Bound::NameCount, 2));
        assert_eq!(budget.check(Bound::NameCount, 1), Err(first.clone()));
        assert_eq!(budget.check(Bound::CheckDepth, 0), Err(first.clone()));
        assert_eq!(budget.charge(Counter::BindWork, 0), Err(first.clone()));
        assert_eq!(budget.fail(InternalError::new("later")), first);
        assert_eq!(budget.checkpoint(), Err(first.clone()));
        assert_eq!(budget.failure(), Some(&first));
    }

    // An internal error latches like a limit, and stops later work.
    #[test]
    fn an_internal_error_latches() {
        let budget = Budget::new();
        assert_eq!(budget.checkpoint(), Ok(()));
        let error = InternalError::new("unknown name id 7");
        assert_eq!(budget.fail(error.clone()), Fatal::Internal(error.clone()));
        assert_eq!(
            budget.check(Bound::NameCount, 0),
            Err(Fatal::Internal(error))
        );
        let failure = budget
            .checkpoint()
            .unwrap_err()
            .into_compiler_failure(CompilerStage::Infer);
        assert_eq!(
            failure,
            CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "unknown name id 7".to_string(),
            }
        );
    }

    // Limits are only lowered, and the product's are the constants.
    #[test]
    fn limits_are_only_lowered() {
        let limits = Limits::PRODUCT
            .with_bound(Bound::NameCount, u64::MAX)
            .with_counter(Counter::BindWork, u64::MAX);
        assert_eq!(limits, Limits::PRODUCT);
        for bound in Bound::ALL {
            assert_eq!(
                Limits::PRODUCT.bound(bound),
                bound.maximum(),
                "{}",
                bound.name()
            );
            assert!(!bound.help().is_empty());
            assert!(bound.message(1).contains('1'));
        }
        for counter in Counter::ALL {
            assert_eq!(Limits::PRODUCT.counter(counter), counter.maximum());
            assert!(!counter.help().is_empty());
        }
        assert_eq!(
            Limits::PRODUCT
                .with_bound(Bound::BindDepth, 3)
                .bound(Bound::BindDepth),
            3
        );
    }

    // The binder's work limit latches with no span: the first located check
    // after it locates it, once (I-027); a limit located when it latched,
    // another limit of no span, or an internal error, keeps its own (or
    // none).
    #[test]
    fn a_limit_latched_without_a_span_is_located_by_the_next_located_check() {
        use crate::failure::FileId;
        let at = |start| Span::new(FileId(0), start, start + 1).unwrap();
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::BindWork, 1));
        assert!(budget.charge(Counter::BindWork, 2).is_err());
        let Err(Fatal::Limit(limit)) = budget.checkpoint() else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), None);
        let Err(Fatal::Limit(limit)) = budget.check_at(Bound::BindDepth, 1, || at(7)) else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), Some(at(7)));
        // The first place wins; a later check does not move it.
        let _ = budget.check_at(Bound::BindDepth, 1, || at(9));
        let Err(Fatal::Limit(limit)) = budget.checkpoint() else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), Some(at(7)));

        // A bound's limit is located where it latched.
        let budget = Budget::with_limits(Limits::PRODUCT.with_bound(Bound::BindDepth, 1));
        let _ = budget.check_at(Bound::BindDepth, 2, || at(3));
        let _ = budget.check_at(Bound::BindDepth, 1, || at(5));
        let Err(Fatal::Limit(limit)) = budget.checkpoint() else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), Some(at(3)));

        // Another counter's limit, or a bound's latched with no span
        // (`check`), is not located by a later check.
        let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::LineWalk, 1));
        assert!(budget.charge(Counter::LineWalk, 2).is_err());
        let _ = budget.check_at(Bound::BindDepth, 1, || at(5));
        let Err(Fatal::Limit(limit)) = budget.checkpoint() else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), None);
        let budget = Budget::with_limits(Limits::PRODUCT.with_bound(Bound::NameCount, 1));
        assert!(budget.check(Bound::NameCount, 2).is_err());
        let _ = budget.check_at(Bound::BindDepth, 1, || at(5));
        let Err(Fatal::Limit(limit)) = budget.checkpoint() else {
            panic!("a limit");
        };
        assert_eq!(limit.span(), None);

        // An internal error is not located by a later check.
        let budget = Budget::new();
        let _ = budget.fail(InternalError::new("broken"));
        let _ = budget.check_at(Bound::BindDepth, 1, || at(5));
        let Err(Fatal::Internal(internal)) = budget.checkpoint() else {
            panic!("an internal error");
        };
        assert_eq!(
            internal.into_compiler_failure(crate::failure::CompilerStage::Infer),
            crate::failure::CompilerFailure::Internal {
                stage: crate::failure::CompilerStage::Infer,
                span: None,
                message: "broken".to_string(),
            }
        );
    }
}
