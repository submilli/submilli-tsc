//! Comment pragmas of a file.

use crate::frontend::prelude::*;
use crate::frontend::scanner::state::{text_index, text_position};

// Go: parser/parser.go:6461 getCommentPragmas
pub fn get_comment_pragmas(f: &NodeFactory, source_text: &str) -> Vec<Pragma> {
    let mut pragmas = Vec::new();
    for comment_range in get_leading_comment_ranges(f, source_text, 0) {
        // A comment range of the text, so on char boundaries.
        let comment = source_text
            .get(text_index(comment_range.pos())..text_index(comment_range.end()))
            .unwrap_or_default();
        pragmas.extend(extract_pragmas(comment_range, comment));
    }
    pragmas
}

/// Go `ast.Pragma{CommentRange: commentRange, Name: name, Args: args}`.
// PORT: the existing Rust `Pragma` (program.rs) stores the comment range as
// `range` and `kind`. It has no `has_trailing_new_line`; no Go reader of
// `Pragma` uses that field.
fn new_pragma(
    comment_range: CommentRange,
    name: String,
    args: IndexMap<String, PragmaArgument>,
) -> Pragma {
    Pragma {
        name,
        args,
        range: comment_range.text_range,
        kind: comment_range.kind,
    }
}

// Go: parser/parser.go:6469 extractPragmas
pub fn extract_pragmas(comment_range: CommentRange, text: &str) -> Vec<Pragma> {
    if comment_range.kind == SyntaxKind::SingleLineCommentTrivia {
        let mut pos: i32 = 2;
        let triple_slash = match_(text, pos, "/");
        if triple_slash {
            pos = pos.saturating_add(1);
        }
        pos = skip_blanks(text, pos);
        if triple_slash && match_(text, pos, "<") {
            let tag_name = extract_name(text, pos.saturating_add(1));
            if tag_name != "reference" {
                return Vec::new();
            }
            pos = pos.saturating_add(10);
            let mut args: IndexMap<String, PragmaArgument> = IndexMap::new();
            loop {
                pos = skip_blanks(text, pos);
                if match_(text, pos, "/>") {
                    break;
                }
                let arg_name = extract_name(text, pos);
                if arg_name.is_empty() {
                    break;
                }
                pos = skip_blanks(text, pos.saturating_add(text_position(arg_name.len())));
                if !match_(text, pos, "=") {
                    break;
                }
                pos = skip_blanks(text, pos.saturating_add(1));
                let Some(value) = extract_quoted_string(text, pos) else {
                    break;
                };
                let value_len = text_position(value.len());
                // Offsets in the comment, which is within the text.
                let value_pos = comment_range.pos().saturating_add(pos).saturating_add(1);
                args.insert(
                    arg_name.clone(),
                    PragmaArgument {
                        name: arg_name,
                        value: value.to_string(),
                        range: TextRange::new(value_pos, value_pos.saturating_add(value_len)),
                    },
                );
                pos = pos.saturating_add(value_len).saturating_add(2);
            }
            return vec![new_pragma(comment_range, "reference".to_string(), args)];
        }
        if match_(text, pos, "@") {
            pos = pos.saturating_add(1);
            let pragma_name = extract_name(text, pos);
            if !(pragma_name == "ts-check" || pragma_name == "ts-nocheck") {
                return Vec::new();
            }
            return vec![new_pragma(comment_range, pragma_name, IndexMap::new())];
        }
    }
    Vec::new()
}

// PORT: the scans below keep `pos` within the comment text: each step moves
// past bytes it read. A position past the end reads as the end, where Go's
// `text[pos:]` would panic.

/// The bytes of `text` from `pos`.
fn bytes_from(text: &str, pos: i32) -> &[u8] {
    text.as_bytes().get(text_index(pos)..).unwrap_or_default()
}

/// `pos` moved past the leading bytes of `text[pos:]` that `skipped` holds
/// for.
fn skip_while(text: &str, pos: i32, skipped: impl Fn(u8) -> bool) -> i32 {
    let rest = bytes_from(text, pos);
    let run = rest.iter().position(|&b| !skipped(b)).unwrap_or(rest.len());
    pos.saturating_add(text_position(run))
}

// Go: parser/parser.go:6573 match
fn match_(text: &str, pos: i32, s: &str) -> bool {
    bytes_from(text, pos).starts_with(s.as_bytes())
}

// Go: parser/parser.go:6577 skipBlanks
fn skip_blanks(text: &str, pos: i32) -> i32 {
    skip_while(text, pos, |b| b == b' ' || b == b'\t')
}

