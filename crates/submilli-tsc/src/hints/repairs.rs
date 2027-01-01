//! The repairs of the Submilli diagnostics (DIA-004, D-1418,
//! `docs/diagnostics.md`, "Repairs"): each diagnostic of an `STC` code
//! whose repair is an edit of the program gets it as a `Rewrite`, beside
//! the note its rule gives, which says why.
//!
//! The pass runs once, over the finished diagnostics (the rules' and the
//! lowering's): it finds the node each is reported at and writes the edit
//! from the syntax there and from what the checker knows of it. It changes
//! no code, message, span or note, and adds no diagnostic.
//!
//! An edit is offered where it can be written: a diagnostic whose repair
//! depends on what the program is for keeps its note alone (the list of
//! those codes is `NOTE_ONLY` of the tests). An edit of several places
//! close to one another is one `Rewrite` of the text that holds them all
//! ([`Repairs::composite`]), so that it can be applied as it is; a name the
//! repair cannot know is a placeholder, which its label names. Every edit is
//! parsed in the statement it is of before it is offered
//! ([`checked::Checked`]), and a type is written only where each name of it
//! is in scope ([`scope`]).
//!
//! - `modules`: imports, exports and scripts.
//! - `declarations`: variables, functions, enums and patterns.
//! - `classes`: members of classes and interfaces.
//! - `constructs`: a namespace, a generator, evaluated source and other
//!   constructs written another way.
//! - `types`: types as written, type predicates and casts.
//! - `values`: expressions and calls.
//!
//! The work is bounded as the other hints' is (`rank::Work`), by a budget
//! of its own.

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

mod checked;
mod classes;
mod constructs;
mod declarations;
mod modules;
mod reads;
pub(super) mod scope;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
pub(super) mod tests;
mod types;
mod values;

pub(super) use checked::Checked;
pub(super) use types::is_compound;

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use super::rank::{Work, count};
use crate::ast::Ast;
use crate::diagnostic::{Code, Diagnostic, Help, Stc};
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{Checker, Node, SignatureId, SignatureKind, SyntaxKind, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_token_pos_of_node, skip_trivia};
use crate::sources::Files;

/// The work the repairs of one program may do: the nodes and the bytes
/// they read, and the bytes they write.
const WORK: u64 = 20_000_000;

/// The most bytes of the program's text one rewrite replaces, and that it
/// writes: a longer edit is no help to read. One that only removes text is
/// as long as what it removes.
const REWRITTEN: usize = 4096;

/// The most bytes a rewrite of whole lines adds at either end.
const LINE: usize = 200;

/// The work of one question of the checker about a type.
const QUESTION: u64 = 512;

/// The place of one diagnostic.
#[derive(Clone, Copy, Debug)]
pub(super) struct Site<'p> {
    /// The deepest node that holds the diagnostic's span.
    pub(super) node: Node,
    root: Node,
    file: FileId,
    text: &'p str,
    start: usize,
    end: usize,
}

impl<'p> Site<'p> {
    /// The start of the file `root`, of the text `text`.
    pub(super) const fn of_file(root: Node, file: FileId, text: &'p str) -> Self {
        Self {
            node: root,
            root,
            file,
            text,
            start: 0,
            end: 0,
        }
    }
}

/// One edit of the program's text: the bytes from `start` to `end` become
/// `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Edit {
    start: usize,
    end: usize,
    text: String,
}

impl Edit {
    fn new(start: usize, end: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }

    fn insert(at: usize, text: impl Into<String>) -> Self {
        Self::new(at, at, text)
    }

    fn remove(start: usize, end: usize) -> Self {
        Self::new(start, end, "")
    }
}

/// The identifiers of one file, by their text.
type Names<'p> = FxHashMap<&'p str, Vec<Node>>;

