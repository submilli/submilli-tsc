//! The JSON renderer (`docs/diagnostics.md`, "JSON schema"): one object
//! `{"schema":1,"diagnostics":[...]}` with every field of the model, so a
//! tool can apply a `Rewrite` without reading prose. Spans are byte offsets
//! of the file's text, with the 1-based line and UTF-16 column of their
//! start and end. The output is linear in the diagnostics: no excerpt.

use std::fmt::Write as _;

use submilli_front_end::{FileId, Span};

use super::{Chained, Diagnostic, Help, Mismatch, Positions, Related, Severity, SourceTable};

/// The schema's version, which a change of its fields' meaning or a
/// removal raises (an added field does not).
pub const SCHEMA: u32 = 1;

/// `diagnostics` as one JSON object and a line break.
#[must_use]
pub fn render(diagnostics: &[Diagnostic], sources: &SourceTable<'_>) -> String {
    let mut positions = Positions::new(sources);
    let mut out = String::new();
    let _ = write!(out, "{{\"schema\":{SCHEMA},\"diagnostics\":[");
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_diagnostic(&mut out, diagnostic, &mut positions);
    }
    out.push_str("]}\n");
    out
}

fn push_diagnostic(out: &mut String, diagnostic: &Diagnostic, positions: &mut Positions<'_, '_>) {
    out.push_str("{\"code\":");
    push_string(out, &diagnostic.code.to_string());
    out.push_str(",\"severity\":");
    push_string(
        out,
        match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        },
    );
    out.push(',');
    push_span(out, diagnostic.span, positions);
    out.push_str(",\"message\":");
    push_string(out, &diagnostic.message);
    out.push_str(",\"chain\":[");
    for (index, Chained { depth, message }) in diagnostic.chain.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{{\"depth\":{depth},\"message\":");
        push_string(out, message);
        out.push('}');
    }
    out.push_str("],\"related\":[");
    for (index, Related { span, message }) in diagnostic.related.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        push_span(out, *span, positions);
        out.push_str(",\"message\":");
        push_string(out, message);
        out.push('}');
    }
    out.push_str("],\"help\":[");
    for (index, help) in diagnostic.help.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_help(out, help, positions);
    }
    out.push_str("],\"rule\":");
    match diagnostic.rule {
        Some(row) => push_string(out, row),
        None => out.push_str("null"),
    }
    out.push('}');
}

/// `"kind"`, the fields of the kind, and `"text"`, the help as one string
/// ([`Help::text`]).
fn push_help(out: &mut String, help: &Help, positions: &mut Positions<'_, '_>) {
    out.push_str("{\"kind\":");
    push_string(out, help.kind());
    match help {
        Help::DidYouMean { name } => {
            out.push_str(",\"name\":");
            push_string(out, name);
        }
        Help::Candidates { kind, items, total } => {
            out.push_str(",\"of\":");
            push_string(out, kind.name());
            out.push_str(",\"items\":");
            push_strings(out, items);
            let _ = write!(out, ",\"total\":{total}");
        }
        Help::Signature { text, doc } => {
            out.push_str(",\"signature\":");
            push_string(out, text);
            out.push_str(",\"doc\":");
            match doc {
                Some(doc) => push_string(out, doc),
                None => out.push_str("null"),
            }
        }
        Help::Declaration { text, span } => {
            out.push_str(",\"declaration\":");
            push_string(out, text);
            out.push(',');
            match span {
                Some(span) => push_span(out, *span, positions),
                None => out.push_str("\"span\":null,\"start\":null,\"end\":null"),
            }
        }
        Help::FieldDiff {
            missing,
            extra,
            mismatched,
        } => {
            out.push_str(",\"missing\":");
            push_strings(out, missing);
            out.push_str(",\"extra\":");
            push_strings(out, extra);
            out.push_str(",\"mismatched\":[");
            for (
                index,
                Mismatch {
                    name,
                    expected,
                    actual,
                },
            ) in mismatched.iter().enumerate()
            {
                if index > 0 {
                    out.push(',');
                }
                out.push_str("{\"name\":");
                push_string(out, name);
                out.push_str(",\"expected\":");
                push_string(out, expected);
                out.push_str(",\"actual\":");
                push_string(out, actual);
                out.push('}');
            }
            out.push(']');
        }
        Help::Rewrite {
            span,
            replacement,
            label,
        } => {
            out.push(',');
            push_span(out, *span, positions);
            out.push_str(",\"replacement\":");
            push_string(out, replacement);
            out.push_str(",\"label\":");
            push_string(out, label);
        }
        Help::Note { .. } => {}
    }
    out.push_str(",\"text\":");
    push_string(out, &help.text());
    out.push('}');
}

/// `"span":{"file","start","end"},"start":{"line","column"},"end":{...}`:
/// the span's file as the table shows it, and its offsets; `null`s for a
/// span of no file (`FileId::COMPILER`), and `null` positions for a file
/// the table has no text of.
fn push_span(out: &mut String, span: Span, positions: &mut Positions<'_, '_>) {
    if span.file == FileId::COMPILER {
        out.push_str("\"span\":null,\"start\":null,\"end\":null");
        return;
    }
    out.push_str("\"span\":{\"file\":");
    push_string(out, &positions.table().path(span.file));
    let _ = write!(out, ",\"start\":{},\"end\":{}}}", span.start, span.end);
    match positions.of(span) {
        Some((start, end)) => {
            let _ = write!(
                out,
                ",\"start\":{{\"line\":{},\"column\":{}}},\"end\":{{\"line\":{},\"column\":{}}}",
                start.line, start.column, end.line, end.column
            );
        }
        None => out.push_str(",\"start\":null,\"end\":null"),
    }
}