// Go: parser/parser.go:6613 extractName
fn extract_name(text: &str, pos: i32) -> String {
    let end = skip_while(text, pos, |b| b.is_ascii_alphabetic() || b == b'-');
    // ASCII letters and `-`, so the range is on char boundaries.
    text.get(text_index(pos)..text_index(end))
        .unwrap_or_default()
        .to_ascii_lowercase()
}

// Go: parser/parser.go:6621 extractQuotedString
// PORT: Go `(string, bool)` is `Option<&str>`.
fn extract_quoted_string(text: &str, pos: i32) -> Option<&str> {
    let &quote = bytes_from(text, pos).first()?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let start = pos.saturating_add(1);
    let len = memchr::memchr(quote, bytes_from(text, start))?;
    // Between two ASCII quotes, so on char boundaries.
    text.get(text_index(start)..text_index(start).saturating_add(len))
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:6640 processPragmasIntoFields
    // PORT: Go `context *ast.SourceFile` is the U4 `ParsedSourceFile` field
    // struct. Go `[]*ast.FileReference` is `Vec<FileReference>` and the nil
    // `CheckJsDirective` is `None`.
    pub fn process_pragmas_into_fields(&mut self, context: &mut ParsedSourceFile) {
        context.check_js_directive = None;
        context.referenced_files = Vec::new();
        context.type_reference_directives = Vec::new();
        context.lib_reference_directives = Vec::new();
        // context.AmdDependencies = nil
        for pragma in &context.pragmas {
            match pragma.name.as_str() {
                "reference" => {
                    let types = pragma.args.get("types");
                    let lib = pragma.args.get("lib");
                    let path = pragma.args.get("path");
                    let resolution_mode = pragma.args.get("resolution-mode");
                    let preserve = pragma.args.get("preserve");
                    let no_default_lib = pragma.args.get("no-default-lib");
                    let preserve_value = preserve.is_some_and(|p| p.value == "true");
                    if no_default_lib.is_some_and(|a| a.value == "true") {
                        // Ignored.
                    } else if let Some(types) = types {
                        let mut parsed = ResolutionMode::default();
                        if let Some(resolution_mode) = resolution_mode {
                            parsed = self.parse_resolution_mode(
                                &resolution_mode.value,
                                resolution_mode.range.pos(),
                                resolution_mode.range.end(),
                            );
                        }
                        context.type_reference_directives.push(FileReference {
                            range: types.range,
                            file_name: types.value.clone(),
                            resolution_mode: parsed,
                            preserve: preserve_value,
                        });
                    } else if let Some(lib) = lib {
                        context.lib_reference_directives.push(FileReference {
                            range: lib.range,
                            file_name: lib.value.clone(),
                            preserve: preserve_value,
                            ..Default::default()
                        });
                    } else if let Some(path) = path {
                        context.referenced_files.push(FileReference {
                            range: path.range,
                            file_name: path.value.clone(),
                            preserve: preserve_value,
                            ..Default::default()
                        });
                    } else {
                        self.parse_error_at_range(
                            pragma.range,
                            diag::Invalid_reference_directive_syntax,
                            args![],
                        );
                    }
                }
                "ts-check" | "ts-nocheck" => {
                    // _last_ of either nocheck or check in a file is the "winner"
                    let replace = match &context.check_js_directive {
                        None => true,
                        Some(directive) => pragma.range.pos() > directive.range.pos(),
                    };
                    if replace {
                        // PORT: Go stores the whole CommentRange; the Rust
                        // `CheckJsDirective.range` is its TextRange.
                        context.check_js_directive = Some(CheckJsDirective {
                            enabled: pragma.name == "ts-check",
                            range: pragma.range,
                        });
                    }
                }
                // `extract_pragmas` makes only the kinds above; Go panics.
                _ => self.fail(format!("Unhandled pragma kind: {}", pragma.name)),
            }
        }
    }

    // Go: parser/parser.go:6700 parseResolutionMode
    pub fn parse_resolution_mode(&mut self, mode: &str, pos: i32, end: i32) -> ResolutionMode {
        if mode == "import" {
            return ModuleKind::ES_NEXT;
        }
        if mode == "require" {
            return ModuleKind::COMMON_JS;
        }
        self.parse_error_at(
            pos,
            end,
            diag::X_resolution_mode_should_be_either_require_or_import,
            args![],
        );
        ResolutionMode::default()
    }
}
