//! The pin's form of Submilli's own diagnostics, for the command line's
//! `--pin` output (D-823): after the pin's `--pretty false` lines, each STC
//! diagnostic as `path(line,col): error STC<n>: message` with a `  help:`
//! line per line of each help, by file name, as the pin sorts its
//! diagnostics, then by position (the order before DIA-001).

use std::fmt::Write as _;

use submilli_front_end::FileId;

use super::{Code, Diagnostic, Positions, SourceTable};

/// The STC diagnostics of `diagnostics` in the pin's form, ordered by
/// `file_name` (the program's name of a file, which the pin sorts by, not
/// the path the output shows) and then by position. One line map per file,
/// so the output is linear in the files and the diagnostics.
#[must_use]
pub fn render_stc<'n>(
    diagnostics: &[Diagnostic],
    sources: &SourceTable<'_>,
    file_name: impl Fn(FileId) -> Option<&'n str>,
) -> String {
    let mut stc: Vec<(Option<&'n str>, &Diagnostic)> = diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic.code, Code::Stc(_)))
        .map(|diagnostic| (file_name(diagnostic.span.file), diagnostic))
        .collect();
    // Stable: diagnostics at one place keep their order.
    stc.sort_by_key(|(name, diagnostic)| (*name, diagnostic.span.start));
    let stc = stc.into_iter().map(|(_, diagnostic)| diagnostic);
    let mut positions = Positions::new(sources);
    let mut out = String::new();
    for diagnostic in stc {
        if let (Some((path, _)), Some((start, _))) = (
            sources.get(diagnostic.span.file),
            positions.of(diagnostic.span),
        ) {
            let _ = write!(out, "{path}({},{}): ", start.line, start.column);
        }
        let _ = writeln!(out, "error {}: {}", diagnostic.code, diagnostic.message);
        for help in &diagnostic.help {
            for line in help.text().lines() {
                let _ = writeln!(out, "  help: {line}");
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::arithmetic_side_effects)]
mod tests {
    use submilli_front_end::{FileId, Span};

    use super::render_stc;
    use crate::diagnostic::{Diagnostic, SourceTable, Stc};

    fn at(file: u32, start: u32) -> Span {
        Span::new(FileId(file), start, start + 1).expect("a span")
    }

    /// The program's names of the files: the paths shown but `../z.ts`,
    /// named `/p/z.ts`, after `/p/sub/a.ts`.
    fn name(file: FileId) -> Option<&'static str> {
        match file.0 {
            0 => Some("/p/sub/b.ts"),
            1 => Some("/p/sub/a.ts"),
            2 => Some("/p/z.ts"),
            _ => None,
        }
    }

    #[test]
    fn stc_diagnostics_are_sorted_by_file_name_then_position() {
        let a = "globalThis;\nSymbol(1);\n";
        let b = "x;\n";
        let mut sources = SourceTable::new();
        sources.add(FileId(0), "b.ts", b);
        sources.add(FileId(1), "a.ts", a);
        sources.add(FileId(2), "../z.ts", b);
        let diagnostics = vec![
            Diagnostic::stc(Stc::CheckerOnlyName, at(2, 0), "of z"),
            Diagnostic::stc(Stc::CheckerOnlyName, at(1, 12), "second of a"),
            Diagnostic::stc(Stc::CheckerOnlyName, at(0, 0), "of b"),
            Diagnostic::stc(Stc::CheckerOnlyName, at(1, 0), "first of a").with_note("one\ntwo"),
            Diagnostic::stc(Stc::TypeOnlyPackageImport, at(1, 0), "first of a, later"),
        ];
        assert_eq!(
            render_stc(&diagnostics, &sources, name),
            "a.ts(1,1): error STC0027: first of a\n  help: one\n  help: two\n\
             a.ts(1,1): error STC0028: first of a, later\n\
             a.ts(2,1): error STC0027: second of a\n\
             b.ts(1,1): error STC0027: of b\n\
             ../z.ts(1,1): error STC0027: of z\n"
        );
    }

    #[test]
    fn a_diagnostic_of_no_file_has_no_location() {
        let diagnostics = vec![Diagnostic::stc(
            Stc::CompilerLimit,
            Span::at(FileId::COMPILER),
            "too many",
        )];
        assert_eq!(
            render_stc(&diagnostics, &SourceTable::new(), name),
            "error STC0002: too many\n"
        );
    }

    #[test]
    fn many_diagnostics_of_one_long_file_render_in_linear_time() {
        let text = "globalThis;\n".repeat(200_000);
        let mut sources = SourceTable::new();
        sources.add(FileId(0), "g.ts", &text);
        let diagnostics: Vec<Diagnostic> = (0..200_000u32)
            .map(|line| Diagnostic::stc(Stc::CheckerOnlyName, at(0, line * 12), "nope"))
            .collect();
        let started = std::time::Instant::now();
        let out = render_stc(&diagnostics, &sources, name);
        assert!(out.ends_with("g.ts(200000,1): error STC0027: nope\n"));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }
}
