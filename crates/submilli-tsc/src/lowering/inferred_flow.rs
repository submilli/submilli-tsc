//! Where a type that TypeScript infers may come from, for the search of
//! `trials` (INT-262, D-1760): an error of a check that types some reads wider
//! is one of the reads whose types reach its place.
//!
//! The program is taken apart into its functions, its classes, its variables'
//! declarations and the statements of its modules ([`Part`]). A type goes from
//! one part to another by a declaration of no written type only: the result of a
//! function, a variable, a class's property, a parameter that takes its type of
//! the place of its function. So a part's types may come from the parts whose
//! such declarations it names, and from the functions written in it; and a
//! variable's from the parts that assign it, or that fill an array it declares
//! empty. An error is of what is named within its own place, where a read reaches
//! that, and else of its part.
//!
//! The flow is a guess that orders the search, and proves nothing: a type may come
//! another way (a `typeof` in a type), and then the search goes on without it.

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use crate::ast::{
    Ast, get_source_file_of_node, is_assignment_target, is_class_like, is_function_like,
    is_source_file,
};
use crate::checker::Checker;
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::sources::Files;

/// The names within the place of one error that are looked at, at most: past
/// them the error is of its whole part. (Places of errors may hold one another.)
const MAX_NAMES: usize = 64;

/// A module, a statement of one, a class, a function or a variable's declaration.
#[derive(Debug)]
struct Part {
    span: Span,
    is_function: bool,
    /// The part it is written in.
    outer: Option<usize>,
}

/// The parts of a program, and how the types TypeScript infers go from the reads
/// of a search to them.
#[derive(Debug, Default)]
pub(super) struct InferredFlow {
    /// Sorted by file and start, a part before those within it.
    parts: Vec<Part>,
    /// The parts each one's types may come from, of those that a read reaches.
    sources: Vec<Vec<usize>>,
    /// The reads in each part, by their numbers.
    reads: Vec<Vec<usize>>,
    /// Where a part that a read reaches is named: the file and the end of the
    /// name, in their order, and the part.
    names: Vec<(FileId, u32, usize)>,
}

/// Which reads the errors at some places may come of.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Blamed {
    /// The reads of errors that share none with those of another group, each
    /// in order.
    pub(super) groups: Vec<Vec<usize>>,
    /// Whether each error may come of one.
    pub(super) is_explained: bool,
}

/// The walk that takes a program apart.
#[derive(Default)]
struct Walk {
    parts: Vec<Part>,
    /// The part a type goes to, and the one it comes from.
    flows: FxHashSet<(usize, usize)>,
    /// Each name, with the part it is in.
    named: Vec<Name>,
}

struct Name {
    part: usize,
    symbol: SymbolId,
    file: FileId,
    end: u32,
    /// Whether a value is assigned to it there.
    is_assigned: bool,
}

impl InferredFlow {
    /// The flow of the program of `files`, checked by `checker`, of the reads at
    /// `reads`. The program is walked once, and each symbol it names is looked up
    /// once.
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(super) fn of(
        ast: &Ast,
        checker: &mut Checker<'_>,
        files: &Files<'_>,
        reads: &[Span],
    ) -> Result<Self, CompilerFailure> {
        let mut walk = Walk::default();
        let mut roots = Vec::new();
        for root in files.roots() {
            roots.push((files.span(root, root.pos(ast), root.end(ast))?.file, root));
        }
        roots.sort_unstable_by_key(|(file, _)| *file);
        for (_, root) in roots {
            walk.of_module(ast, checker, files, root)?;
        }
        let Walk {
            parts,
            mut flows,
            named,
        } = walk;
        let mut flow = Self {
            sources: parts.iter().map(|_| Vec::new()).collect(),
            reads: parts.iter().map(|_| Vec::new()).collect(),
            names: Vec::new(),
            parts,
        };
        let mut declared: FxHashMap<SymbolId, Option<usize>> = FxHashMap::default();
        for name in named {
            let source = match declared.get(&name.symbol) {
                Some(source) => *source,
                None => {
                    let source = flow.declaring_part(ast, checker, files, name.symbol)?;
                    declared.insert(name.symbol, source);
                    source
                }
            };
            let Some(source) = source else {
                continue;
            };
            flow.names.push((name.file, name.end, source));
            if source != name.part {
                flows.insert((name.part, source));
                if name.is_assigned {
                    flows.insert((source, name.part));
                }
            }
        }
        for (number, read) in reads.iter().enumerate() {
            if let Some(reads) = flow
                .part_at(*read)
                .and_then(|part| flow.reads.get_mut(part))
            {
                reads.push(number);
            }
        }
        flow.keep_flows(flows);
        Ok(flow)
    }

