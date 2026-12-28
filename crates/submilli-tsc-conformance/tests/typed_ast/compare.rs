//! The comparison of one case: each entry of the `.types` the pin's checker
//! writes for the program is paired with our expression of the same text on
//! the same line, their types compared (`normalize`), and the lines of the
//! two sides' errors agree or not. Copied from upstream's TypeScript
//! conformance runner (`crates/conformance/tests/typescript.rs` of
//! submilli-runtime at `4df3e80e`): the report, the pairing
//! (`compare_types`, `entries_by_line` with its claims, bindings and
//! assignments) and the agreement of error lines. Ours differs where the
//! inputs do: the baseline is the type writer's results, not a `.types`
//! file read back, `tsc`'s errors are the oracle's diagnostics, and no
//! error of ours is set apart as one about a feature we lack (a case the
//! lowering refuses is counted, not compared).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use submilli_front_end::syntax::BinOp;
use submilli_front_end::{
    Diagnostic, ExprId, FileId, Intrinsic, Member, PostfixTarget, Severity, Span, StmtId, Type,
    TypedAst, TypedExpr, TypedExprKind, TypedStmtKind,
};
use submilli_tsc_conformance::baseline::type_symbol::TypeWriterResult;

use super::corpus::{CaseText, Place};
use super::normalize::{collapse_whitespace, is_identifier, is_literal, same_type};
use super::triage;
use super::typed_reachability;

/// A line of a case: its file and its 1-based number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Line {
    file: FileId,
    number: usize,
}

/// The files of a case, in which a span has its text and its line.
pub(super) struct CaseLines<'a> {
    text: CaseText<'a>,
    lines: BTreeMap<FileId, Lines>,
}

impl<'a> CaseLines<'a> {
    pub(super) fn of(text: CaseText<'a>) -> Self {
        let lines = text
            .files
            .iter()
            .map(|(file, source)| (*file, Lines::of(source)))
            .collect();
        CaseLines { text, lines }
    }

    /// Whether one of `diagnostics` is an error in a file of the case.
    pub(super) fn has_error<'d>(
        &self,
        mut diagnostics: impl Iterator<Item = &'d Diagnostic>,
    ) -> bool {
        diagnostics.any(|diagnostic| error_line(self, diagnostic).is_some())
    }

    /// The source text of `span`; none of an empty one, or of a span in no
    /// file of the case.
    fn text_of(&self, span: Span) -> Option<&'a str> {
        let source = self.text.files.get(&span.file)?;
        let (start, end) = (span.start as usize, span.end as usize);
        (start < end).then(|| source.get(start..end)).flatten()
    }

    /// The line `span` starts on; none of a span in no file of the case (a
    /// declaration file's of the global scope).
    fn line_of(&self, span: Span) -> Option<Line> {
        let lines = self.lines.get(&span.file)?;
        Some(Line {
            file: span.file,
            number: lines.line_of(span.start as usize),
        })
    }
}

/// An error `tsc` reports: the oracle's, at its line of the case.
pub(super) struct BaselineError {
    line: Line,
    code: i32,
    message: String,
}

/// The case's comparison: `typed` and `ours` are the front end's tree and
/// diagnostics, `results` and `tsc` the type writer's results of each file
/// and the oracle's diagnostics with their codes, all of `text`.
pub(super) fn compare_case(
    text: &CaseLines<'_>,
    typed: &TypedAst,
    ours: &[Diagnostic],
    results: &[(FileId, Vec<TypeWriterResult>)],
    tsc: &[(i32, Diagnostic)],
) -> Report {
    let baseline = baseline_entries(results);
    let ours_by_line = entries_by_line(typed, text);
    let our_errors = errors_by_line(text, ours.iter());
    let tsc_errors = baseline_errors(text, tsc);
    let agreed_lines = agreed_lines(&tsc_errors, &our_errors);
    let our_error_lines: BTreeSet<Line> = our_errors.keys().copied().collect();
    let (compared, type_divergences) = compare_types(
        &baseline,
        &ours_by_line,
        &our_error_lines,
        &agreed_lines,
        !tsc_errors.is_empty(),
        !our_errors.is_empty(),
    );
    let (missed_errors, extra_errors) = compare_errors(tsc_errors, &our_errors, &agreed_lines);
    Report {
        names: text.text.names.to_vec(),
        baseline_entries: baseline.values().map(Vec::len).sum(),
        compared,
        type_divergences,
        missed_errors,
        extra_errors,
    }
}

/// The type writer's entries, keyed by the line they start on, in the
/// writer's order.
fn baseline_entries(results: &[(FileId, Vec<TypeWriterResult>)]) -> EntriesByLine {
    let mut entries = EntriesByLine::new();
    let of_files = results
        .iter()
        .flat_map(|(file, results)| results.iter().map(|result| (*file, result)));
    for (file, result) in of_files {
        let number = usize::try_from(result.line).map_or(0, |line| line + 1);
        let line = Line { file, number };
        entries.entry(line).or_default().push(Entry {
            text: collapse_whitespace(&result.source_text),
            ty: result.typ.clone(),
            slot: false,
        });
    }
    entries
}

/// `tsc`'s errors in the case, the first of each line.
fn baseline_errors(text: &CaseLines<'_>, tsc: &[(i32, Diagnostic)]) -> Vec<BaselineError> {
    let mut errors: Vec<BaselineError> = Vec::new();
    for (code, diagnostic) in tsc {
        let Some(line) = error_line(text, diagnostic) else {
            continue;
        };
        if errors.iter().any(|e| e.line == line) {
            continue;
        }
        errors.push(BaselineError {
            line,
            code: *code,
            message: diagnostic.message.clone(),
        });
    }
    errors
}

/// Our errors in the case, the first of each line.
fn errors_by_line<'d>(
    text: &CaseLines<'_>,
    diagnostics: impl Iterator<Item = &'d Diagnostic>,
) -> BTreeMap<Line, String> {
    let mut errors = BTreeMap::new();
    for diagnostic in diagnostics {
        if let Some(line) = error_line(text, diagnostic) {
            errors
                .entry(line)
                .or_insert_with(|| diagnostic.message.clone());
        }
    }
    errors
}

