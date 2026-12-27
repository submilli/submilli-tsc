//! The uses of a value that no build of the program links, though
//! TypeScript has no error at them, or whose error covers the refusal
//! (INT-135; I-646, I-647, I-658).
//!
//! TypeScript reports a value use of a name a type-only import or export
//! names (TS1361, TS1362: `new C()` of an `export type { C }`), and
//! JavaScript fails: a type-only name has no value (the module exports
//! none, so it fails at its link, or the import is erased and the read
//! throws). The lowering would write a use of what the name's declaration
//! holds (the class's constructor), which runs where JavaScript fails.
//! Each such use is refused at the name the error is reported at, which
//! covers the refusal: no suppression directive hides the error in
//! `submilli` mode (row `suppression-directives`, O-10, PRF-002).
//!
//! A `private` static of a class of another package is reached through an
//! element access, which TypeScript accepts (`Box["pm"]()`: no TS2341),
//! and through a property access (TS2341, which covers the refusal); in
//! JavaScript privacy is the checker's alone and either runs. But a
//! package exports no `private` static (upstream's `static_export_entries`)
//! and a consumer's codegen imports none (`imported_classes`), so the
//! program would not link: each such access, read, written or called, by its
//! name or by a key one of whose names is its (`Box[k]` of a `k: "pm" |
//! "pub"`, I-660), is refused at its name; the operator rejected a
//! declaration that exports one (CD-045, D-771). A `private` instance member, and a `private`
//! static of a class of the program, run as JavaScript's (the tree reads
//! what the program holds) and stay lowered.
//!
//! A write of a `readonly` static of another package's class (TS2540,
//! which covers the refusal) is refused the same way: the declaration lists
//! a `readonly` static a class inherits as the class's own, an alias of
//! the declaring class's global (D-756), so the write would land in the
//! declaring class's, where JavaScript gives the class written through an
//! own property (D-761).
//!
//! Each refusal is the one error of what it is in: another refusal within
//! its place (the access, or the `delete` of it) is not reported
//! (`sorted_refusals`). The uses are found in
//! one walk of the program's files, each node visited once (the names the
//! checker's TS1361 and TS1362 are at, by where they end).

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

use rustc_hash::FxHashMap;
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::diagnostic::Diagnostic;

use super::script::{Lowerer, Stop, span_key};
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind};

/// TS1361 and TS1362: a name a type-only import or export names, used as a
/// value.
const TYPE_ONLY_VALUE_CODES: [i32; 2] = [1361, 1362];

/// A use [`Lowerer::refuse_hidden_uses`] refuses.
#[derive(Clone, Copy)]
enum Hidden {
    /// The name, a type-only import's or export's, used as a value.
    TypeOnlyValue(Node),
    /// An access of a `private` static of another package's class, and its
    /// name (a property's, an element's key).
    ForeignPrivateStatic { access: Node, name: Node },
    /// A write of a `readonly` static of another package's class, and the
    /// name the access reaches it by.
    ForeignReadonlyWrite { access: Node, name: Node },
}