    /// The part that declares `symbol`, where TypeScript infers its type: none
    /// for one of the library's or of a written type.
    fn declaring_part(
        &self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        files: &Files<'_>,
        symbol: SymbolId,
    ) -> Result<Option<usize>, CompilerFailure> {
        let is_alias = checker.sym(symbol).flags.intersects(SymbolFlags::ALIAS);
        let symbol = if is_alias {
            checker.resolve_alias(symbol)
        } else {
            symbol
        };
        if symbol.is_nil() {
            return Ok(None);
        }
        let declaration = checker.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.type_(ast).is_some() {
            return Ok(None);
        }
        let root = get_source_file_of_node(ast, declaration);
        if !files.is_source(root) {
            return Ok(None);
        }
        let span = files.span(root, declaration.pos(ast), declaration.end(ast))?;
        Ok(self.part_at(span))
    }

    /// The innermost part that holds `place`. (As many steps as parts nest.)
    fn part_at(&self, place: Span) -> Option<usize> {
        let after = self
            .parts
            .partition_point(|part| (part.span.file, part.span.start) <= (place.file, place.start));
        let mut at = after.checked_sub(1);
        while let Some(part) = at.and_then(|at| self.parts.get(at)) {
            if part.span.file == place.file && part.span.end >= place.end {
                return at;
            }
            at = part.outer;
        }
        None
    }

    /// Keeps of `flows`, and of the names, those from a part that a read reaches.
    fn keep_flows(&mut self, flows: FxHashSet<(usize, usize)>) {
        let mut goes_to: Vec<Vec<usize>> = self.parts.iter().map(|_| Vec::new()).collect();
        for &(to, from) in &flows {
            if let Some(parts) = goes_to.get_mut(from) {
                parts.push(to);
            }
        }
        let holding = self.reads.iter().enumerate();
        let mut pending: Vec<usize> = holding
            .filter(|(_, reads)| !reads.is_empty())
            .map(|(part, _)| part)
            .collect();
        let mut reached: FxHashSet<usize> = pending.iter().copied().collect();
        while let Some(part) = pending.pop() {
            for &to in goes_to.get(part).into_iter().flatten() {
                if reached.insert(to) {
                    pending.push(to);
                }
            }
        }
        self.names.retain(|(_, _, part)| reached.contains(part));
        self.names.sort_unstable();
        for (to, from) in flows {
            if reached.contains(&from)
                && let Some(sources) = self.sources.get_mut(to)
            {
                sources.push(from);
            }
        }
    }

    /// The reads that errors at `places` may come of. Each part is gone through
    /// once.
    pub(super) fn blamed(&self, places: &[Span]) -> Blamed {
        let mut is_explained = true;
        let mut sets = Sets::of(self.parts.len());
        let mut seen: FxHashSet<usize> = FxHashSet::default();
        for place in places {
            let mut pending = self.named_within(*place);
            if pending.is_empty() {
                pending.extend(self.part_at(*place).filter(|part| self.is_reached(*part)));
            }
            is_explained &= !pending.is_empty();
            // (All of them may give the one error.)
            if let Some((&first, others)) = pending.split_first() {
                for &other in others {
                    sets.join(first, other);
                }
            }
            while let Some(part) = pending.pop() {
                if !seen.insert(part) {
                    continue;
                }
                for &source in self.sources.get(part).into_iter().flatten() {
                    sets.join(part, source);
                    pending.push(source);
                }
            }
        }
        // (In the order of the parts, so in the source's.)
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut group_of: FxHashMap<usize, usize> = FxHashMap::default();
        for (part, reads) in self.reads.iter().enumerate() {
            if reads.is_empty() || !seen.contains(&part) {
                continue;
            }
            let next = groups.len();
            let group = *group_of.entry(sets.set_of(part)).or_insert(next);
            if group == next {
                groups.push(Vec::new());
            }
            if let Some(group) = groups.get_mut(group) {
                group.extend(reads);
            }
        }
        for group in &mut groups {
            group.sort_unstable();
        }
        Blamed {
            groups,
            is_explained,
        }
    }