/// The line of an error in a file of the case: one in a declaration file of
/// the global scope, or of no file, is on no line of the case.
fn error_line(text: &CaseLines<'_>, diagnostic: &Diagnostic) -> Option<Line> {
    (diagnostic.severity == Severity::Error)
        .then(|| text.line_of(diagnostic.span))
        .flatten()
}

/// Everything one case disagrees with `tsc` about.
pub(super) struct Report {
    /// The names of the case's files, by id (`CaseText::names`).
    names: Vec<String>,
    baseline_entries: usize,
    /// How many `tsc` entries were compared.
    compared: usize,
    type_divergences: Vec<TypeDivergence>,
    /// `tsc`'s errors that none of ours agrees with.
    missed_errors: Vec<BaselineError>,
    /// Our errors on lines where `tsc` reports none.
    extra_errors: Vec<ExtraError>,
}

impl Report {
    /// A report of `compared` of `baseline_entries` entries and no
    /// divergence.
    #[cfg(test)]
    pub(super) fn of_counts(baseline_entries: usize, compared: usize) -> Self {
        Report {
            names: Vec::new(),
            baseline_entries,
            compared,
            type_divergences: Vec::new(),
            missed_errors: Vec::new(),
            extra_errors: Vec::new(),
        }
    }

    /// `line` as the committed files name it.
    fn place(&self, line: Line) -> Place {
        Place::of(&self.names, line.file, line.number)
    }

    pub(super) fn render(&self) -> String {
        let mut out = format!(
            "types: {} of {} tsc entries compared, {} differ\n",
            self.compared,
            self.baseline_entries,
            self.type_divergences.len(),
        );
        for d in &self.type_divergences {
            let _ = write!(
                out,
                "\nline {}: {}\n  tsc:  {}\n  ours: {}\n",
                self.place(d.line),
                d.text,
                d.tsc,
                d.ours
            );
        }
        if !self.missed_errors.is_empty() || !self.extra_errors.is_empty() {
            out.push_str("\nerrors:\n");
        }
        for e in &self.missed_errors {
            let _ = writeln!(
                out,
                "line {}: tsc TS{}: {} (we accept)",
                self.place(e.line),
                e.code,
                e.message
            );
        }
        for e in &self.extra_errors {
            let _ = writeln!(
                out,
                "line {}: ours: {} (tsc accepts)",
                self.place(e.line),
                e.message
            );
        }
        out
    }

    /// The baseline's entries, those compared, those that differ, `tsc`'s
    /// error lines none of ours agrees with, and ours `tsc` does not share.
    pub(super) fn totals(&self) -> (usize, usize, usize, usize, usize) {
        (
            self.baseline_entries,
            self.compared,
            self.type_divergences.len(),
            self.missed_errors.len(),
            self.extra_errors.len(),
        )
    }

    /// Each divergence, with what diverges: the types of an expression, or
    /// an error.
    pub(super) fn subjects(&self) -> Vec<(triage::Divergence, triage::Subject)> {
        let types = self.type_divergences.iter().map(|d| {
            (
                (self.place(d.line), triage::Kind::Type),
                triage::Subject::Type {
                    text: d.text.clone(),
                    tsc: d.tsc.clone(),
                    ours: d.ours.clone(),
                },
            )
        });
        let missed = self.missed_errors.iter().map(|m| {
            (
                (self.place(m.line), triage::Kind::Missed),
                triage::Subject::Error(format!("TS{}: {}", m.code, m.message)),
            )
        });
        let extra = self.extra_errors.iter().map(|e| {
            (
                (self.place(e.line), triage::Kind::Extra),
                triage::Subject::Error(e.message.clone()),
            )
        });
        types.chain(missed).chain(extra).collect()
    }
}

struct ExtraError {
    line: Line,
    message: String,
}

struct TypeDivergence {
    line: Line,
    text: String,
    tsc: String,
    ours: String,
}

/// An expression's (whitespace-collapsed) source text and its rendered type.
pub(super) struct Entry {
    pub(super) text: String,
    pub(super) ty: String,
    /// Ours only: a binding of the slot of a `let` declared without an
    /// initializer (`uninitialized_slots`).
    pub(super) slot: bool,
}

/// Entries keyed by the line they start on, in source order.
pub(super) type EntriesByLine = BTreeMap<Line, Vec<Entry>>;

/// How many `tsc` entries were compared, and those whose type differs from
/// ours.
///
/// Skips a pair where a side's type is its error recovery, which says nothing about
/// inference: ours holding `<error>` on a line where we report an error (the error
/// is recorded already), `tsc`'s `any` on a line where the two errors agree, and
/// (ours) our `<error>` where `tsc` prints its error type, `any`, in a program
/// `tsc` reports an error in, and a placeholder of ours in a program we report
/// an error in.
fn compare_types(
    baseline: &EntriesByLine,
    ours: &EntriesByLine,
    our_error_lines: &BTreeSet<Line>,
    agreed_lines: &BTreeSet<Line>,
    tsc_has_errors: bool,
    ours_has_errors: bool,
) -> (usize, Vec<TypeDivergence>) {
    let error_type = Type::Error.to_string();
    let is_recovery = |line: &Line, text: &str, tsc_ty: &str, our_ty: &str| {
        (our_ty.contains(&error_type) && our_error_lines.contains(line))
            || (tsc_ty == "any" && agreed_lines.contains(line))
            || recovered(ours_has_errors, tsc_has_errors, text, tsc_ty, our_ty)
    };
    let mut compared = 0;
    let mut divergences = Vec::new();
    for (line, entries) in baseline {
        let ours_on_line = ours.get(line).map_or(&[][..], Vec::as_slice);
        for (text, tsc_types) in group_by_text(entries) {
            if is_literal(text) {
                continue;
            }
            let our_types: Vec<(&str, bool)> = ours_on_line
                .iter()
                .filter(|entry| entry.text == text)
                .map(|entry| (entry.ty.as_str(), entry.slot))
                .collect();
            // Pair occurrences in order only when both sides saw the same number of
            // them; otherwise a declaration name or a rewritten token would shift
            // every pairing after it.
            if our_types.len() != tsc_types.len() {
                continue;
            }
            for (tsc_ty, (our_ty, slot)) in tsc_types.into_iter().zip(our_types) {
                if is_recovery(line, text, tsc_ty, our_ty) {
                    continue;
                }
                compared += 1;
                // (Ours.) A slot of a `let` with no initializer is `T |
                // undefined` where `tsc` types the binding `T`
                // (`uninitialized_slots`).
                let same = same_type(text, tsc_ty, our_ty)
                    || slot && same_type(text, &format!("({tsc_ty}) | undefined"), our_ty);
                if !same {
                    divergences.push(TypeDivergence {
                        line: *line,
                        text: text.to_string(),
                        tsc: tsc_ty.to_string(),
                        ours: our_ty.to_string(),
                    });
                }
            }
        }
    }
    (compared, divergences)
}