impl Lowerer<'_, '_> {
    /// Refuses each use of the program that no build links (see the
    /// module documentation), noting its place for `sorted_refusals`.
    pub(super) fn refuse_hidden_uses(&mut self) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let roots: Vec<Node> = self.modules.roots().collect();
        let mut uses = Vec::new();
        for &root in &roots {
            // The starts of the names TS1361 and TS1362 are at, by where
            // each ends.
            let mut type_only: FxHashMap<i32, Vec<i32>> = FxHashMap::default();
            let diagnostics = self.checker.diagnostics.get_diagnostics_for_file(ast, root);
            for diagnostic in diagnostics {
                if TYPE_ONLY_VALUE_CODES.contains(&diagnostic.code()) {
                    type_only
                        .entry(diagnostic.end())
                        .or_default()
                        .push(diagnostic.pos());
                }
            }
            // Every node of the file, by an explicit stack: one visit a
            // node.
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                if node.kind(ast) == SyntaxKind::Identifier
                    && let Some(starts) = type_only.get(&node.end(ast))
                    && starts.contains(&crate::scanner_util::get_token_pos_of_node(
                        ast, node, root, false,
                    ))
                {
                    uses.push(Hidden::TypeOnlyValue(node));
                }
                if let Some(hidden) = self.foreign_static_use(node) {
                    uses.push(hidden);
                }
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
            }
        }
        for hidden in uses {
            // The name refused, and the place of which it is the one error.
            let (node, place) = match hidden {
                Hidden::TypeOnlyValue(node) => (node, node),
                Hidden::ForeignPrivateStatic { access, name }
                | Hidden::ForeignReadonlyWrite { access, name } => (name, self.place_of(access)),
            };
            let (span, place) = match (self.span(node), self.span(place)) {
                (Ok(span), Ok(place)) => (span, place),
                (Err(Stop::Failed(failure)), _) | (_, Err(Stop::Failed(failure))) => {
                    return Err(failure);
                }
                _ => continue,
            };
            // (One the program reports is its error, which covers it: at
            // the name, or TS2540 within the written access.)
            let reported = match hidden {
                Hidden::ForeignReadonlyWrite { .. } => self.covering().is_within(place),
                _ => self.covering().is_at(span),
            };
            if reported {
                continue;
            }
            let refused = match hidden {
                Hidden::TypeOnlyValue(node) => self.refuse_type_only_value(node),
                Hidden::ForeignPrivateStatic { access, name } => {
                    self.refuse_foreign_private_static(access, name)
                }
                Hidden::ForeignReadonlyWrite { access, name } => {
                    self.refuse_foreign_readonly_write(access, name)
                }
            };
            match refused {
                Stop::Refused => {
                    self.hidden_uses.push(place);
                    if let Some(refusal) = self.last_refusal() {
                        let refusal = refusal.clone();
                        self.hidden_refusals.push(refusal);
                    }
                }
                Stop::Failed(failure) => return Err(failure),
                Stop::Covered => {}
            }
        }
        Ok(())
    }

    /// The use the access `node` is where it reaches a static of a class
    /// declared outside the program's files: a `private` one, or a
    /// `readonly` one written (see the module documentation).
    fn foreign_static_use(&mut self, node: Node) -> Option<Hidden> {
        let ast = self.ast;
        let name = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => node.name(ast),
            SyntaxKind::ElementAccessExpression => node.argument_expression(ast),
            _ => return None,
        };
        let Some(symbol) = self.expression_facts(node)?.symbol else {
            // By a key of several names (`Box[k]` of a `k: "pm" | "pub"`,
            // I-660), one of them a `private` static's.
            if node.kind(ast) != SyntaxKind::ElementAccessExpression {
                return None;
            }
            return self
                .static_key_properties(node)
                .into_iter()
                .filter_map(|property| self.foreign_static_flags(property))
                .any(|flags| flags.contains(ModifierFlags::PRIVATE))
                .then_some(Hidden::ForeignPrivateStatic { access: node, name });
        };
        let flags = self.foreign_static_flags(symbol)?;
        if flags.contains(ModifierFlags::PRIVATE) {
            return Some(Hidden::ForeignPrivateStatic { access: node, name });
        }
        (flags.contains(ModifierFlags::READONLY) && crate::ast::is_assignment_target(ast, node))
            .then_some(Hidden::ForeignReadonlyWrite { access: node, name })
    }

    /// The modifiers of the static `symbol` of a class declared outside the
    /// program's files; `None` for any other member.
    fn foreign_static_flags(&self, symbol: SymbolId) -> Option<ModifierFlags> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        let flags = declaration.modifier_flags(ast);
        let file = crate::ast::get_source_file_of_node(ast, declaration);
        (flags.contains(ModifierFlags::STATIC) && self.modules.of_root(file).is_none())
            .then_some(flags)
    }

    /// The place of which the refusal of the access `access` is the one
    /// error: the `delete` of it, where it is one (whose own refusal would
    /// be of the same use), through parentheses, `!` and type assertions;
    /// else the access.
    fn place_of(&self, access: Node) -> Node {
        let ast = self.ast;
        let mut around = access.parent(ast);
        while matches!(
            around.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
        ) {
            around = around.parent(ast);
        }
        if around.kind(ast) == SyntaxKind::DeleteExpression {
            around
        } else {
            access
        }
    }

    /// The refusal of `name`, the name of the access `access` that writes
    /// a `readonly` static of another package's class.
    fn refuse_foreign_readonly_write(&mut self, access: Node, name: Node) -> Stop {
        let written = self.source_text(access);
        self.refuse_with_note(
            name,
            &format!("the write of the readonly static `{written}` of another package's class"),
            "TypeScript reports a write of a `readonly` property (TS2540), which covers this \
             refusal (no suppression directive hides it, row `suppression-directives`); \
             JavaScript writes it, and through a class that inherits it gives that class an \
             own property, which the declaration does not tell from the declaring class's \
             (D-761): write a writable static"
                .to_string(),
        )
    }

    /// The refusal of `name`, the name of the access `access` of a
    /// `private` static of another package's class.
    fn refuse_foreign_private_static(&mut self, access: Node, name: Node) -> Stop {
        let read = self.source_text(access);
        self.refuse_with_note(
            name,
            &format!("the private static `{read}` of another package's class"),
            "JavaScript reads a `private` static from outside its class (TypeScript accepts an \
             element access of one, and reports a property access as TS2341), but a package \
             exports no private static (CD-045, rejected) and a consumer imports none, so the \
             program would not link: read a public static, or have the package export a \
             function that reads it"
                .to_string(),
        )
    }

    /// The refusal of the name `node`, which a type-only import or export
    /// names, used as a value.
    fn refuse_type_only_value(&mut self, node: Node) -> Stop {
        let name = self.source_text(node);
        self.refuse_with_note(
            node,
            &format!("the value of `{name}`, which a type-only import or export names,"),
            "TypeScript reports the use of a type-only name as a value (TS1361, TS1362), which \
             covers this refusal (no suppression directive hides it, row \
             `suppression-directives`), and JavaScript has no value of the name: import or \
             export the name as a value"
                .to_string(),
        )
    }

    /// `refusals` without each that lies within a hidden use's place, the
    /// hidden uses' refusals, which are those places' one error, kept.
    pub(super) fn without_refusals_in_hidden_uses(
        &self,
        refusals: Vec<Diagnostic>,
    ) -> Vec<Diagnostic> {
        if self.hidden_uses.is_empty() {
            return refusals;
        }
        let places = merged(self.hidden_uses.iter().copied().map(span_key).collect());
        let own: std::collections::BTreeSet<((u32, u32, u32), &str)> = self
            .hidden_refusals
            .iter()
            .map(|refusal| (span_key(refusal.span), refusal.message.as_str()))
            .collect();
        refusals
            .into_iter()
            .filter(|refusal| {
                own.contains(&(span_key(refusal.span), refusal.message.as_str()))
                    || !is_within_any(&places, refusal.span)
            })
            .collect()
    }
}

/// `places` (each a file, a start and an end) sorted, those that overlap
/// (an access within another's key) merged into one: disjoint.
fn merged(mut places: Vec<(u32, u32, u32)>) -> Vec<(u32, u32, u32)> {
    places.sort_unstable();
    let mut out: Vec<(u32, u32, u32)> = Vec::with_capacity(places.len());
    for (file, start, end) in places {
        match out.last_mut() {
            Some(last) if last.0 == file && start <= last.2 => last.2 = last.2.max(end),
            _ => out.push((file, start, end)),
        }
    }
    out
}

/// Whether `span` lies within one of `places` (sorted and disjoint,
/// [`merged`]).
fn is_within_any(places: &[(u32, u32, u32)], span: Span) -> bool {
    // The last place that starts at or before it, the one that can hold
    // it (they are disjoint).
    let at = places.partition_point(|&(file, start, _)| (file, start) <= (span.file.0, span.start));
    at.checked_sub(1)
        .and_then(|before| places.get(before))
        .is_some_and(|&(file, start, end)| {
            file == span.file.0 && start <= span.start && span.end <= end
        })
}