/// The state of the repairs of one program.
struct Repairs<'h, 'c, 'p> {
    checker: &'h mut Checker<'c>,
    ast: &'p Ast,
    files: &'h Files<'p>,
    work: Work,
    /// The identifiers of each file, read once.
    names: FxHashMap<Node, Names<'p>>,
    /// Whether each `var` name of a function may be a `let`, by the
    /// function and the name (`declarations`).
    lets: FxHashMap<(Node, &'p str), bool>,
    /// What may change a value in each function, and whether each type
    /// predicate changes nothing, by its declaration (`reads`).
    changes: FxHashMap<Node, std::rc::Rc<[(usize, usize)]>>,
    predicates: FxHashMap<Node, bool>,
    /// Whether a value of each type has a getter (`reads`).
    getters: FxHashMap<TypeId, bool>,
    checked: checked::Checked,
    /// The bytes of the comments and spaces before the nodes that
    /// [`Self::start`] was asked of, which the work takes after each
    /// diagnostic.
    skipped: std::cell::Cell<u64>,
}

/// Adds the repairs of each Submilli diagnostic of `diagnostics`, the
/// finished ones of the program.
///
/// # Errors
///
/// An internal failure when a source of the program has no text.
pub(crate) fn repair(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    diagnostics: &mut [Diagnostic],
) -> Result<(), CompilerFailure> {
    let ast = program.ast();
    let mut by_file: FxHashMap<FileId, Vec<usize>> = FxHashMap::default();
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        if matches!(diagnostic.code, Code::Stc(_)) {
            by_file.entry(diagnostic.span.file).or_default().push(index);
        }
    }
    if by_file.is_empty() {
        return Ok(());
    }
    let mut repairs = Repairs {
        checker: pool.checker(),
        ast,
        files,
        work: Work::new(WORK),
        names: FxHashMap::default(),
        lets: FxHashMap::default(),
        changes: FxHashMap::default(),
        predicates: FxHashMap::default(),
        getters: FxHashMap::default(),
        checked: checked::Checked::new()?,
        skipped: std::cell::Cell::new(0),
    };
    for root in files.roots() {
        let Some(file) = files.file_of(root) else {
            continue;
        };
        let Some(indexes) = by_file.get(&file) else {
            continue;
        };
        // The edits are written at the program's offsets: a source whose
        // text is not the caller's (a `config` module with overrides, a
        // text of the port's markers) gets none.
        let Some(text) = files
            .caller_text(file)
            .filter(|text| FileLike::Source(root).text(ast) == **text)
        else {
            continue;
        };
        let Some(sites) = sites_of(
            ast,
            Site::of_file(root, file, text),
            diagnostics,
            indexes,
            &mut repairs.work,
        ) else {
            return Ok(());
        };
        for (index, site) in sites {
            let Some(diagnostic) = diagnostics.get_mut(index) else {
                continue;
            };
            let Code::Stc(code) = diagnostic.code else {
                continue;
            };
            repairs.checker.begin_query();
            let found = repairs.of(code, diagnostic, site);
            let skipped = repairs.skipped.take();
            repairs.work.spend(skipped);
            // (A repair the budget cut off is none.)
            if repairs.work.spent() {
                return Ok(());
            }
            for help in found {
                if repairs.parses(site, &help) && !diagnostic.help.contains(&help) {
                    diagnostic.help.push(help);
                }
            }
        }
    }
    Ok(())
}

/// The place of each of the diagnostics `indexes` of `diagnostics`, all of
/// the file of `site`, in their order; `None` once the budget is spent.
pub(super) fn sites_of<'p>(
    ast: &Ast,
    site: Site<'p>,
    diagnostics: &[Diagnostic],
    indexes: &[usize],
    work: &mut Work,
) -> Option<Vec<(usize, Site<'p>)>> {
    let mut spans: Vec<(usize, usize, usize)> = indexes
        .iter()
        .filter_map(|&index| {
            let span = diagnostics.get(index)?.span;
            let start = usize::try_from(span.start).ok()?;
            let end = usize::try_from(span.end).ok()?;
            Some((start, end, index))
        })
        .collect();
    spans.sort_unstable();
    let nodes = nodes_holding(ast, site.root, &spans, work)?;
    let mut sites: Vec<_> = spans
        .into_iter()
        .map(|(start, end, index)| {
            let node = nodes.get(&index).copied().unwrap_or(site.root);
            let site = Site {
                node,
                start,
                end,
                ..site
            };
            (index, site)
        })
        .collect();
    sites.sort_unstable_by_key(|(index, _)| *index);
    Some(sites)
}