    /// Whether a read reaches the part `part`.
    fn is_reached(&self, part: usize) -> bool {
        self.reads.get(part).is_some_and(|reads| !reads.is_empty())
            || self.sources.get(part).is_some_and(|from| !from.is_empty())
    }

    /// The parts that a read reaches and that a name within `place` is of; none
    /// where they are too many to be looked at.
    fn named_within(&self, place: Span) -> Vec<usize> {
        let from = self
            .names
            .partition_point(|(file, end, _)| (*file, *end) <= (place.file, place.start));
        let names = self.names.iter().skip(from);
        let within = names.take_while(|(file, end, _)| *file == place.file && *end <= place.end);
        let parts: Vec<usize> = within
            .take(MAX_NAMES.saturating_add(1))
            .map(|(_, _, part)| *part)
            .collect();
        if parts.len() > MAX_NAMES {
            Vec::new()
        } else {
            parts
        }
    }

    /// The reads of the functions that hold none of `places`: the others are of
    /// one that does, or of none.
    pub(super) fn reads_apart_from(&self, places: &[Span]) -> FxHashSet<usize> {
        let mut holding: FxHashSet<usize> = FxHashSet::default();
        for place in places {
            // (An error of a function's call where it is written, `function () {…}()`,
            // starts in it and ends past it: it is one of its own.)
            let start = Span {
                end: place.start.saturating_add(1),
                ..*place
            };
            let mut at = self.part_at(start);
            while let Some(part) = at.filter(|part| holding.insert(*part)) {
                at = self.parts.get(part).and_then(|part| part.outer);
            }
        }
        let mut apart = FxHashSet::default();
        for (part, reads) in self.reads.iter().enumerate() {
            if reads.is_empty() {
                continue;
            }
            let mut at = Some(part);
            while let Some(part) = at.and_then(|at| self.parts.get(at)) {
                if part.is_function {
                    break;
                }
                at = part.outer;
            }
            if at.is_some_and(|function| !holding.contains(&function)) {
                apart.extend(reads);
            }
        }
        apart
    }

    /// The flow of `count` reads, each of a part of its own: an error at a read's
    /// place is that one's.
    #[cfg(test)]
    pub(super) fn of_separate_reads(places: &[Span]) -> Self {
        let part = |&span: &Span| Part {
            span,
            is_function: true,
            outer: None,
        };
        Self {
            parts: places.iter().map(part).collect(),
            sources: places.iter().map(|_| Vec::new()).collect(),
            reads: (0..places.len()).map(|read| vec![read]).collect(),
            names: Vec::new(),
        }
    }
}

