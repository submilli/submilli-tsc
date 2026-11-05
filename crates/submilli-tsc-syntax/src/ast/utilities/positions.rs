//! Lookup of a node by text position, and the file name handle of a node.

use crate::prelude::*;

// Go: ast/utilities.go:2780 IsParseTreeNode
pub fn is_parse_tree_node(ast: &Ast, node: Node) -> bool {
    !node.flags(ast).intersects(NodeFlags::SYNTHESIZED)
}

// Returns a token if position is in [start-of-leading-trivia, end), includes JSDoc only if requested
// Go: ast/utilities.go:2785 GetNodeAtPosition
pub fn get_node_at_position(ast: &Ast, file: Node, position: i32, include_js_doc: bool) -> Node {
    descend_from_root(ast, file, position, include_js_doc, &mut 0)
}

/// `get_node_at_position`, which adds the levels it steps through to
/// `steps` (`NodeAtPositionCursor::steps`).
fn descend_from_root(
    ast: &Ast,
    file: Node,
    position: i32,
    include_js_doc: bool,
    steps: &mut u64,
) -> Node {
    let mut current = file;
    loop {
        *steps = steps.saturating_add(1);
        let mut child = Node::NIL;
        if include_js_doc {
            for jsdoc in current.js_doc(ast, file).to_vec() {
                if node_contains_position(ast, jsdoc, position) {
                    child = jsdoc;
                    break;
                }
            }
        }
        if child.is_nil() {
            current.for_each_child(ast, &mut |node: Node| -> bool {
                *steps = steps.saturating_add(1);
                if node_contains_position(ast, node, position) {
                    child = node;
                    return true;
                }
                false
            });
        }
        if child.is_nil() || is_meta_property(ast, child) {
            return current;
        }
        current = child;
    }
}

// Go: ast/utilities.go:2813 nodeContainsPosition
pub fn node_contains_position(ast: &Ast, node: Node, position: i32) -> bool {
    (node.kind(ast) as u16) >= (SyntaxKind::FIRST_NODE as u16)
        && node.pos(ast) <= position
        && (position < node.end(ast)
            || position == node.end(ast) && node.kind(ast) == SyntaxKind::EndOfFile)
}

/// `get_node_at_position` for a series of positions in one tree that does
/// not change between the calls. It gives the node that
/// `get_node_at_position` gives for each position. It is fast when the
/// positions never go down; a smaller position descends from the root.
// PERF: loadcrit1 step 0. `for_each_dynamic_import_or_require_call` looks up
// each `import`/`require` word. Go descends from the root for each word and
// checks the children of each level in order (ast/utilities.go:2705). A
// `.d.ts` file with a wide type literal (@redis/client
// `commands/index.d.ts`: 743 members, 10,783 words) makes that
// O(words x members). In the port each check also reads a store record that
// the parse has not published yet (`loc_slow`, `kind_slow`), so this one
// parse held the umami and directus loads for about 80 ms.
//
// The cursor also descends from the root for each position, and gives the
// same first child at each level as Go's scan. It keeps the levels of the
// last descent: each node with its children in `for_each_child` order and
// `skip`, the count of leading children that contain no position from the
// last one on. A later position only grows, so the scan of a level starts
// at `skip`, and the children it passes cannot contain the position. This
// holds for any tree shape (overlapping or unsorted children, JSDoc).
#[derive(Default)]
pub(crate) struct NodeAtPositionCursor {
    /// The levels of the last descent, root first. A level past the
    /// current depth is the state of a node that the descent left; it is
    /// used again only for the same node.
    levels: Vec<CursorLevel>,
    last_position: i32,
    /// The levels that the descents so far stepped through, each one per
    /// node it passed: the work that `Bound::DynamicImportWalk` bounds.
    steps: u64,
}

struct CursorLevel {
    node: Node,
    children: Vec<Node>,
    /// No child before this index contains a position from
    /// `NodeAtPositionCursor::last_position` on.
    skip: usize,
}

// Each child that a level collects or examines is one step of
// `NodeAtPositionCursor::steps`.
impl CursorLevel {
    fn new(ast: &Ast, node: Node, steps: &mut u64) -> CursorLevel {
        let mut level = CursorLevel {
            node,
            children: Vec::new(),
            skip: 0,
        };
        level.collect_children(ast, steps);
        level
    }

    fn reset(&mut self, ast: &Ast, node: Node, steps: &mut u64) {
        self.node = node;
        self.children.clear();
        self.skip = 0;
        self.collect_children(ast, steps);
    }

    fn collect_children(&mut self, ast: &Ast, steps: &mut u64) {
        let children = &mut self.children;
        self.node.for_each_child(ast, |child| {
            children.push(child);
            false
        });
        *steps = steps.saturating_add(u64::try_from(children.len()).unwrap_or(u64::MAX));
    }