/// The lines where our error agrees with `tsc`'s: both reject the line.
fn agreed_lines(
    tsc_errors: &[BaselineError],
    our_errors: &BTreeMap<Line, String>,
) -> BTreeSet<Line> {
    tsc_errors
        .iter()
        .filter(|e| our_errors.contains_key(&e.line))
        .map(|e| e.line)
        .collect()
}

/// `tsc`'s errors that none of ours agrees with, and ours that agree with none of
/// `tsc`'s. Ours agrees with an error `tsc` reports on the same line.
fn compare_errors(
    tsc_errors: Vec<BaselineError>,
    our_errors: &BTreeMap<Line, String>,
    agreed: &BTreeSet<Line>,
) -> (Vec<BaselineError>, Vec<ExtraError>) {
    let extra = our_errors
        .iter()
        .filter(|(line, _)| !agreed.contains(line))
        .map(|(&line, message)| ExtraError {
            line,
            message: message.clone(),
        })
        .collect();
    let missed = tsc_errors
        .into_iter()
        .filter(|e| !agreed.contains(&e.line))
        .collect();
    (missed, extra)
}

/// Our type for every expression and every name a declaration or assignment
/// binds.
fn entries_by_line(typed: &TypedAst, case: &CaseLines<'_>) -> EntriesByLine {
    let reachable = typed_reachability::Reachable::collect(typed);
    let mut slots = uninitialized_slots(typed);
    slots.extend(initialized_parameters(typed));
    let conversions = implicit_string_conversion_nodes(typed);
    let expressions = (0..typed.exprs_len()).filter_map(|i| {
        let id = ExprId(tree_id(i));
        // Incoming ABI reads initialize parameters; they are not authored reads.
        if typed.parameter_inputs.contains(&id) || conversions.contains(&id) {
            return None;
        }
        let e = typed.try_expr(id).unwrap();
        if is_union_call_signature_cast(typed, e) {
            return None;
        }
        let text = case.text_of(e.span)?;
        let retained = reachable.expressions.contains(&id);
        // (Ours.) A piece the lowering writes at a construct's span is none
        // of the source's expressions, nor is a literal it writes where the
        // source wrote none (a key an object literal's member is written
        // under, a default's `undefined`), nor a tagged template's strings,
        // at the span of the template `tsc` types as a `string`.
        if reachable.inner.contains(&id)
            || is_synthesized_literal(&e.kind, text)
            || matches!(e.kind, TypedExprKind::TemplateObject { .. })
        {
            return None;
        }
        let claim = if retained && is_semantic_reference_cast(typed, e, text) {
            Claim::SemanticReference(i)
        } else {
            Claim::of(&e.kind, i, text, retained)?
        };
        // A read the typechecker widened where it may find no value has its
        // written type, as tsc reports it.
        Some((e.span, text, claim, typed.written_type(id).unwrap().clone()))
    });
    let names = bindings(typed, &reachable)
        .into_iter()
        .filter_map(|(span, ty, retained)| {
            Some((span, case.text_of(span)?, Claim::Binding(retained), ty))
        });
    let assignments = assignment_statements(typed, &reachable)
        .into_iter()
        .filter_map(|(span, ty)| Some((span, case.text_of(span)?, Claim::AssignedValue, ty)));
    let mut nodes: Vec<(Span, &str, Claim, Type)> =
        expressions.chain(names).chain(assignments).collect();
    nodes.sort_by_key(|(span, _, claim, _)| {
        (span.file, span.start, Reverse(span.end), Reverse(*claim))
    });
    nodes.dedup_by(|a, b| a.0 == b.0);

    let mut by_line = EntriesByLine::new();
    for (span, text, _, ty) in nodes {
        let Some(line) = case.line_of(span) else {
            continue;
        };
        by_line.entry(line).or_default().push(Entry {
            text: collapse_whitespace(text),
            ty: ty.to_string(),
            slot: slots.contains(&span),
        });
    }
    by_line
}

/// (Ours.) A literal of the tree at a span whose text is not that literal:
/// one the lowering writes.
fn is_synthesized_literal(kind: &TypedExprKind, text: &str) -> bool {
    match kind {
        TypedExprKind::Number(_) | TypedExprKind::BigInt(_) | TypedExprKind::String(_) => {
            !is_literal(text) && !text.starts_with('`')
        }
        TypedExprKind::Boolean(_) => !matches!(text, "true" | "false"),
        TypedExprKind::Null => text != "null",
        TypedExprKind::Undefined => text != "undefined",
        _ => false,
    }
}

/// Implicit property-key/interpolation conversions share their operand's
/// span, as an operand's hold to its primitive does (ours). Compare the
/// authored operand, not its generated string wrapper or default radix. A written `String(x)` / `x.toString()` has a distinct call span.
fn implicit_string_conversion_nodes(typed: &TypedAst) -> BTreeSet<ExprId> {
    let mut generated = BTreeSet::new();
    for i in 0..typed.exprs_len() {
        let id = ExprId(tree_id(i));
        let expr = typed.try_expr(id).unwrap();
        match &expr.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::ToString,
                args,
            } if args.len() == 1 && typed.try_expr(args[0]).unwrap().span == expr.span => {
                generated.insert(id);
            }
            TypedExprKind::MethodCall {
                receiver,
                member: Member::Named(name),
                args,
                ..
            } if name.name == "toString"
                && name.span == expr.span
                && typed.try_expr(*receiver).unwrap().span == expr.span =>
            {
                generated.insert(id);
                generated.extend(args.iter().copied());
            }
            _ if typed_reachability::is_hold(typed, expr) => {
                generated.insert(id);
            }
            _ => {}
        }
    }
    generated
}