impl Walk {
    /// Takes the module `root` apart, in the order of its source.
    fn of_module(
        &mut self,
        ast: &Ast,
        checker: &Checker<'_>,
        files: &Files<'_>,
        root: Node,
    ) -> Result<(), CompilerFailure> {
        let mut pending: Vec<(Node, Option<usize>)> = vec![(root, None)];
        while let Some((node, outer)) = pending.pop() {
            let is_function = is_function_like(ast, node);
            let is_part = is_function
                || node.kind(ast) == SyntaxKind::VariableDeclaration
                || is_class_like(ast, node)
                || is_source_file(ast, node)
                || is_source_file(ast, node.parent(ast));
            let part = if is_part {
                let span = files.span(root, node.pos(ast), node.end(ast))?;
                let part = self.parts.len();
                self.parts.push(Part {
                    span,
                    is_function,
                    outer,
                });
                if let Some(outer) = outer {
                    self.note_nested(ast, node, part, outer);
                }
                Some(part)
            } else {
                outer
            };
            if let Some(part) = part
                && let Some(symbol) = checker
                    .typed_facts()
                    .expression(node)
                    .and_then(|facts| facts.symbol)
            {
                let span = files.span(root, node.pos(ast), node.end(ast))?;
                self.named.push(Name {
                    part,
                    symbol,
                    file: span.file,
                    end: span.end,
                    is_assigned: is_assignment_target(ast, node),
                });
            }
            let from = pending.len();
            node.for_each_child(ast, |child| {
                pending.push((child, part));
                false
            });
            // (The first of them is taken next.)
            if let Some(children) = pending.get_mut(from..) {
                children.sort_unstable_by_key(|(child, _)| std::cmp::Reverse(child.pos(ast)));
            }
        }
        Ok(())
    }

    /// The flows between the part `part`, of `node`, and the part `outer` it is
    /// written in: of a function's inferred result, of a parameter's type that its
    /// place gives it, and of a variable that takes its type of what is stored in
    /// it, or of the loop it is of. (What is declared is named where it is used, a
    /// class's member too.)
    fn note_nested(&mut self, ast: &Ast, node: Node, part: usize, outer: usize) {
        let kind = node.kind(ast);
        if kind == SyntaxKind::VariableDeclaration {
            let initializer = node.initializer(ast);
            if !initializer.is_some()
                || initializer.kind(ast) == SyntaxKind::ArrayLiteralExpression
                    && initializer.elements(ast).is_empty()
            {
                self.flows.insert((part, outer));
            }
            return;
        }
        if kind == SyntaxKind::ClassExpression {
            self.flows.insert((outer, part));
        }
        if !is_function_like(ast, node) {
            return;
        }
        let is_named = kind == SyntaxKind::FunctionDeclaration
            || is_class_like(ast, node.parent(ast)) && kind != SyntaxKind::Constructor;
        if !is_named && !node.type_(ast).is_some() {
            self.flows.insert((outer, part));
        }
        if node
            .parameters(ast)
            .iter()
            .any(|parameter| !parameter.type_(ast).is_some())
        {
            self.flows.insert((part, outer));
        }
    }
}

/// Sets of numbers that are joined.
struct Sets(Vec<usize>);

impl Sets {
    /// Each of `0..count` in a set of its own.
    fn of(count: usize) -> Self {
        Self((0..count).collect())
    }

    /// The number that stands for the set of `one`.
    fn set_of(&mut self, one: usize) -> usize {
        let mut at = one;
        while let Some(&next) = self.0.get(at)
            && next != at
        {
            // (Each step halves the way of the next to ask.)
            let after = self.0.get(next).copied().unwrap_or(next);
            if let Some(slot) = self.0.get_mut(at) {
                *slot = after;
            }
            at = after;
        }
        at
    }

