//! The pin's form of a program's diagnostics, for the command line's `--pin`
//! output (D-823): TypeScript's as its `--pretty false` lines
//! (`path(line,col): error TS<n>: message`, the message's chain below it, two
//! spaces a level: Go `diagnosticwriter.WriteFormatDiagnostic`), in their order,
//! then each STC diagnostic as `path(line,col): error STC<n>: message` with a
//! `  help:` line per line of each help, by file name, as the pin sorts its
//! diagnostics, then by position (the order before DIA-001).

use std::fmt::Write as _;

use submilli_front_end::{FileId, Severity};

use super::{Code, Diagnostic, Positions, SourceTable};

/// `diagnostics` in the pin's form: TypeScript's in their order, then the STC
/// ones ordered by `file_name` (the program's name of a file, which the pin
/// sorts by, not the path the output shows) and then by position. One line map
/// per file, so the output is linear in the files and the diagnostics.
#[must_use]
pub fn render<'n>(
    diagnostics: &[Diagnostic],
    sources: &SourceTable<'_>,
    file_name: impl Fn(FileId) -> Option<&'n str>,
) -> String {
    let (typescripts, own): (Vec<&Diagnostic>, Vec<&Diagnostic>) = diagnostics
        .iter()
        .partition(|diagnostic| matches!(diagnostic.code, Code::Ts(_)));
    let mut stc: Vec<(Option<&'n str>, &Diagnostic)> = own
        .into_iter()
        .map(|diagnostic| (file_name(diagnostic.span.file), diagnostic))
        .collect();
    // Stable: diagnostics at one place keep their order.
    stc.sort_by_key(|(name, diagnostic)| (*name, diagnostic.span.start));
    let mut positions = Positions::new(sources);
    let mut out = String::new();
    for diagnostic in typescripts {
        write_line(&mut out, &mut positions, diagnostic);
        for chained in &diagnostic.chain {
            out.extend(std::iter::repeat_n(' ', chained.depth.saturating_mul(2)));
            let _ = writeln!(out, "{}", chained.message);
        }
    }
    for (_, diagnostic) in stc {
        write_line(&mut out, &mut positions, diagnostic);
        for help in &diagnostic.help {
            for line in help.text().lines() {
                let _ = writeln!(out, "  help: {line}");
            }
        }
    }
    out
}

/// Writes the first line of `diagnostic`: its place, where it has one, its
/// severity, its code and its message.
fn write_line(out: &mut String, positions: &mut Positions<'_, '_>, diagnostic: &Diagnostic) {
    let span = diagnostic.span;
    if let (Some((path, _)), Some((start, _))) =
        (positions.table().get(span.file), positions.of(span))
    {
        let _ = write!(out, "{path}({},{}): ", start.line, start.column);
    }
    // (The name TypeScript gives the category of its own message: `message
    // TS1450`, which no severity of ours tells from a warning.)
    let named = diagnostic
        .code
        .ts()
        .and_then(|code| u32::try_from(code).ok())
        .and_then(submilli_tsc_core::diagnostics::message_by_code);
    let severity = match (diagnostic.severity, named) {
        (Severity::Error, _) => "error",
        (Severity::Warning, Some(message)) => message.category().name(),
        (Severity::Warning, None) => "warning",
    };
    let _ = writeln!(
        out,
        "{severity} {}: {}",
        diagnostic.code, diagnostic.message
    );
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::arithmetic_side_effects)]
mod tests {
    use submilli_front_end::{FileId, Span};

    use super::render;
    use crate::diagnostic::{Chained, Code, Diagnostic, SourceTable, Stc};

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
            render(&diagnostics, &sources, name),
            "a.ts(1,1): error STC0027: first of a\n  help: one\n  help: two\n\
             a.ts(1,1): error STC0028: first of a, later\n\
             a.ts(2,1): error STC0027: second of a\n\
             b.ts(1,1): error STC0027: of b\n\
             ../z.ts(1,1): error STC0027: of z\n"
        );
    }

    #[test]
    fn typescripts_diagnostics_come_first_in_their_order_with_their_chains() {
        let mut sources = SourceTable::new();
        sources.add(FileId(0), "b.ts", "x;\ny;\n");
        let chained = |depth, message: &str| Chained {
            depth,
            message: message.to_string(),
        };
        let typescripts = |start, message: &str| Diagnostic {
            code: Code::Ts(2322),
            ..Diagnostic::stc(Stc::CheckerOnlyName, at(0, start), message)
        };
        let mut later = typescripts(3, "later");
        later.chain = vec![chained(1, "why"), chained(2, "further")];
        let mut warning = Diagnostic::stc(Stc::SuppressionDirective, at(0, 0), "a directive");
        warning.severity = submilli_front_end::Severity::Warning;
        assert_eq!(
            render(&[warning, later, typescripts(0, "first")], &sources, name),
            "b.ts(2,1): error TS2322: later\n  why\n    further\n\
             b.ts(1,1): error TS2322: first\n\
             b.ts(1,1): warning STC0022: a directive\n"
        );
    }

    #[test]
    fn a_message_of_typescripts_is_named_by_its_category() {
        let mut sources = SourceTable::new();
        sources.add(FileId(0), "b.ts", "x;\n");
        let message = Diagnostic {
            code: Code::Ts(1450),
            severity: submilli_front_end::Severity::Warning,
            ..Diagnostic::stc(Stc::CheckerOnlyName, at(0, 0), "a message")
        };
        assert_eq!(
            render(&[message], &sources, name),
            "b.ts(1,1): message TS1450: a message\n"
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
            render(&diagnostics, &SourceTable::new(), name),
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
        let out = render(&diagnostics, &sources, name);
        assert!(out.ends_with("g.ts(200000,1): error STC0027: nope\n"));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }
}