/// The cast a call through a union of function types puts around its callee,
/// up to the one signature the call goes through. It shares the callee's span,
/// but the callee's type is the union, as `tsc` prints it.
fn is_union_call_signature_cast(typed: &TypedAst, expression: &TypedExpr) -> bool {
    let TypedExprKind::Cast {
        value,
        target_ty,
        check: None,
    } = &expression.kind
    else {
        return false;
    };
    let Ok(callee) = typed.try_expr(*value) else {
        return false;
    };
    callee.span == expression.span
        && matches!(target_ty.peel(), Type::Function { .. })
        && matches!(callee.ty.peel(), Type::Union(members)
            if members.iter().all(|member| matches!(member.peel(), Type::Function { .. })))
}

/// A source identifier may lower to a cast around its wider ABI storage read.
/// The outer type is the source-level type; the inner `LocalRef` only loads the slot.
fn is_semantic_reference_cast(typed: &TypedAst, expression: &TypedExpr, text: &str) -> bool {
    if !is_identifier(text) {
        return false;
    }
    let TypedExprKind::Cast {
        value, check: None, ..
    } = &expression.kind
    else {
        return false;
    };
    let mut value = *value;
    for _ in 0..typed.exprs_len() {
        let Ok(inner) = typed.try_expr(value) else {
            return false;
        };
        if inner.span != expression.span {
            return false;
        }
        match &inner.kind {
            TypedExprKind::LocalRef { .. } | TypedExprKind::LocalNarrowRef { .. } => return true,
            TypedExprKind::Cast {
                value: next,
                check: None,
                ..
            } => {
                value = *next;
            }
            _ => return false,
        }
    }
    false
}

/// Which of the nodes sharing a span is the one the source wrote; the greatest
/// wins. The typechecker gives each node it synthesizes (a default argument, a
/// rest parameter's array, the comparisons a `switch` expands to, a narrowed or
/// captured read) the span of the construct it belongs to. Within a category,
/// prefer retained nodes over abandoned inference retries. Keep unreachable
/// candidates as a fallback for source expressions erased by constant folding.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Claim {
    /// An assignment written as a statement, such as a `for` update, which
    /// `tsc` types as an expression by its value.
    AssignedValue,
    /// Any other expression. The last one created at a span is the construct
    /// itself, created after the pieces synthesized for it.
    Expression(bool, usize),
    /// A variable reference at a name. The first one created is the read the
    /// source wrote; a narrowed copy comes after it.
    Reference(bool, Reverse<usize>),
    /// A retained source read that narrows the storage slot through a same-span cast.
    /// Prefer its outermost semantic type over the synthesized raw storage reference.
    SemanticReference(usize),
    /// A declared or assigned name, typed by what the binding holds.
    Binding(bool),
}

impl Claim {
    /// The claim of an expression, none for a variable reference whose span
    /// is not a name (ours): one the lowering writes, such as a closure's
    /// capture or the `Array` a spread of an iterable is copied by.
    fn of(kind: &TypedExprKind, index: usize, text: &str, retained: bool) -> Option<Self> {
        let is_reference = matches!(
            kind,
            TypedExprKind::LocalRef { .. }
                | TypedExprKind::LocalNarrowRef { .. }
                | TypedExprKind::GlobalRef { .. }
                | TypedExprKind::FunctionRef { .. }
        );
        match (is_reference, is_identifier(text)) {
            (true, true) => Some(Claim::Reference(retained, Reverse(index))),
            (true, false) => None,
            (false, _) => Some(Claim::Expression(retained, index)),
        }
    }
}

/// (Ours.) The spans of the parameters a default initializes: the slot of
/// one is what a caller may pass, `T | undefined` where a required
/// parameter follows it, and each read is viewed as TypeScript's type, as
/// an uninitialized `let`'s (`uninitialized_slots`). A function an error of
/// its declaration or class leaves out of the tree is none of
/// `parameter_initializations`' (I-614): what the lowering wrote of it
/// before is still among the statements, and compared.
fn initialized_parameters(typed: &TypedAst) -> BTreeSet<Span> {
    (0..typed.stmts_len())
        .map(|i| StmtId(tree_id(i)))
        .filter_map(|id| match &typed.try_stmt(id).ok()?.kind {
            TypedStmtKind::AssignLocal { ident, value, .. }
                if typed.parameter_initializations.contains(&id)
                    || is_default_of(typed, *value, ident.span) =>
            {
                Some(ident.span)
            }
            _ => None,
        })
        .collect()
}

/// (Ours.) Whether `value` is the lowering's initialization of the parameter
/// named at `name` by its default, `y === undefined ? <default> : y`, all at
/// the parameter's name but the default: one the source writes has a span of
/// its own.
fn is_default_of(typed: &TypedAst, value: ExprId, name: Span) -> bool {
    let at_name = |id: ExprId| typed.try_expr(id).ok().filter(|e| e.span == name);
    let Some(TypedExprKind::Ternary { cond, .. }) = at_name(value).map(|e| &e.kind) else {
        return false;
    };
    let Some(TypedExprKind::Binary {
        op: BinOp::Eq,
        lhs,
        rhs,
    }) = at_name(*cond).map(|e| &e.kind)
    else {
        return false;
    };
    at_name(*lhs).is_some_and(|e| matches!(e.kind, TypedExprKind::LocalRef { .. }))
        && at_name(*rhs).is_some_and(|e| matches!(e.kind, TypedExprKind::Undefined))
}