    fn join(&mut self, one: usize, other: usize) {
        let (one, other) = (self.set_of(one), self.set_of(other));
        if let Some(slot) = self.0.get_mut(one) {
            *slot = other;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Blamed, InferredFlow, MAX_NAMES, Part};
    use rustc_hash::FxHashSet;
    use submilli_front_end::{FileId, Span};

    fn span(start: u32, end: u32) -> Span {
        Span {
            file: FileId(1),
            start,
            end,
        }
    }

    /// A module of the functions at 0..20 (which holds another, 5..10), 20..40,
    /// 40..60 and 60..80; reads 0 to 2 in 5..10, 20..40 and 60..80; the types of the
    /// second function's results go to the third.
    fn flow() -> InferredFlow {
        let part = |(start, end, outer): (u32, u32, Option<usize>)| Part {
            span: span(start, end),
            is_function: outer.is_some(),
            outer,
        };
        let parts = [
            (0, 100, None),
            (0, 20, Some(0)),
            (5, 10, Some(1)),
            (20, 40, Some(0)),
            (40, 60, Some(0)),
            (60, 80, Some(0)),
        ];
        let mut flow = InferredFlow {
            parts: parts.into_iter().map(part).collect(),
            sources: vec![Vec::new(); 6],
            reads: vec![vec![], vec![], vec![0], vec![1], vec![], vec![2]],
            names: vec![(FileId(1), 45, 3), (FileId(1), 55, 5), (FileId(1), 50, 4)],
        };
        flow.keep_flows([(4, 3), (4, 5), (3, 1), (1, 2)].into_iter().collect());
        flow
    }

    fn blamed(places: &[Span]) -> Blamed {
        flow().blamed(places)
    }

    #[test]
    fn a_place_is_of_the_innermost_part_that_holds_it() {
        let flow = flow();
        assert_eq!(flow.part_at(span(6, 7)), Some(2));
        // Past a part that is written before it.
        assert_eq!(flow.part_at(span(12, 13)), Some(1));
        assert_eq!(flow.part_at(span(8, 13)), Some(1));
        assert_eq!(flow.part_at(span(85, 90)), Some(0));
        assert_eq!(flow.part_at(span(85, 101)), None);
        let elsewhere = Span {
            file: FileId(2),
            ..span(6, 7)
        };
        assert_eq!(flow.part_at(elsewhere), None);
    }

    #[test]
    fn an_error_is_of_the_reads_whose_types_reach_it() {
        let is_explained = true;
        // Its own part's, and through others.
        let groups = vec![vec![0]];
        assert_eq!(
            blamed(&[span(12, 13)]),
            Blamed {
                groups,
                is_explained
            }
        );
        // What is named within its place alone, or, where nothing is, all its part's.
        let groups = vec![vec![2]];
        assert_eq!(
            blamed(&[span(52, 56)]),
            Blamed {
                groups,
                is_explained
            }
        );
        let groups = vec![vec![0, 1, 2]];
        assert_eq!(
            blamed(&[span(57, 58)]),
            Blamed {
                groups,
                is_explained
            }
        );
        // Two that share none, and two that share one.
        let groups = vec![vec![0], vec![2]];
        assert_eq!(
            blamed(&[span(65, 66), span(6, 7)]),
            Blamed {
                groups,
                is_explained
            }
        );
        let groups = vec![vec![0, 1]];
        assert_eq!(
            blamed(&[span(42, 46), span(6, 7)]),
            Blamed {
                groups,
                is_explained
            }
        );
        // None reaches the module's own statements.
        let none = blamed(&[span(6, 7), span(85, 90)]);
        assert!(!none.is_explained);
        assert_eq!(none.groups, [[0]]);
    }

    #[test]
    fn a_place_of_too_many_names_is_of_its_part() {
        let mut flow = flow();
        flow.names = vec![(FileId(1), 45, 3); MAX_NAMES];
        assert_eq!(flow.blamed(&[span(42, 46)]).groups, [[0, 1]]);
        flow.names.push((FileId(1), 45, 3));
        assert_eq!(flow.blamed(&[span(42, 46)]).groups, [[0, 1, 2]]);
    }

    #[test]
    fn the_reads_of_other_functions_are_apart() {
        let apart = |places: &[Span]| {
            let mut reads: Vec<usize> = flow().reads_apart_from(places).into_iter().collect();
            reads.sort_unstable();
            reads
        };
        assert_eq!(apart(&[]), [0, 1, 2]);
        assert_eq!(apart(&[span(22, 23)]), [0, 2]);
        // An error around the function that holds a read is not in it, but one that
        // starts there is.
        assert_eq!(apart(&[span(12, 13)]), [0, 1, 2]);
        assert_eq!(apart(&[span(22, 45)]), [0, 2]);
        assert_eq!(apart(&[span(6, 7), span(65, 66)]), [1]);
        // A read of no function is never apart.
        let mut top = flow();
        top.reads = vec![vec![0], vec![], vec![], vec![], vec![], vec![1]];
        assert_eq!(top.reads_apart_from(&[]), FxHashSet::from_iter([1]));
    }
}