    /// The first child that contains `position` (Go's `ForEachChild` scan
    /// in `GetNodeAtPosition`), or nil. Moves `skip` over the leading
    /// children that contain no position from `position` on.
    fn first_child_containing(&mut self, ast: &Ast, position: i32, steps: &mut u64) -> Node {
        let mut passed_only_dead = true;
        for (index, &child) in self.children.iter().enumerate().skip(self.skip) {
            *steps = steps.saturating_add(1);
            let kind = child.kind(ast);
            let dead = if (kind as u16) < (SyntaxKind::FIRST_NODE as u16) {
                true
            } else {
                let loc = child.loc(ast);
                // Go: ast/utilities.go:2813 nodeContainsPosition
                if loc.pos() <= position
                    && (position < loc.end()
                        || position == loc.end() && kind == SyntaxKind::EndOfFile)
                {
                    return child;
                }
                // No later position is in it: the range left from
                // `max(pos, position)` on is empty.
                let from = loc.pos().max(position);
                loc.end() < from || loc.end() == from && kind != SyntaxKind::EndOfFile
            };
            passed_only_dead &= dead;
            if passed_only_dead {
                // `index` is below the children's length.
                self.skip = index.saturating_add(1);
            }
        }
        Node::NIL
    }
}

impl NodeAtPositionCursor {
    /// The levels that the descents of this cursor stepped through.
    pub(crate) fn steps(&self) -> u64 {
        self.steps
    }

    // Go: ast/utilities.go:2785 GetNodeAtPosition
    pub(crate) fn node_at(
        &mut self,
        ast: &Ast,
        file: Node,
        position: i32,
        include_js_doc: bool,
    ) -> Node {
        if position < self.last_position {
            // The skips may pass the node of a smaller position. Go has no
            // cursor and descends from the root for each position, so do
            // that. The levels stay valid for `last_position` on.
            return descend_from_root(ast, file, position, include_js_doc, &mut self.steps);
        }
        self.last_position = position;
        if self.levels.is_empty() {
            self.levels
                .push(CursorLevel::new(ast, file, &mut self.steps));
        }
        let mut depth = 0usize;
        loop {
            self.steps = self.steps.saturating_add(1);
            // `levels` has an entry at `depth`: the first is made above, and
            // each step makes the next.
            let Some(level) = self.levels.get_mut(depth) else {
                ast.fail("a node-at-position cursor past its levels");
                return file;
            };
            let current = level.node;
            let mut child = Node::NIL;
            if include_js_doc {
                for jsdoc in current.js_doc(ast, file).to_vec() {
                    if node_contains_position(ast, jsdoc, position) {
                        child = jsdoc;
                        break;
                    }
                }
            }
            if child.is_nil() {
                child = level.first_child_containing(ast, position, &mut self.steps);
            }
            if child.is_nil() || is_meta_property(ast, child) {
                return current;
            }
            depth = depth.saturating_add(1);
            match self.levels.get_mut(depth) {
                None => self
                    .levels
                    .push(CursorLevel::new(ast, child, &mut self.steps)),
                Some(level) if level.node != child => level.reset(ast, child, &mut self.steps),
                Some(_) => {}
            }
        }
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
mod node_at_position_cursor_tests {
    use super::*;
    use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
    use crate::frontend::tspath::Path;

    fn parse(ast: &Ast, name: &str, text: impl Into<FileText>, kind: ScriptKind) -> Node {
        parse_source_file(
            ast,
            &SourceFileParseOptions {
                file_name: name.to_string(),
                path: Path(name.to_string()),
                ..Default::default()
            },
            text,
            kind,
        )
        .root
    }

    /// The cursor gives the node of `get_node_at_position` at every
    /// position in order, and at every `import`/`require` word (the
    /// positions of `for_each_dynamic_import_or_require_call`, also in
    /// comments, strings and names), with and without JSDoc.
    fn check(ast: &Ast, file: Node) {
        let text = source_file_text(ast, file);
        let mut words = Vec::new();
        let (mut index, mut size) = find_import_or_require(&text, 0);
        while index >= 0 {
            words.push(index);
            (index, size) = find_import_or_require(&text, index + size);
        }
        assert!(!words.is_empty());
        let every = (0..=i32::try_from(text.len()).unwrap()).collect::<Vec<_>>();
        for include_js_doc in [false, true] {
            for positions in [&every, &words] {
                let mut cursor = NodeAtPositionCursor::default();
                for &position in positions {
                    assert_eq!(
                        cursor.node_at(ast, file, position, include_js_doc),
                        get_node_at_position(ast, file, position, include_js_doc),
                        "position {position}, JSDoc {include_js_doc}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_cursor_finds_the_node_of_a_root_descent() {
        let ast = &Ast::for_tests();
        // A wide type literal, as @redis/client `commands/index.d.ts`.
        let mut wide = String::from("// import require\ndeclare const _default: {\n");
        for i in 0..300 {
            wide += &format!(
                "    /** import {i} */ m{i}: typeof import(\"./m{i}\"); importantRequire{i}: import(\"./t{i}\").T<\"require\">;\n"
            );
        }
        wide += "    // import before the brace\n};\nexport default _default; // require\n";
        check(
            ast,
            parse(ast, "/wide.d.ts", FileText::new(wide), ScriptKind::TS),
        );

        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "import x from \"x\";\nexport * from \"./require\";\n\
             const m = import.meta; const n = import.meta.url;\n\
             async function f() { await import(\"a\"); return import(`b`).then(() => import(c)); }\n\
             type T = typeof import(\"t\") extends import(\"u\").U ? 1 : 2;\n\
             class C { @dec(import(\"d\")) static [require(\"k\")]: import(\"v\").V; }\n\
             declare module \"require\" { export type R = import(\"r\").R; }\n\
             // import(\"in a comment\") require(\"x\")\n\
             const s = \"import('a string') require\"; /* import */",
                ScriptKind::TS,
            ),
        );

        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "const a = require(\"a\");\n\
             /** @type {import(\"b\").B} */\n\
             const b = require(`b`).b;\n\
             /**\n * @typedef {import('c').C} C\n * @param {import(\"d\").D} d\n * @returns {Promise<import(\"e\")>}\n */\n\
             function f(d) { return import(\"e\"); }\n\
             module.exports = { requireIt: () => require(\"f\") };\n\
             /** @import { G } from \"g\" */\n",
                ScriptKind::TS,
            ),
        );

        // Error recovery: missing and zero-width nodes, unclosed lists.
        check(
            ast,
            parse(
                ast,
                "/broken.ts",
                "const a = import(; type T = import(\nclass { import( }\n\
             function require(x, { import\nlet [b, require(\"c\")] = import(\"d\"\n\
             export default async function* ( require ) => import\n\
             <div>{import(\"e\")} require</div>\n\
             type U = { [K in import(\"f\")]: require",
                ScriptKind::TS,
            ),
        );

        // DEL-008 (D-046): Go's `/a.tsx` input. JSX is deleted, so it is a
        // `.ts` file now: the tags parse as type assertions and comparisons.
        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "const x = <A b={import(\"b\")}>import require {require(\"c\")}</A>;\n\
             export const y = () => <></>; import(\"z\");",
                ScriptKind::TS,
            ),
        );
    }

