//! The comparison of a case's two checks: the diagnostics `submilli` mode
//! reports and those `pin` mode reports of the same program, as multisets
//! of their code, file, span and severity, and of the message (with its
//! chain; both sides print types in full). A pin diagnostic `submilli` mode
//! lacks is `Missing`, one it adds is `Extra`, and one both report whose
//! message differs is `Message`; each names the line of the case it is on
//! (0 for a diagnostic of no line of the case) and, for an extra diagnostic
//! of a Submilli rule, the rule's row.
//!
//! What it does not own: what explains a difference (`documents`), and the
//! runner.

use std::collections::BTreeMap;

use submilli_front_end::{FileId, Severity, Span};
use submilli_tsc::diagnostic::Code;

/// The case's file id (`submilli_tsc::oracle`'s script).
const CASE_FILE: FileId = FileId(0);

/// Which side a difference is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// A `pin` diagnostic `submilli` mode does not report.
    Missing,
    /// A `submilli` diagnostic `pin` mode does not report.
    Extra,
    /// A diagnostic both report, at one code, span and severity, whose
    /// message differs: `submilli` mode types the program otherwise.
    Message,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Missing => "missing",
            Side::Extra => "extra",
            Side::Message => "message",
        }
    }

    pub fn parse(text: &str) -> Option<Side> {
        match text {
            "missing" => Some(Side::Missing),
            "extra" => Some(Side::Extra),
            "message" => Some(Side::Message),
            _ => None,
        }
    }
}

/// One diagnostic of either side, as the comparison sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reported {
    pub code: Code,
    pub span: Span,
    pub severity: Severity,
    /// The message and its chain, one line each, a chained one indented
    /// by its depth.
    pub message: String,
    /// The `docs/divergences.md` row of a Submilli rule's diagnostic.
    pub rule: Option<&'static str>,
}

/// A diagnostic one side reports and the other does not.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Difference {
    /// The 1-based line of the case the diagnostic starts on; 0 for a
    /// diagnostic of another file or of none.
    pub line: usize,
    pub side: Side,
    pub code: String,
    pub rule: Option<&'static str>,
    /// The text of the line, trimmed and cut at 80 characters, for the
    /// failure's message; not compared.
    pub text: String,
}

/// The differences of `ours` (`submilli` mode) and `pin`, of a case whose
/// text is `source`, in line order.
pub fn differences(source: &str, ours: &[Reported], pin: &[Reported]) -> Vec<Difference> {
    type Key = (Code, u32, u32, u32, bool);
    let key = |reported: &Reported| -> Key {
        (
            reported.code,
            reported.span.file.0,
            reported.span.start,
            reported.span.end,
            reported.severity == Severity::Error,
        )
    };
    let mut remaining: BTreeMap<Key, Vec<&Reported>> = BTreeMap::new();
    for reported in ours {
        remaining.entry(key(reported)).or_default().push(reported);
    }
    // A pin diagnostic matches one of `submilli` mode's of its key and
    // message first; one left over matches one of its key alone, whose
    // message then differs.
    let mut unmatched = Vec::new();
    for reported in pin {
        let same = remaining.get_mut(&key(reported)).and_then(|candidates| {
            let at = candidates
                .iter()
                .position(|candidate| candidate.message == reported.message)?;
            Some(candidates.remove(at))
        });
        if same.is_none() {
            unmatched.push(reported);
        }
    }
    let mut found = Vec::new();
    for reported in unmatched {
        match remaining.get_mut(&key(reported)).and_then(Vec::pop) {
            Some(ours) => found.push(difference(source, ours, Side::Message)),
            // (Missing from the product's side alone: a dynamic import asks
            // for `Promise` in both modes.)
            None if is_probe_of_promise(source, reported) => {}
            None => found.push(difference(source, reported, Side::Missing)),
        }
    }
    for reported in remaining.into_values().flatten() {
        found.push(difference(source, reported, Side::Extra));
    }
    found.sort();
    found
}

/// Whether the pin's diagnostic `reported` is only of the probe that its
/// elaboration of an arrow's result makes for its `async` hint
/// (`elaborateArrowFunction`): an unlocated TS2318 of `Promise`, which
/// TypeScript's own library declares and the runtime's global scope does
/// not. `submilli` mode makes no such probe (I-883). In a case that names
/// `async` the type may be missing for the construct itself, and is
/// compared.
fn is_probe_of_promise(source: &str, reported: &Reported) -> bool {
    reported.message == "Cannot find global type 'Promise'."
        && reported.span.start == reported.span.end
        && !source.contains("async")
}

fn difference(source: &str, reported: &Reported, side: Side) -> Difference {
    let line = line_of(source, reported.span);
    let text = line
        .checked_sub(1)
        .and_then(|index| source.lines().nth(index))
        .map(|text| text.trim().chars().take(80).collect())
        .unwrap_or_default();
    Difference {
        line,
        side,
        code: reported.code.to_string(),
        rule: reported.rule,
        text,
    }
}