fn push_strings(out: &mut String, texts: &[String]) {
    out.push('[');
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_string(out, text);
    }
    out.push(']');
}

/// `text` as a JSON string.
pub(crate) fn push_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::diagnostic::tests::every_help;
    use crate::diagnostic::{Stc, catalog};

    #[test]
    fn a_diagnostic_with_every_help_renders_as_the_golden() {
        let mut table = SourceTable::new();
        table.add(FileId(0), "probe.ts", "m.add(\"x\", 1);\nconst m = 1;\n");
        let rendered = render(&[every_help()], &table);
        assert_eq!(
            rendered,
            concat!(
                "{\"schema\":1,\"diagnostics\":[{\"code\":\"TS2339\",\"severity\":\"error\",",
                "\"span\":{\"file\":\"probe.ts\",\"start\":2,\"end\":5},",
                "\"start\":{\"line\":1,\"column\":3},\"end\":{\"line\":1,\"column\":6},",
                "\"message\":\"Property 'add' does not exist on type 'Map<string, number>'.\",",
                "\"chain\":[{\"depth\":1,\"message\":\"Elaborated.\"}],",
                "\"related\":[{\"span\":{\"file\":\"probe.ts\",\"start\":0,\"end\":1},",
                "\"start\":{\"line\":1,\"column\":1},\"end\":{\"line\":1,\"column\":2},",
                "\"message\":\"'m' is declared here.\"}],",
                "\"help\":[",
                "{\"kind\":\"did_you_mean\",\"name\":\"set\",\"text\":\"did you mean `set`?\"},",
                "{\"kind\":\"candidates\",\"of\":\"members\",\"items\":[\"get\",\"set\"],\"total\":9,",
                "\"text\":\"members: get, set (9)\"},",
                "{\"kind\":\"signature\",\"signature\":\"set(key: string, value: number): this\",",
                "\"doc\":\"Adds an entry.\",",
                "\"text\":\"/** Adds an entry. */\\nset(key: string, value: number): this\"},",
                "{\"kind\":\"declaration\",\"declaration\":\"interface Map<K, V> { … }\",",
                "\"span\":null,\"start\":null,\"end\":null,\"text\":\"interface Map<K, V> { … }\"},",
                "{\"kind\":\"field_diff\",\"missing\":[\"a\"],\"extra\":[\"b\"],",
                "\"mismatched\":[{\"name\":\"c\",\"expected\":\"number\",\"actual\":\"string\"}],",
                "\"text\":\"missing: `a`\\nextra: `b`\\n`c`: expected `number`, got `string`\"},",
                "{\"kind\":\"rewrite\",\"span\":{\"file\":\"probe.ts\",\"start\":2,\"end\":5},",
                "\"start\":{\"line\":1,\"column\":3},\"end\":{\"line\":1,\"column\":6},",
                "\"replacement\":\"set\",\"label\":\"call the method that exists\",",
                "\"text\":\"call the method that exists: `set`\"},",
                "{\"kind\":\"note\",\"text\":\"a `Map` adds an entry with `set`\"}",
                "],\"rule\":null}]}\n"
            )
        );
    }

    #[test]
    fn a_declarations_span_is_located() {
        let mut table = SourceTable::new();
        table.add(FileId(0), "probe.ts", "m.add(\"x\", 1);\nconst m = 1;\n");
        let declared = Diagnostic::stc(Stc::NotLowered, Span::at(FileId::COMPILER), "d").with_help(
            Help::Declaration {
                text: "const m = 1".to_string(),
                span: Span::new(FileId(0), 15, 26).ok(),
            },
        );
        let rendered = render(&[declared], &table);
        assert!(
            rendered.contains(concat!(
                "{\"kind\":\"declaration\",\"declaration\":\"const m = 1\",",
                "\"span\":{\"file\":\"probe.ts\",\"start\":15,\"end\":26},",
                "\"start\":{\"line\":2,\"column\":1},\"end\":{\"line\":2,\"column\":12},",
                "\"text\":\"const m = 1\"}"
            )),
            "{rendered}"
        );
    }

    #[test]
    fn a_span_of_no_file_and_a_file_of_no_text() {
        let diagnostic = Diagnostic::stc(
            Stc::NotLowered,
            Span::at(FileId::COMPILER),
            "a\u{1}\"\\\r\t\n",
        );
        let other = Diagnostic::stc(Stc::CompilerLimit, Span::new(FileId(4), 1, 2).unwrap(), "b");
        let rendered = render(&[diagnostic, other], &SourceTable::new());
        assert_eq!(
            rendered,
            concat!(
                "{\"schema\":1,\"diagnostics\":[{\"code\":\"STC0025\",\"severity\":\"error\",",
                "\"span\":null,\"start\":null,\"end\":null,\"message\":\"a\\u0001\\\"\\\\\\r\\t\\n\",",
                "\"chain\":[],\"related\":[],\"help\":[],\"rule\":\"not-lowered\"},",
                "{\"code\":\"STC0002\",\"severity\":\"error\",",
                "\"span\":{\"file\":\"<file 4>\",\"start\":1,\"end\":2},\"start\":null,\"end\":null,",
                "\"message\":\"b\",\"chain\":[],\"related\":[],\"help\":[],\"rule\":null}]}\n"
            )
        );
        assert_eq!(catalog::Stc::CompilerLimit.rows(), &[] as &[&str]);
        let parsed: serde_json::Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(parsed["schema"], 1);
        assert_eq!(parsed["diagnostics"][0]["message"], "a\u{1}\"\\\r\t\n");
    }
}