/// The deepest node of the file `root` that holds each of `spans` (its start,
/// its end and its index, sorted), by the index; none for a span that only the
/// file holds. `None` once the budget is spent.
pub(super) fn nodes_holding(
    ast: &Ast,
    root: Node,
    spans: &[(usize, usize, usize)],
    work: &mut Work,
) -> Option<FxHashMap<usize, Node>> {
    let mut deepest: FxHashMap<usize, Node> = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node != root {
            let (Ok(pos), Ok(end)) = (
                usize::try_from(node.pos(ast)),
                usize::try_from(node.end(ast)),
            ) else {
                continue;
            };
            let first = spans.partition_point(|&(start, _, _)| start < pos);
            let held = spans.get(first..).unwrap_or(&[]);
            let held = held
                .get(..held.partition_point(|&(start, _, _)| start < end))
                .unwrap_or(&[]);
            if !work.charge(count(held.len()).saturating_add(1)) {
                return None;
            }
            if held.is_empty() {
                continue;
            }
            // The nodes that hold a span are a chain met from the
            // outermost: the last is the deepest.
            for (_, stop, index) in held {
                if *stop <= end {
                    deepest.insert(*index, node);
                }
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    Some(deepest)
}

impl<'p> Repairs<'_, '_, 'p> {
    /// The repairs of `diagnostic`, of the code `code`, at `site`.
    fn of(&mut self, code: Stc, diagnostic: &Diagnostic, site: Site<'p>) -> Vec<Help> {
        let one = match code {
            Stc::ImportEquals => self.import_equals(site),
            Stc::ExportEquals => self.export_equals(site),
            Stc::Require => self.require(site),
            Stc::DynamicImport => self.dynamic_import(site),
            Stc::ForgivenPreludeExport => self.forgiven_export(site),
            Stc::DeclareInScript => self.declare_in_script(site),
            Stc::DefaultExport => self.default_export(site),
            Stc::SuppressionDirective => self.directive(site),

            Stc::Namespaces => self.namespace(site),
            Stc::RuntimeEvaluation => self.evaluated(site),
            Stc::Generators => self.generator(site),
            Stc::GenericClosures => self.generic_closure(site),
            Stc::CallFlow => self.called_in_place(site),

            Stc::Decorators => self.decorator(site),
            Stc::Var => self.var(site),
            Stc::AsyncAwait => self.synchronous(site),
            Stc::Using => self.using(site),
            Stc::Overloads => self.overloads(site),
            Stc::ReservedNamespace => self.reserved_name(site),
            Stc::FunctionProperties => self.function_property(site),
            Stc::ArgumentsObject => self.arguments_object(site),
            Stc::EnumForms => self.mixed_enum(site),
            Stc::RequiredInitializer => return self.required_initializer(site),
            Stc::DefiniteAssignmentAssertion => return self.definite_assertion(site),
            Stc::CatchBlockDeclaration => self.catch_block_declaration(site),
            Stc::UnreachableCatch => self.unreachable_catch(site),
            Stc::ArrayHole => self.array_hole(site),
            Stc::RestPatternTarget => self.rest_pattern(site),

            Stc::ClassForm => self.class_form(diagnostic.rule, site),
            Stc::ObjectAccessors => self.object_accessor(site),
            Stc::ConstructorAccessor => self.constructor_accessor(site),
            Stc::OverrideParameters => self.override_parameters(site),
            // (Of a call, the site is a source: the note names the method.)
            Stc::MethodSlotWrite if diagnostic.rule == Some("method-write-by-call") => None,
            Stc::MethodSlotWrite => self.method_slot(site),
            Stc::ThisOutsideClass => self.this_parameter(site),
            Stc::InterfaceMerging => self.merged_interface(site),
            Stc::StaticFieldInit => return self.static_field(site),
            Stc::ToStringShape => self.to_string_method(site),
            Stc::SetterOnlyRead => self.setter_only(site),

            Stc::Symbols => self.symbol_brand(site),
            Stc::ConstructSignatures => self.construct_signature(site),
            Stc::TupleRest => self.tuple_rest(site),
            Stc::VoidPosition => self.void_position(site),
            Stc::AnyBan => self.any(site),
            Stc::GenericLimits => self.typeof_parameter(site),
            Stc::UserPredicate | Stc::GuardFalseBranch | Stc::AssertionPredicate => {
                return self.predicate(site);
            }
            Stc::InferredGuard => self.inferred_guard(site),
            Stc::CastWriteTarget => self.cast_target(site),
            Stc::RecordKeys => self.record_keys(site),
            Stc::TupleMutators => self.tuple_mutator(site),
            Stc::UpdateWrite => self.update_write(site),
            Stc::GenericCopy => self.generic_copy(site),
            Stc::HostGeneric => self.host_generic(site),

            Stc::Delete => self.delete(site),
            Stc::DeleteOff => self.delete_off(site),
            Stc::BuiltinNamespaceWrite => self.namespace_write(site),
            Stc::SpreadPositionShift => self.spread_position(site),
            Stc::IntrinsicAsValue | Stc::ClassValues => self.wrapped(site),
            Stc::CheckerOnlyName => self.absent_global(site),
            Stc::ArrayLengthConstructor => self.array_constructor(site),
            Stc::ArrayFromArrayLike => self.array_from(site),
            Stc::StoredMissingRead => self.stored_read(site),
            Stc::ThrowOfNoError => self.thrown(site),
            Stc::InvalidTemplateEscape => self.template_escape(site),
            Stc::TaggedTemplates => self.tagged_template(site),
            Stc::LooseNullishEquality => self.nullish_equality(site),
            Stc::RelationalKinds => self.relational(site),
            Stc::UnaryKind => self.unary(site),
            Stc::UnionMemberWrite => self.union_write(site),
            Stc::UnstableNarrowing => self.unstable_narrowing(site),
            Stc::FlatStaticType => self.flat_depth(site),
            Stc::RegexFeatures => self.regex(site),
            Stc::PrototypeMutation => self.prototype(site),
            Stc::ConcatArrayElement => self.concat_element(site),
            Stc::TupleElementOrder => self.tuple_order(site),
            Stc::SpreadBuiltIn => self.spread_built_in(site),
            Stc::ObjectAssignMember => self.object_assign(site),

            Stc::NotLowered => self.not_lowered(site),

            // (Each has its note alone: `NOTE_ONLY` of the tests.)
            Stc::InternalFailure
            | Stc::CompilerLimit
            | Stc::SplitSurrogatePair
            | Stc::TypeOnlyPackageImport
            | Stc::CircularImport
            | Stc::GenericFunctionValue
            | Stc::CircularPatternRead
            | Stc::Labels
            | Stc::NestedClasses
            | Stc::Intersections
            | Stc::InstantiatedTupleRest
            | Stc::GenericUpdateKind
            | Stc::GenericArithmeticKind
            | Stc::FunctionType
            | Stc::SharedTypeParameter
            | Stc::BrandedMemberWrite
            | Stc::NarrowedThisWrite
            | Stc::ErasedCast
            | Stc::UntestedCast
            | Stc::LiteralAbsentMember
            | Stc::OptionalInheritedMember
            | Stc::ComputedKeyOverMember
            | Stc::RecordOverMember => None,
        };
        one.into_iter().collect()
    }

    /// The offset of the first token of `node`.
    fn start(&self, node: Node) -> usize {
        let root = crate::ast::get_source_file_of_node(self.ast, node);
        let start =
            usize::try_from(get_token_pos_of_node(self.ast, node, root, false)).unwrap_or(0);
        let full = usize::try_from(node.pos(self.ast)).unwrap_or(0);
        self.skipped.set(
            self.skipped
                .get()
                .saturating_add(count(start.saturating_sub(full))),
        );
        start
    }

    /// The offset of the end of `node`.
    fn end(&self, node: Node) -> usize {
        usize::try_from(node.end(self.ast)).unwrap_or(0)
    }

    /// The text of `node` as written, from its first token, where a repair
    /// may repeat it.
    fn source(&mut self, site: Site<'p>, node: Node) -> Option<&'p str> {
        self.part(site, self.start(node), self.end(node))
    }

    /// The text of the file from `start` to `end`, where a repair may
    /// repeat it.
    fn part(&mut self, site: Site<'p>, start: usize, end: usize) -> Option<&'p str> {
        let length = end.checked_sub(start)?;
        if length > REWRITTEN || !self.work.charge_each(length, 1) {
            return None;
        }
        site.text.get(start..end)
    }

    /// The offset of the token after `at`.
    fn token_after(&mut self, site: Site<'p>, at: usize) -> usize {
        let after = i32::try_from(at)
            .ok()
            .and_then(|at| usize::try_from(skip_trivia(site.text, at)).ok())
            .unwrap_or(at);
        self.work.spend(count(after.saturating_sub(at)));
        after
    }

    /// The offset of the first byte after `at` that is no space or line's
    /// end: a comment there stays.
    fn space_after(&mut self, site: Site<'p>, at: usize) -> usize {
        let rest = site.text.get(at..).unwrap_or_default();
        let space = rest.len().saturating_sub(rest.trim_start().len());
        self.work.spend(count(space));
        at.saturating_add(space)
    }

    /// The rewrite of the bytes from `start` to `end`, whose text joins none
    /// of its tokens to one beside it.
    fn rewrite(
        &self,
        site: Site<'p>,
        start: usize,
        end: usize,
        text: impl Into<String>,
        label: impl Into<String>,
    ) -> Option<Help> {
        let mut text = text.into();
        let before = site
            .text
            .get(..start)
            .and_then(|text| text.chars().next_back());
        let after = site.text.get(end..).and_then(|text| text.chars().next());
        if is_joined(before, text.chars().next().or(after)) {
            text = format!(" {text}");
        }
        if is_joined(text.chars().next_back(), after) {
            text.push(' ');
        }
        if text.len() > REWRITTEN || !text.is_empty() && end.saturating_sub(start) > REWRITTEN {
            return None;
        }
        Some(Help::Rewrite {
            span: Span::new(
                site.file,
                u32::try_from(start).ok()?,
                u32::try_from(end).ok()?,
            )
            .ok()?,
            replacement: text,
            label: label.into(),
        })
    }

    /// The rewrite of `node` as `text`.
    fn replace(
        &self,
        site: Site<'p>,
        node: Node,
        text: impl Into<String>,
        label: impl Into<String>,
    ) -> Option<Help> {
        self.rewrite(site, self.start(node), self.end(node), text, label)
    }

    /// The rewrite that makes `edits`, of the text from the first one's
    /// start to the last one's end; `None` where two overlap or the text is
    /// longer than [`REWRITTEN`]. Those of one offset are in the order given,
    /// an insertion before what replaces the text there.
    fn composite(
        &mut self,
        site: Site<'p>,
        mut edits: Vec<Edit>,
        label: impl Into<String>,
    ) -> Option<Help> {
        edits.sort_by_key(|edit| (edit.start, edit.end));
        let start = edits.first()?.start;
        let end = edits.last()?.end;
        // (Before the text is read: a repair of a long function is asked
        // for at each of its places.)
        if end.checked_sub(start)? > REWRITTEN {
            return None;
        }
        let mut text = String::new();
        let mut at = start;
        for edit in edits {
            text.push_str(self.part(site, at, edit.start)?);
            text.push_str(&edit.text);
            at = edit.end;
        }
        self.rewrite(site, start, end, text, label)
    }

    /// [`Self::composite`] of the whole lines the edits are in, where they
    /// are short enough: a program's text cut inside a line is hard to read.
    fn lines(
        &mut self,
        site: Site<'p>,
        mut edits: Vec<Edit>,
        label: impl Into<String>,
    ) -> Option<Help> {
        let start = edits.iter().map(|edit| edit.start).min()?;
        let end = edits.iter().map(|edit| edit.end).max()?;
        if let Some(before) = self.part(site, start.saturating_sub(LINE), start) {
            let line = before
                .rfind('\n')
                .and_then(|found| before.get(found.checked_add(1)?..));
            // (The file's first line has no `\n` before it.)
            let line = line.or_else(|| (start <= LINE).then_some(before));
            if let Some(line) = line {
                edits.push(Edit::insert(
                    start.saturating_sub(line.trim_start().len()),
                    "",
                ));
            }
        }
        let until = end.saturating_add(LINE).min(site.text.len());
        if let Some(after) = self.part(site, end, until) {
            let line = match after.find('\n') {
                Some(found) => after.get(..found),
                None => (until == site.text.len()).then_some(after),
            };
            if let Some(line) = line {
                edits.push(Edit::insert(end.saturating_add(line.trim_end().len()), ""));
            }
        }
        self.composite(site, edits, label)
    }

    /// The nearest of `node` and the nodes around it for which `is` holds.
    fn around(&mut self, node: Node, is: impl Fn(SyntaxKind) -> bool) -> Option<Node> {
        let ast = self.ast;
        let mut at = node;
        while at.is_some() {
            if !self.work.charge(1) {
                return None;
            }
            if is(at.kind(ast)) {
                return Some(at);
            }
            at = at.parent(ast);
        }
        None
    }

    /// The nearest node around `node` of the kind `kind`, or itself.
    fn around_kind(&mut self, node: Node, kind: SyntaxKind) -> Option<Node> {
        self.around(node, |found| found == kind)
    }

    /// The nodes of `within`, itself first, without what is inside a node
    /// `skips` holds of; `None` once the budget is spent.
    fn nodes_within(&mut self, within: Node, skips: impl Fn(Node) -> bool) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut found = Vec::new();
        if within.is_nil() {
            return Some(found);
        }
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![within];
        while let Some(node) = stack.pop() {
            if !self.work.charge(1) {
                return None;
            }
            found.push(node);
            if node != within && skips(node) {
                continue;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        Some(found)
    }

    /// The identifiers of the text `name` in the file of `site`; `None`
    /// once the budget is spent.
    fn named(&mut self, site: Site<'p>, name: &str) -> Option<Vec<Node>> {
        let ast = self.ast;
        if !self.names.contains_key(&site.root) {
            let mut names: Names<'p> = FxHashMap::default();
            for node in self.nodes_within(site.root, |_| false)? {
                if node.kind(ast) == SyntaxKind::Identifier {
                    names.entry(node.text(ast)).or_default().push(node);
                }
            }
            self.names.insert(site.root, names);
        }
        let found = self
            .names
            .get(&site.root)
            .and_then(|names| names.get(name))
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.work
            .charge_each(found.len(), 1)
            .then(|| found.to_vec())
    }

    /// Whether the identifier `node` names a member rather than a value or
    /// a type in scope (`o.name`, `{ name: 1 }`, a member's declaration).
    fn is_member_name(&self, node: Node) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::EnumMember => parent.name(ast) == node,
            SyntaxKind::QualifiedName => parent.right(ast) == node,
            SyntaxKind::BindingElement => parent.property_name(ast) == node,
            _ => false,
        }
    }

    /// A value of the type `ty` as a program writes it: `0`, `""`,
    /// `false` or `0n`, the first the type takes.
    fn value_of(&mut self, ty: TypeId) -> Option<&'static str> {
        if !super::definite::may_take_a_literal(self.checker, ty) {
            return None;
        }
        let candidates = [
            (
                self.checker
                    .get_number_literal_type(crate::jsnum::Number(0.0)),
                "0",
            ),
            (self.checker.get_string_literal_type(""), "\"\""),
            (self.checker.regular_false_type, "false"),
            (
                self.checker
                    .get_big_int_literal_type(crate::jsnum::PseudoBigInt::new("0", false)),
                "0n",
            ),
        ];
        for (value, text) in candidates {
            if !self.work.charge(QUESTION) {
                return None;
            }
            if self.checker.is_type_assignable_in_profile(value, ty) {
                return Some(text);
            }
        }
        None
    }

    /// The value and the label of an initial value of the type written
    /// `written`: one it takes, else the placeholder `value`.
    fn initial(&mut self, written: Node) -> (&'static str, String) {
        let ty = self.checker.get_type_from_type_node(written);
        match self.value_of(ty) {
            Some(text) => (
                text,
                format!(
                    "give it the initial value {text_code}",
                    text_code = crate::quoting::code(&text)
                ),
            ),
            None => (
                "value",
                "give it an initial value (replace `value` with it)".to_string(),
            ),
        }
    }

    /// The type `ty` as text a program may write at `at`
    /// ([`scope::written_type`]).
    fn type_text(&mut self, ty: TypeId, at: Node) -> Option<String> {
        scope::written_type(self.checker, &mut self.work, ty, at)
    }

    /// `base`, or `base2` and on: the first that no identifier of the file
    /// is.
    fn free_name(&mut self, site: Site<'p>, base: &str) -> Option<String> {
        for number in 1..=9 {
            let name = if number == 1 {
                base.to_string()
            } else {
                format!("{base}{number}")
            };
            if self.named(site, &name)?.is_empty() {
                return Some(name);
            }
        }
        None
    }

    /// Whether a variable or a type of the file, not a member alone, has the
    /// name `name`.
    fn is_taken(&mut self, site: Site<'p>, name: &str) -> Option<bool> {
        Some(
            self.named(site, name)?
                .into_iter()
                .any(|node| !self.is_member_name(node)),
        )
    }

    /// Whether the statement `node` is one of a list, where it may become a
    /// declaration or several statements.
    fn is_listed(&self, node: Node) -> bool {
        matches!(
            node.parent(self.ast).kind(self.ast),
            SyntaxKind::SourceFile
                | SyntaxKind::Block
                | SyntaxKind::ModuleBlock
                | SyntaxKind::CaseClause
                | SyntaxKind::DefaultClause
        )
    }

    /// The one signature of the kind `kind` the value `node` has.
    fn only_signature(&mut self, node: Node, kind: SignatureKind) -> Option<SignatureId> {
        if !self.work.charge(QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(node);
        let signatures = self.checker.get_signatures_of_type(ty, kind);
        match signatures.as_ref() {
            &[signature] => Some(signature),
            _ => None,
        }
    }

    /// The function `(a: A, b: B) => <before>(a, b)`, whose parameters are
    /// the ones `signature` requires; `None` where it has a rest parameter,
    /// type parameters or a type no program writes shortly at `at`.
    fn arrow(&mut self, at: Node, signature: SignatureId, call: &str) -> Option<String> {
        if self.checker.signature_has_rest_parameter(signature)
            || !self.checker.sig(signature).type_parameters.is_empty()
        {
            return None;
        }
        let required = self.checker.get_min_argument_count(signature);
        let mut parameters = Vec::new();
        let mut arguments = Vec::new();
        for position in 0..required {
            let name = self
                .checker
                .get_parameter_name_at_position(signature, position);
            let ty = self.checker.get_type_at_position(signature, position);
            let ty = self.type_text(ty, at)?;
            // (A parameter of a name the call reads would hide it.)
            let is_read = call
                .split(|c: char| !is_name_char(c))
                .any(|word| word == name);
            let name = if is_read {
                format!("{name}Value")
            } else {
                name
            };
            parameters.push(format!("{name}: {ty}"));
            arguments.push(name);
        }
        Some(format!(
            "({}) => {call}({})",
            parameters.join(", "),
            arguments.join(", ")
        ))
    }

    /// The function-like node around `node` whose body holds it, or the
    /// file.
    fn function_around(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        self.around(node.parent(ast), |kind| {
            is_function(kind) || kind == SyntaxKind::SourceFile
        })
    }

    /// The offset of the `)` that closes the parameters of `function`.
    fn parameters_end(&mut self, site: Site<'p>, function: Node) -> Option<usize> {
        let close = super::parameters_close(self.ast, site.root, function)?;
        self.work
            .spend(count(close.saturating_sub(self.start(function))));
        Some(close)
    }
}

/// Whether a node of the kind `kind` is a function with a body of its own.
fn is_function(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::ClassStaticBlockDeclaration
    )
}

/// Whether `c` is a character of an identifier or a number.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | '\\' | '\u{200c}' | '\u{200d}')
}

/// Whether the characters `before` and `after`, one beside the other, are of
/// one token or start a comment.
fn is_joined(before: Option<char>, after: Option<char>) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    is_name_char(before) && is_name_char(after)
        || matches!(
            (before, after),
            ('+', '+') | ('-', '-') | ('/', '/' | '*') | ('<', '!')
        )
}

/// The indentation of the line `at` is on; none where the line is longer
/// than [`LINE`] before it.
fn indent(text: &str, at: usize) -> &str {
    let Some(before) = text.get(at.saturating_sub(LINE)..at) else {
        return "";
    };
    let line = match before.rfind('\n') {
        Some(found) => found.saturating_add(1),
        None if at <= LINE => 0,
        None => return "",
    };
    let line = before.get(line..).unwrap_or_default();
    let width = line.len().saturating_sub(line.trim_start().len());
    line.get(..width).unwrap_or_default()
}
