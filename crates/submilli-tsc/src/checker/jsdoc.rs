//! Checks of JSDoc `@param` tags against the parameters of their host (Go
//! `checker/jsdoc.go`).

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/jsdoc.go:10 checkUnmatchedJSDocParameters
    pub fn check_unmatched_js_doc_parameters(&mut self, node: Node) {
        // PERF: most JSDoc has no parameter tag. Skip the lazy JSDoc parse
        // when the source text shows that no tag can be one. With no
        // parameter tag, jsdoc_parameters is empty and Go returns below.
        if !may_have_js_doc_parameter_tag(self.ast, node) {
            debug_assert!(
                get_all_js_doc_tags(self.ast, node)
                    .iter()
                    .all(|tag| tag.kind(self.ast) != SyntaxKind::JsDocParameterTag),
                "JSDoc parameter tag missed by the text precheck"
            );
            return;
        }
        let mut jsdoc_parameters: Vec<Node> = Vec::new();
        for tag in get_all_js_doc_tags(self.ast, node) {
            if tag.kind(self.ast) == SyntaxKind::JsDocParameterTag {
                let name = tag.name(self.ast);
                if is_identifier(self.ast, name) && name.text(self.ast).is_empty() {
                    continue;
                }
                jsdoc_parameters.push(tag);
            }
        }

        if jsdoc_parameters.is_empty() {
            return;
        }

        let mut parameters: FxHashSet<String> = FxHashSet::default();
        let mut excluded_parameters: FxHashSet<i32> = FxHashSet::default();

        for (i, param) in node.parameters(self.ast).iter().enumerate() {
            let name = param.name(self.ast);
            if is_identifier(self.ast, name) {
                parameters.insert(name.text(self.ast).to_string());
            }
            if is_binding_pattern(self.ast, name) {
                excluded_parameters.insert(i as i32);
            }
        }
        if self.contains_arguments_reference(node) {
            return;
        }
        for (index, tag) in jsdoc_parameters.iter().copied().enumerate() {
            let name = tag.name(self.ast);
            let is_name_first = tag.is_name_first(self.ast);

            if excluded_parameters.contains(&(index as i32))
                || (is_identifier(self.ast, name) && parameters.contains(name.text(self.ast)))
            {
                continue;
            }

            if !is_qualified_name(self.ast, name) && !is_name_first {
                self.error_or_suggestion(
                    false, /*isError*/
                    name,
                    diag::JSDoc_param_tag_has_name_0_but_there_is_no_parameter_with_that_name,
                    args![name.text(self.ast)],
                );
            }
        }
    }
}

// PERF: a text precheck for check_unmatched_js_doc_parameters. It walks the
// same hosts as get_all_js_doc_tags. The JSDoc of a host is parsed from the
// comment ranges at host.pos(), and those ranges all end before
// skip_trivia(host.pos()). A parameter tag name is `param`, `arg` or
// `argument` right after `@`, or an identifier with a unicode escape. False
// means that no host can have a JsDocParameterTag. True is conservative.
fn may_have_js_doc_parameter_tag(ast: &Ast, node: Node) -> bool {
    let file = get_source_file_of_node(ast, node);
    if file.is_nil() {
        return true;
    }
    let text = source_file_text(ast, file);
    let mut current = node;
    while current.is_some() {
        if current.flags(ast).intersects(NodeFlags::HAS_JS_DOC) {
            let pos = current.pos(ast);
            if pos < 0 {
                return true;
            }
            let end = skip_trivia(&text, pos);
            let Some(range) = text.as_bytes().get(pos as usize..end as usize) else {
                return true;
            };
            let found = memchr::memchr2_iter(b'@', b'\\', range).any(|i| {
                let rest = &range[i + 1..];
                range[i] == b'\\' || rest.starts_with(b"param") || rest.starts_with(b"arg")
            });
            if found {
                return true;
            }
        }
        current = get_next_js_doc_comment_location(ast, current);
    }
    false
}

// Go: checker/jsdoc.go:87 getAllJSDocTags
pub fn get_all_js_doc_tags(ast: &Ast, node: Node) -> Vec<Node> {
    if !node.flags(ast).intersects(NodeFlags::JS_DOC) {
        let mut current = node;
        while current.is_some() {
            let jsdocs = current.js_doc(ast, Node::NIL);
            if !jsdocs.is_empty() {
                let last_js_doc = jsdocs.get(jsdocs.len() - 1);
                let tags = last_js_doc.tags(ast);
                if !tags.is_nil() {
                    return tags.nodes(ast).to_vec();
                }
            }
            current = get_next_js_doc_comment_location(ast, current);
        }
    }
    Vec::new()
}