/// (Ours.) The spans of the bindings of a slot of a `let` declared without
/// an initializer, and of the assignments to it: such a slot holds `undefined`
/// until it is first written, so the tree types it `T | undefined` where
/// TypeScript types the binding `T` (D-360, upstream's
/// `insert_uninitialized`), and each read is viewed as TypeScript's type.
/// The declaration's value is the `undefined` the lowering writes at the
/// binding's name; an assignment is one to a binding of that name and slot.
/// The tree's assignments name a binding by its name only, so one of
/// another binding of the same name and slot type is taken as one too:
/// its comparison then also admits `T | undefined` for `tsc`'s `T`.
fn uninitialized_slots(typed: &TypedAst) -> BTreeSet<Span> {
    let statements =
        || (0..typed.stmts_len()).filter_map(|i| typed.try_stmt(StmtId(tree_id(i))).ok());
    let synthesized_undefined = |value: &ExprId, at: Span| {
        typed
            .try_expr(*value)
            .is_ok_and(|e| matches!(e.kind, TypedExprKind::Undefined) && e.span == at)
    };
    let mut declared: BTreeSet<(String, String)> = BTreeSet::new();
    let mut spans = BTreeSet::new();
    for statement in statements() {
        match &statement.kind {
            TypedStmtKind::Let {
                name, ty, value, ..
            }
            | TypedStmtKind::AssignLocal {
                ident: name,
                target_ty: ty,
                value,
                ..
            }
            | TypedStmtKind::AssignGlobal {
                ident: name,
                target_ty: ty,
                value,
                ..
            } if synthesized_undefined(value, name.span) => {
                declared.insert((name.name.clone(), ty.to_string()));
                spans.insert(name.span);
            }
            _ => {}
        }
    }
    for statement in statements() {
        if let TypedStmtKind::AssignLocal {
            ident, target_ty, ..
        }
        | TypedStmtKind::AssignGlobal {
            ident, target_ty, ..
        } = &statement.kind
            && declared.contains(&(ident.name.clone(), target_ty.to_string()))
        {
            spans.insert(ident.span);
        }
    }
    for global in &typed.globals {
        if declared.contains(&(global.name.name.clone(), global.ty.to_string())) {
            spans.insert(global.name.span);
        }
    }
    spans
}

/// Each name a declaration or assignment binds, with the binding's type. `tsc`
/// types an assignment's target, like a declaration's name, by what the binding
/// holds, not by the value being assigned.
fn bindings(
    typed: &TypedAst,
    reachable: &typed_reachability::Reachable,
) -> Vec<(Span, Type, bool)> {
    // (Ours.) A temporary of the program's top level is a global of a `#`
    // name, which binds nothing the source wrote.
    let mut out: Vec<(Span, Type, bool)> = typed
        .globals
        .iter()
        .filter(|g| !g.name.name.starts_with('#'))
        .map(|g| (g.name.span, g.ty.clone(), true))
        .collect();
    for i in 0..typed.stmts_len() {
        let id = StmtId(tree_id(i));
        let retained = reachable.statements.contains(&id);
        if typed.parameter_initializations.contains(&id)
            && matches!(
                &typed.try_stmt(id).unwrap().kind,
                TypedStmtKind::AssignLocal { value, .. }
                    if typed.parameter_inputs.contains(value)
            )
        {
            // A required/optional parameter's identity copy only establishes its
            // runtime initialization state. Keep real defaults and pattern bindings.
            continue;
        }
        match &typed.try_stmt(id).unwrap().kind {
            // A `#` name is one the compiler made up, such as the operand
            // `typeof` stores once; it binds nothing the source wrote.
            TypedStmtKind::Let { name, .. } | TypedStmtKind::Const { name, .. }
                if name.name.starts_with('#') => {}
            TypedStmtKind::Let { name, ty, .. } | TypedStmtKind::Const { name, ty, .. } => {
                out.push((
                    name.span,
                    typed.written_binding_type(name.span, ty),
                    retained,
                ));
            }
            // (Ours.) A loop's temporary holds the element a pattern reads.
            TypedStmtKind::ForOf { name, .. } if name.name.starts_with('#') => {}
            // (Ours.) Nor does an assignment of one, as a temporary of the
            // program's top level is declared.
            TypedStmtKind::AssignLocal { ident, .. }
            | TypedStmtKind::AssignGlobal { ident, .. }
                if ident.name.starts_with('#') => {}
            TypedStmtKind::ForOf {
                name, element_ty, ..
            } => out.push((name.span, element_ty.clone(), retained)),
            TypedStmtKind::AssignLocal {
                ident, target_ty, ..
            }
            | TypedStmtKind::AssignGlobal {
                ident, target_ty, ..
            } => out.push((
                ident.span,
                typed.written_binding_type(ident.span, target_ty),
                retained,
            )),
            _ => {}
        }
    }
    // (Ours.) A parameter after its initialization: of one with a default,
    // the tree's parameter is what the caller passes, `T | undefined`, and
    // its initialization the binding the source sees, `T`, as `tsc` types
    // the parameter.
    for function in &typed.functions {
        out.extend(
            function
                .params
                .iter()
                .map(|p| (p.name.span, p.ty.clone(), true)),
        );
    }
    out.extend(postfix_operands(typed, reachable));
    for (span, ty, _) in &mut out {
        if let Some(authored) =
            typed
                .authored_parameter_types
                .get(&(span.file.0, span.start, span.end))
        {
            *ty = authored.clone();
        }
    }
    out
}

/// The binding a postfix `++`/`--` updates, at the narrowed type it reads the
/// binding at. The target itself records the declared type it writes back.
fn postfix_operands(
    typed: &TypedAst,
    reachable: &typed_reachability::Reachable,
) -> Vec<(Span, Type, bool)> {
    (0..typed.exprs_len())
        .filter_map(|i| {
            let id = ExprId(tree_id(i));
            let TypedExprKind::PostfixUnary { target, .. } = &typed.try_expr(id).unwrap().kind
            else {
                return None;
            };
            let span = match target {
                PostfixTarget::Local { ident, .. } => ident.span,
                PostfixTarget::Global { name, .. } => name.span,
                PostfixTarget::Field { .. } | PostfixTarget::Index { .. } => return None,
            };
            let ty = typed
                .postfix_operand_types
                .get(&(span.file.0, span.start, span.end))?;
            Some((span, ty.clone(), reachable.expressions.contains(&id)))
        })
        .collect()
}