    /// After the cursor has passed a position, a smaller one still gets the
    /// node of a root descent (loadcrit1 follow-up: Go has no cursor). The
    /// positions go up, down and up again, so a fallback that moves
    /// `last_position` down fails (the followups33 skeptic's mutant CURS).
    #[test]
    fn a_smaller_position_gets_the_node_of_a_root_descent() {
        let ast = &Ast::for_tests();
        let mut wide = String::from("declare const _default: {\n");
        for i in 0..20 {
            wide += &format!("    m{i}: typeof import(\"./m{i}\");\n");
        }
        wide += "};\nexport default _default;\n";
        let file = parse(ast, "/wide.d.ts", FileText::new(wide), ScriptKind::TS);
        let end = i32::try_from(source_file_text(ast, file).len()).unwrap();
        for include_js_doc in [false, true] {
            let mut cursor = NodeAtPositionCursor::default();
            for position in (0..=end).chain((0..=end).rev()).chain(0..=end) {
                assert_eq!(
                    cursor.node_at(ast, file, position, include_js_doc),
                    get_node_at_position(ast, file, position, include_js_doc),
                    "position {position}, JSDoc {include_js_doc}"
                );
            }
        }
    }
}

/// Go `hasFileNameImpl` (implements the Go `HasFileName` interface).
/// PORT: `tspath.Path` is a Go string type, ported as `String`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HasFileNameImpl {
    pub file_name: String,
    pub path: String,
}

// Go: ast/utilities.go:3899 NewHasFileName
pub fn new_has_file_name(file_name: &str, path: &str) -> HasFileNameImpl {
    HasFileNameImpl {
        file_name: file_name.to_string(),
        path: path.to_string(),
    }
}

impl HasFileNameImpl {
    // Go: ast/utilities.go:3906 (*hasFileNameImpl).FileName
    pub fn file_name(&self) -> String {
        self.file_name.clone()
    }

    // Go: ast/utilities.go:3910 (*hasFileNameImpl).PathKey (ts#64159 renamed
    // Path to PathKey)
    pub fn path(&self) -> String {
        self.path.clone()
    }
}