/// The 1-based line `span` starts on in the case's `source`, or 0 when it
/// is of another file or past the text.
fn line_of(source: &str, span: Span) -> usize {
    if span.file != CASE_FILE {
        return 0;
    }
    let Ok(start) = usize::try_from(span.start) else {
        return 0;
    };
    match source.get(..start) {
        Some(before) => before.matches('\n').count() + 1,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(code: Code, start: u32, end: u32) -> Reported {
        Reported {
            code,
            span: Span {
                file: CASE_FILE,
                start,
                end,
            },
            severity: Severity::Error,
            message: String::from("m"),
            rule: None,
        }
    }

    fn saying(message: &str, reported: &Reported) -> Reported {
        Reported {
            message: message.to_string(),
            ..reported.clone()
        }
    }

    #[test]
    fn a_message_apart_at_one_key_is_a_message_difference() {
        let found = differences(
            "x",
            &[saying("Type 'Error'", &at(Code::Ts(2322), 0, 1))],
            &[saying("Type 'unknown'", &at(Code::Ts(2322), 0, 1))],
        );
        let sides: Vec<Side> = found.iter().map(|d| d.side).collect();
        assert_eq!(sides, [Side::Message]);
        assert_eq!(found[0].code, "TS2322");
        assert_eq!(found[0].line, 1);
    }

    #[test]
    fn a_diagnostic_matches_its_own_message_before_another() {
        // Two diagnostics of one key: each pairs with the one of its own
        // message, in whatever order either side reports them.
        let a = saying("a", &at(Code::Ts(2322), 0, 1));
        let b = saying("b", &at(Code::Ts(2322), 0, 1));
        let found = differences("x", &[a.clone(), b.clone()], &[b.clone(), a.clone()]);
        assert_eq!(found, Vec::new());
        // One of them changed: one message difference, not a missing and
        // an extra one.
        let c = saying("c", &at(Code::Ts(2322), 0, 1));
        let found = differences("x", &[a.clone(), c], &[b, a]);
        let sides: Vec<Side> = found.iter().map(|d| d.side).collect();
        assert_eq!(sides, [Side::Message]);
    }

    #[test]
    fn the_pins_probe_of_promise_is_no_difference() {
        let missing = at(Code::Ts(2318), 0, 0);
        let promise = saying("Cannot find global type 'Promise'.", &missing);
        let other = saying("Cannot find global type 'IterableIterator'.", &missing);
        let arrow = "const f: () => number = () => null;";
        assert_eq!(differences(arrow, &[], std::slice::from_ref(&promise)), []);
        assert_eq!(differences(arrow, &[], &[other]).len(), 1);
        assert_eq!(differences("async () => 1;", &[], &[promise]).len(), 1);
    }

    #[test]
    fn equal_sides_differ_nowhere() {
        let both = [at(Code::Ts(2322), 0, 1), at(Code::Ts(2322), 0, 1)];
        assert_eq!(differences("a\nb", &both, &both), []);
    }

    #[test]
    fn a_pin_diagnostic_matched_once_is_missing_the_second_time() {
        let source = "a\nb\n";
        let ours = [at(Code::Ts(2322), 2, 3)];
        let pin = [at(Code::Ts(2322), 2, 3), at(Code::Ts(2322), 2, 3)];
        assert_eq!(
            differences(source, &ours, &pin),
            [Difference {
                line: 2,
                side: Side::Missing,
                code: "TS2322".to_string(),
                rule: None,
                text: "b".to_string(),
            }]
        );
    }

    #[test]
    fn a_span_code_or_severity_apart_is_two_differences() {
        let source = "abc";
        let warning = Reported {
            severity: Severity::Warning,
            ..at(Code::Ts(7027), 0, 1)
        };
        let other_file = Reported {
            span: Span {
                file: FileId::COMPILER,
                ..at(Code::Ts(2322), 0, 1).span
            },
            ..at(Code::Ts(2322), 0, 1)
        };
        let cases = [
            (at(Code::Ts(2322), 0, 1), at(Code::Ts(2322), 0, 2)),
            (at(Code::Ts(2322), 0, 2), at(Code::Ts(2322), 1, 2)),
            (at(Code::Ts(2322), 0, 1), other_file),
            (at(Code::Ts(2322), 0, 1), at(Code::Ts(2345), 0, 1)),
            (at(Code::Ts(7027), 0, 1), warning),
        ];
        for (ours, pin) in cases {
            let found = differences(source, &[ours], &[pin]);
            let sides: Vec<Side> = found.iter().map(|d| d.side).collect();
            assert_eq!(sides, [Side::Missing, Side::Extra]);
        }
    }

    #[test]
    fn an_extra_rule_diagnostic_names_its_row() {
        let rule = Reported {
            rule: Some("not-lowered"),
            ..at(Code::Stc(submilli_tsc::diagnostic::Stc::NotLowered), 0, 1)
        };
        let found = differences("x", &[rule], &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rule, Some("not-lowered"));
        assert_eq!(found[0].code, "STC0025");
        assert_eq!(found[0].side, Side::Extra);
    }

    #[test]
    fn a_differences_text_is_its_line_trimmed_and_cut_at_80_characters() {
        let long = format!("  {}  ", "é".repeat(100));
        let found = differences(&long, &[], &[at(Code::Ts(1), 2, 3)]);
        assert_eq!(found[0].text, "é".repeat(80));
    }

    #[test]
    fn a_diagnostic_of_no_line_of_the_case_is_line_zero() {
        let other = Reported {
            span: Span {
                file: FileId(3),
                start: 0,
                end: 0,
            },
            ..at(Code::Ts(2318), 0, 0)
        };
        let found = differences("x", &[], &[other]);
        assert_eq!((found[0].line, found[0].text.as_str()), (0, ""));
        assert_eq!(differences("x", &[], &[at(Code::Ts(1), 9, 9)])[0].line, 0);
        assert_eq!(
            differences("x\ny", &[], &[at(Code::Ts(1), 2, 3)])[0].line,
            2
        );
    }
}