/// Each assignment to a variable written as a statement, with its value's
/// type. Without a `;` its span is the assignment's own, as in a `for` update.
fn assignment_statements(
    typed: &TypedAst,
    reachable: &typed_reachability::Reachable,
) -> Vec<(Span, Type)> {
    let mut out = Vec::new();
    for i in 0..typed.stmts_len() {
        let statement = typed.try_stmt(StmtId(tree_id(i))).unwrap();
        // (Ours.) An assignment of a value the lowering makes, such as a
        // pattern's element or its default, is no assignment the source
        // wrote: `tsc` types a pattern's `x = d` by its default.
        if let TypedStmtKind::AssignLocal { value, .. } | TypedStmtKind::AssignGlobal { value, .. } =
            &statement.kind
            && !reachable.inner.contains(value)
        {
            out.push((statement.span, typed.written_type(*value).unwrap().clone()));
        }
    }
    out
}

/// (Ours.) In a program with errors, `tsc` prints its error type as `any`,
/// wherever it is: ours, `Type::Error`, at the same place in the type is the
/// same recovery, on any line. And in a program we report an error in, a
/// placeholder of the lowering, typed `Type::Error`, stands where an
/// error's construct is (D-235), on the error's line or not.
fn recovered(
    ours_has_errors: bool,
    tsc_has_errors: bool,
    text: &str,
    tsc_ty: &str,
    our_ty: &str,
) -> bool {
    let error_type = Type::Error.to_string();
    (ours_has_errors && our_ty == error_type)
        || (tsc_has_errors
            && our_ty.contains(&error_type)
            && same_type(text, tsc_ty, &our_ty.replace(&error_type, "any")))
}

fn group_by_text(entries: &[Entry]) -> Vec<(&str, Vec<&str>)> {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for entry in entries {
        match groups.iter_mut().find(|(text, _)| *text == entry.text) {
            Some((_, types)) => types.push(&entry.ty),
            None => groups.push((&entry.text, vec![&entry.ty])),
        }
    }
    groups
}

/// Where each line of a file starts, as the type writer counts lines
/// (`getECMALineOfPosition`): a line ends at `\n`, at a `\r` not followed by
/// one, and at U+2028 and U+2029.
struct Lines(Vec<usize>);

impl Lines {
    fn of(source: &str) -> Self {
        let mut starts = vec![0];
        let mut chars = source.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let ends = match c {
                '\n' | '\u{2028}' | '\u{2029}' => true,
                '\r' => chars.peek().is_none_or(|&(_, next)| next != '\n'),
                _ => false,
            };
            if ends {
                starts.push(at + c.len_utf8());
            }
        }
        Lines(starts)
    }

    /// The 1-based line of the byte `offset`.
    fn line_of(&self, offset: usize) -> usize {
        self.0.partition_point(|&start| start <= offset)
    }
}
/// The id of the tree's `i`th expression or statement: the tree counts them
/// in `u32`s, so every index below its count is one.
fn tree_id(i: usize) -> u32 {
    u32::try_from(i).expect("the tree's ids are u32s")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line `number` of a script.
    fn line(number: usize) -> Line {
        Line {
            file: super::super::CASE_FILE,
            number,
        }
    }

    /// Our entries of `source`'s line `number`, each `text: type`.
    fn ours(source: &str, number: usize) -> Vec<String> {
        let typed = super::super::lower(source);
        entries_by_line(&typed, &CaseLines::of(CaseText::of_script(source)))
            .remove(&line(number))
            .unwrap_or_default()
            .into_iter()
            .map(|entry| format!("{}: {}", entry.text, entry.ty))
            .collect()
    }

    #[test]
    fn a_parameter_with_a_default_is_its_initialization() {
        // `initialized_parameters` and the parameters bound after the
        // statements: the default applied, as `tsc` types `a`.
        let source = "function h(a = 1, b: string) { return a; }\n";
        assert_eq!(
            ours(source, 1),
            ["a: number", "1: 1", "b: string", "a: number"]
        );
        // A parameter of no default is the caller's.
        let source = "function k(a: number | undefined) { return a; }\n";
        assert_eq!(
            ours(source, 1),
            ["a: number | undefined", "a: number | undefined"]
        );
    }

    #[test]
    fn a_literal_the_lowering_writes_at_a_call_is_no_entry() {
        // The `undefined` a default is passed, at the call's span.
        assert_eq!(ours("function h(a = 1) {}\nh();\n", 2), ["h(): void"]);
        // The source's `undefined` is.
        assert_eq!(
            ours("const u = undefined;\n", 1),
            [
                "u = undefined: undefined",
                "u: undefined",
                "undefined: undefined"
            ]
        );
    }

    #[test]
    fn a_loop_s_temporary_binds_nothing() {
        // The element a pattern reads is bound to a `#` name at the
        // pattern's span.
        assert_eq!(
            ours("for (const [a, b] of [[1, 2]]) {}\n", 1),
            [
                "a: number",
                "b: number",
                "[[1, 2]]: number[][]",
                "[1, 2]: number[]",
                "1: 1",
                "2: 2"
            ]
        );
        assert_eq!(
            ours("for (const a of [1]) {}\n", 1),
            ["a: number", "[1]: number[]", "1: 1"]
        );
    }

    #[test]
    fn an_assignment_of_a_pattern_s_element_is_no_statement_of_the_source() {
        // `[a = 2] = []` assigns `a` the element or its default: `tsc`
        // types `a = 2` by the default, as the statement of the source.
        assert_eq!(
            ours("let a: number;\n[a = 2] = [];\n", 2),
            ["a = 2: 2", "a: number | undefined", "2: 2", "[]: []"]
        );
        // An assignment the source writes as a statement is its value's.
        assert_eq!(
            ours("let a: number;\na = 1;\n", 2),
            ["a = 1;: 1", "a: number | undefined", "1: 1"]
        );
    }

    #[test]
    fn a_reference_at_a_span_that_is_no_name_is_no_entry() {
        // A spread of an iterable is copied by a reference the lowering
        // writes at the spread's span.
        assert_eq!(
            ours("const xs = [1];\nconst ys = [...xs];\n", 2),
            [
                "ys = [...xs]: number[]",
                "ys: number[]",
                "[...xs]: number[]",
                "xs: number[]"
            ]
        );
    }

    #[test]
    fn an_error_type_is_a_recovery_of_a_program_with_errors() {
        let error = Type::Error.to_string();
        // Ours: a placeholder, in a program we report an error in.
        assert!(recovered(true, false, "x", "number", &error));
        assert!(!recovered(false, false, "x", "number", &error));
        // `tsc`'s: its error type is `any` at the same place.
        let ours_ty = format!("{error}[]");
        assert!(recovered(false, true, "x", "any[]", &ours_ty));
        assert!(!recovered(false, false, "x", "any[]", &ours_ty));
        assert!(!recovered(false, true, "x", "number[]", &ours_ty));
        assert!(!recovered(true, true, "x", "number[]", "string[]"));
    }

    #[test]
    fn a_switch_s_label_is_read_where_its_comparison_reads_it() {
        // The comparison holds the label's narrowed read.
        let source = "function f(x: number | undefined) {\n  if (x !== undefined) {\n    switch (1) {\n      case x: break;\n    }\n  }\n}\n";
        assert_eq!(ours(source, 4), ["x: number"]);
    }

    #[test]
    fn the_keys_a_for_in_takes_are_the_lowering_s() {
        // At the span of the value `for…in` iterates: the value is the
        // source's, the keys made of it (`string[]`) are not.
        assert_eq!(
            ours("for (const k in [1]) {}\n", 1),
            ["k: string", "[1]: number[]", "1: 1"]
        );
    }

    #[test]
    fn a_pattern_s_rest_has_no_entry() {
        // The tree packs the rest of the elements it reads; `tsc` types the
        // spread element `...info` by the element, of which the tree has
        // no expression.
        let source = "let info: (string | [string, string])[];\nlet robot: [string, [string, string]] = [\"a\", [\"b\", \"c\"]];\n[...info] = robot;\n";
        assert_eq!(
            ours(source, 3),
            [
                "info: (string | [string, string])[] | undefined",
                "robot: [string, [string, string]]"
            ]
        );
    }

    /// The texts of `source`'s line `number` whose entry is a slot.
    fn slots(source: &str, number: usize) -> Vec<String> {
        let typed = super::super::lower(source);
        entries_by_line(&typed, &CaseLines::of(CaseText::of_script(source)))
            .remove(&line(number))
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| entry.slot)
            .map(|entry| entry.text)
            .collect()
    }

    #[test]
    fn a_let_of_no_initializer_and_its_assignments_are_slots() {
        let source = "let x: number;\nx = 1;\nlet y: number = 2;\ny = 3;\n\
            function f() { let z: string; z = \"a\"; return z; }\n\
            function g(z: string) { z = \"b\"; return z; }\n\
            function h(a = 1, b: string) {}\n";
        assert_eq!(slots(source, 1), ["x"]);
        assert_eq!(slots(source, 2), ["x"]);
        // Of an initializer, a slot is the binding's type.
        assert!(slots(source, 3).is_empty());
        assert!(slots(source, 4).is_empty());
        // The binding and the assignment, not the read.
        assert_eq!(slots(source, 5), ["z", "z"]);
        // A parameter of no default, assigned, is no slot.
        assert!(slots(source, 6).is_empty());
        // The parameters of a function with a default are, each initialized
        // before the body (`initialized_parameters`).
        assert_eq!(slots(source, 7), ["a", "b"]);
    }

    #[test]
    fn a_default_of_a_function_with_an_error_is_a_slot() {
        // TS7019: the function is left out of the tree.
        let source = "function f(x: string, y = 5, ...rest) {}\n\
            function g(y: number | undefined, ...rest) {\n\
            y = y === undefined ? 5 : y;\n}\n";
        assert_eq!(slots(source, 1), ["y"]);
        // A parameter of no default is none, nor is what the source writes
        // as the lowering writes a default.
        assert!(slots(source, 2).is_empty());
        assert!(slots(source, 3).is_empty());
    }

    #[test]
    fn a_held_value_narrowed_is_the_read() {
        let source = "const o: { k: number | string } = { k: 1 };\n\
            const f = () => true;\n\
            if (typeof (f(), o).k === \"number\") {\n\
            (f(), o).k;\n}\n";
        let read = "(f(), o).k: number";
        assert!(ours(source, 4).contains(&read.to_string()));
        assert!(!ours(source, 3).contains(&read.to_string()));
    }

    #[test]
    fn a_slot_admits_undefined_beside_tsc_s_type_and_no_other_entry_does() {
        let entry = |ty: &str, slot: bool| Entry {
            text: "x".to_string(),
            ty: ty.to_string(),
            slot,
        };
        let baseline = EntriesByLine::from([(line(1), vec![entry("number", false)])]);
        let compare = |ours: Entry| {
            let ours = EntriesByLine::from([(line(1), vec![ours])]);
            let none = BTreeSet::new();
            compare_types(&baseline, &ours, &none, &none, false, false)
        };
        let (compared, divergences) = compare(entry("number | undefined", true));
        assert_eq!((compared, divergences.len()), (1, 0));
        let (compared, divergences) = compare(entry("number | undefined", false));
        assert_eq!((compared, divergences.len()), (1, 1));
        // A slot is no licence for another type.
        let (compared, divergences) = compare(entry("string | undefined", true));
        assert_eq!((compared, divergences.len()), (1, 1));
    }

    #[test]
    fn a_tagged_template_s_strings_are_no_entry() {
        // `tsc` types the template `string`; the tree's strings object at
        // its span is the lowering's.
        let source = "function tag(s: readonly string[], n: number) { return n; }\n\
            const t = tag`a${1}b`;\nconst u = `c${2}d`;\n";
        assert_eq!(
            ours(source, 2),
            [
                "t = tag`a${1}b`: number",
                "t: number",
                "tag`a${1}b`: number",
                "1: 1"
            ]
        );
        // An untagged template is the source's.
        assert!(ours(source, 3).contains(&"`c${2}d`: \"c2d\"".to_string()));
    }

    #[test]
    fn a_question_dot_of_a_variable_read_again_is_its_whole_chain() {
        // `o?.p` of a parameter never assigned is a conditional at the
        // chain's span holding its test and its member read (D-816): the
        // chain is of TypeScript's type, `undefined` in it.
        let source = "function f(o: { p: number } | undefined) {\nconst n = o?.p;\n}\n";
        assert!(ours(source, 2).contains(&"o?.p: number | undefined".to_string()));
        assert!(!ours(source, 2).contains(&"o?.p: number".to_string()));
        // Held in a temporary (an assigned parameter), the same.
        let source = "function f(o: { p: number } | undefined) {\no = o;\nconst n = o?.p;\n}\n";
        assert!(ours(source, 3).contains(&"o?.p: number | undefined".to_string()));
        assert!(!ours(source, 3).contains(&"o?.p: number".to_string()));
    }

    #[test]
    fn a_literal_at_a_text_that_is_not_it_is_the_lowering_s() {
        let number = TypedExprKind::Number(1.0);
        let bigint = TypedExprKind::BigInt("1".to_string());
        let string = TypedExprKind::String("k".to_string());
        let boolean = TypedExprKind::Boolean(true);
        let synthesized = [
            (&number, "x"),
            (&bigint, "f()"),
            (&string, "k"),
            (&boolean, "!0"),
            (&TypedExprKind::Null, "x"),
            (&TypedExprKind::Undefined, "f()"),
        ];
        for (kind, text) in synthesized {
            assert!(is_synthesized_literal(kind, text), "{text}");
        }
        let written = [
            (&number, "1"),
            (&bigint, "1n"),
            (&string, "\"k\""),
            // A template of no substitution is a string literal.
            (&string, "`k`"),
            (&boolean, "true"),
            (&boolean, "false"),
            (&TypedExprKind::Null, "null"),
            (&TypedExprKind::Undefined, "undefined"),
            // Any other expression is the source's.
            (&TypedExprKind::This, "x"),
        ];
        for (kind, text) in written {
            assert!(!is_synthesized_literal(kind, text), "{text}");
        }
    }

    #[test]
    fn a_template_is_its_outermost_add_and_a_written_add_holds_none() {
        // `"" + (b + " 3")`, both at the template's span: the outer one is
        // the template, of TypeScript's type.
        let source = "const a = \"1\";\nconst b = a + \" 2\";\nconst c = `${b} 3`;\n";
        assert!(ours(source, 3).contains(&"`${b} 3`: \"1 2 3\"".to_string()));
        // A `+` the source wrote of a `+` is two entries.
        let source = "function g(a: string, b: string) {\nconst c = (a + b) + \"!\";\n}\n";
        let line = ours(source, 2);
        assert!(line.contains(&"(a + b) + \"!\": string".to_string()));
        assert!(line.contains(&"a + b: string".to_string()));
    }

    #[test]
    fn a_read_viewed_at_its_constraint_is_the_read() {
        // The receiver `x` of `x.self()` is cast to `T & A`; `tsc` types the
        // read `T`.
        let source = "class A { self() { return this; } }\nfunction f<T extends A>(x: T) {\n    x = x.self();\n}\n";
        assert_eq!(
            ours(source, 3),
            ["x = x.self();: T", "x: T", "x.self(): T", "x: T"]
        );
        // A generic literal built as `{}` is its cast's type.
        let source = "function f<T extends { a: number }>(value: T) {\n  return { ...value, hi: true };\n}\n";
        assert!(
            ours(source, 2).contains(&"{ ...value, hi: true }: T & { hi: boolean }".to_string())
        );
    }

    #[test]
    fn a_top_level_temporary_is_one() {
        // The pattern's value is a global `#pattern`, read at each element;
        // the duplicate name is TypeScript's error, and each is its element.
        let source = "let x = 1;\nlet [blah1, blah1] = [111, 222];\n";
        let line = ours(source, 2);
        assert_eq!(
            line.iter()
                .filter(|entry| entry.starts_with("blah1:"))
                .collect::<Vec<_>>(),
            ["blah1: number", "blah1: number"]
        );
        // Its declaration binds nothing the source wrote.
        let source = "let [p, q] = [1, 2];\n";
        let typed = super::super::lower(source);
        let reachable = typed_reachability::Reachable::collect(&typed);
        let bound: Vec<&str> = bindings(&typed, &reachable)
            .into_iter()
            .filter_map(|(span, _, _)| CaseLines::of(CaseText::of_script(source)).text_of(span))
            .collect();
        // Each name, as a global and as its assignment.
        assert_eq!(bound, ["p", "q", "p", "q"]);
    }

    #[test]
    fn a_sequence_of_a_temporary_is_its_construct_unless_it_converts_its_value() {
        let source = "function f(y: string | number) {\nconst t = typeof y;\n}\n";
        assert!(
            ours(source, 2)
                .iter()
                .any(|entry| entry.starts_with("typeof y: \"bigint\""))
        );
        let source = "function f(z: string) {\nconst w = (z = \"x\");\n}\n";
        assert!(ours(source, 2).contains(&"z = \"x\": \"x\"".to_string()));
        // A key's conversion, `#key` of `i` at `i`'s span: the read is the
        // source's.
        let source =
            "function test<N extends number>(xs: string[], i: N) {\n  const x = xs[i];\n}\n";
        assert_eq!(
            ours(source, 2),
            [
                "x: string[][N]",
                "xs[i]: string[][N]",
                "xs: string[]",
                "i: N"
            ]
        );
    }

    #[test]
    fn the_operand_of_a_conversion_to_a_string_is_the_source_s() {
        let source = "function f(n: number) {\nconst u = `a${n}b`;\n}\n";
        assert!(ours(source, 2).contains(&"n: number".to_string()));
    }

    #[test]
    fn what_is_made_at_a_temporary_s_span_is_the_lowering_s_in_a_program_with_errors() {
        // A pattern element's default: `#pattern_1 === undefined ? … : …` at
        // the element's span. With the `declare` error the statement is
        // unreached; without it, it is reached; neither pairs the comparison.
        for prefix in ["declare function f(): void;", "function f(): void {}"] {
            let source = format!(
                "{prefix}\n{{ let a: 0 | 1 = 0; let b: 0 | 1 | 8 | 9; \
                 [{{ [(a = 1)]: b }} = [9, a] as const] = [[9, 8] as const], f(); }}\n"
            );
            let line = ours(&source, 2);
            assert!(
                line.contains(&"[9, a]: readonly [9, 0]".to_string()),
                "{prefix}"
            );
            assert!(
                !line
                    .iter()
                    .any(|entry| entry.starts_with("{ [(a = 1)]: b } = [9, a] as const:")),
                "{prefix}: {line:?}"
            );
        }
    }
}
