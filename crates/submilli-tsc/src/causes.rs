//! The detectors of the run-time causes (INT-027, D-233, D-238), for tests
//! only (`test-support`): where a type TypeScript gives a value does not
//! hold at run time, the back end, which trusts the tree's types, may run
//! a program unlike JavaScript. `docs/divergences.md` §7 names each such
//! cause by a row. A detector says, from the facts the checker recorded,
//! the syntax and checker queries, whether a program reaches its row's
//! cause: whether the row's rule, once built, would apply to it. The
//! differential fuzz (the parity crate's `tests/fuzz.rs`) runs a script
//! under node and through the back end, and a run that differs where no
//! detector fires is a cause no row names.
//!
//! [`detect`] checks a script as [`crate::TscFrontEnd`] does, and runs every
//! detector over the checked program. A detector reads; it changes no type
//! and nothing of the product, and is not compiled into it.
//!
//! What it does not own: the causes' rules and their diagnostics, which
//! PRF-003, PRF-004 and PRF-005 build in the layer after the check, and
//! anything of the lowering.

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

mod flat;
mod flows;
mod loops;
mod narrowing;
mod predicates;
mod truthiness;

use std::rc::Rc;

use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::{FileId, ScriptRequest, Span};

use crate::ast::Ast;
use crate::boundary;
use crate::front_end::{Library, SCRIPT_PATH, SourceModule, program_options};
use crate::global_scope::GlobalScope;
use crate::modules::{Modules, Resolution};
use crate::prelude::{
    Checker, ExpressionFacts, FlowNodeId, FlowWalk, Node, SymbolId, SyntaxKind, TypeFlags, TypeId,
};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::syntax_tree::SyntaxTree;

/// Whether `kind` is a call's that runs a function: a call or a tagged
/// template.
fn is_call(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
    )
}

/// A cause of `docs/divergences.md` §7, by its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cause {
    /// `narrowing-across-calls` (O-127): a narrowed read of a variable
    /// that a function other than the reading one assigns.
    NarrowingAcrossCalls,
    /// `narrowing-across-own-calls` (`Proposed`): a narrowed read of a
    /// `let` of the script's top level that the reading function assigns
    /// and may call itself between the test and the read.
    NarrowingAcrossOwnCalls,
    /// `path-narrowing-across-calls` (`Proposed`): a narrowed read of a
    /// property path with a call between the test that narrowed it and
    /// the read (INT-030).
    PathNarrowingAcrossCalls,
    /// `delete-element-narrowing` (`Proposed`): a narrowed read of a
    /// property path with a `delete` of the path or of a prefix of it
    /// between the test and the read that the flow walk does not match:
    /// one whose operand is no property access as written (INT-035).
    DeleteElementNarrowing,
    /// `coalesce-condition-narrowing` (O-128): a read narrowed after a
    /// `??` that is a condition.
    CoalesceConditionNarrowing,
    /// `and-falsy-operand` (O-129): `a && b` whose left operand may be
    /// falsy where the pin's falsy part of its type leaves the value out.
    AndFalsyOperand,
    /// `loop-incomplete-narrowing` (O-130): a narrowed read whose type the
    /// flow walk took from an analysis it had not finished.
    LoopIncompleteNarrowing,
    /// `object-type-truthiness` (O-131): the truth or `typeof` of a value
    /// of an object type that a primitive is assignable to.
    ObjectTypeTruthiness,
    /// `nominal-enums` (O-31): a `number` held at a numeric enum's type.
    NominalEnums,
    /// `array-invariance` (O-20): an array held at a mutable array type of
    /// another element type.
    ArrayInvariance,
    /// `assertion-predicates` (`Proposed`): a function of the script
    /// whose signature is an assertion, which nothing holds its body to
    /// (INT-036).
    AssertionPredicates,
    /// `guard-false-branch` (`Proposed`): a function of the script whose
    /// signature is a type guard that is not the test of its body, or a
    /// guard taken at a function type whose guard asserts another type:
    /// a call may return false for a value of the type it guards
    /// (INT-036).
    GuardFalseBranch,
    /// `flat-static-type` (`Proposed`): a call of `Array#flat` whose
    /// type, `FlatArray`, decides from the depth's and the elements'
    /// types what JavaScript decides from the values (INT-036).
    FlatStaticType,
}

impl Cause {
    /// Every cause, in the order of `docs/divergences.md` §7.
    pub const ALL: [Cause; 13] = [
        Cause::NarrowingAcrossCalls,
        Cause::NarrowingAcrossOwnCalls,
        Cause::PathNarrowingAcrossCalls,
        Cause::DeleteElementNarrowing,
        Cause::CoalesceConditionNarrowing,
        Cause::AndFalsyOperand,
        Cause::LoopIncompleteNarrowing,
        Cause::ObjectTypeTruthiness,
        Cause::NominalEnums,
        Cause::ArrayInvariance,
        Cause::AssertionPredicates,
        Cause::GuardFalseBranch,
        Cause::FlatStaticType,
    ];

    /// The cause's row in `docs/divergences.md`.
    #[must_use]
    pub fn row(self) -> &'static str {
        match self {
            Cause::NarrowingAcrossCalls => "narrowing-across-calls",
            Cause::NarrowingAcrossOwnCalls => "narrowing-across-own-calls",
            Cause::PathNarrowingAcrossCalls => "path-narrowing-across-calls",
            Cause::DeleteElementNarrowing => "delete-element-narrowing",
            Cause::CoalesceConditionNarrowing => "coalesce-condition-narrowing",
            Cause::AndFalsyOperand => "and-falsy-operand",
            Cause::LoopIncompleteNarrowing => "loop-incomplete-narrowing",
            Cause::ObjectTypeTruthiness => "object-type-truthiness",
            Cause::NominalEnums => "nominal-enums",
            Cause::ArrayInvariance => "array-invariance",
            Cause::AssertionPredicates => "assertion-predicates",
            Cause::GuardFalseBranch => "guard-false-branch",
            Cause::FlatStaticType => "flat-static-type",
        }
    }

    /// The cause of the row `row`.
    #[must_use]
    pub fn of_row(row: &str) -> Option<Cause> {
        Cause::ALL.into_iter().find(|cause| cause.row() == row)
    }
}

/// What [`detect`] found in a script: the sites where it reaches a cause,
/// and whether TypeScript reports an error in it (a program with errors is
/// checked, and lowered, too: INT-026).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detected {
    pub detections: Vec<Detection>,
    pub type_errors: bool,
}

/// A site where a program reaches a cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    pub cause: Cause,
    /// The site in the script.
    pub span: Span,
    /// What the detector found there.
    pub note: String,
}

/// The sites where the script `source` reaches a cause of §7, checked as
/// [`crate::TscFrontEnd`] checks a script for `request`, on a compile
/// thread, and whether the check reports an error (TypeScript's, or one of
/// the checks `TscFrontEnd` runs beside them before it lowers,
/// `front_end::submilli_checks`). (A package's test is checked as a
/// script: its owner's modules are not bound.) A script with
/// a syntax error reaches none: TypeScript checks nothing of it, and
/// nothing runs.
///
/// # Errors
///
/// The check's failure: an internal failure or a limit.
pub fn detect(source: &str, request: &ScriptRequest<'_>) -> Result<Detected, CompileError> {
    crate::compile_thread::run("submilli-tsc-causes", || detect_here(source, request))
        .unwrap_or_else(|failure| Err(failure.into()))
}

fn detect_here(source: &str, request: &ScriptRequest<'_>) -> Result<Detected, CompileError> {
    let file = FileId(0);
    let (tree, syntax) = SyntaxTree::parse(source, file)?;
    tree.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    if crate::front_end::has_errors(&syntax) {
        return Ok(Detected {
            detections: Vec::new(),
            type_errors: true,
        });
    }
    let importable = crate::compile::script_importable(request);
    crate::typechecker::infer::check_declaration_types(
        importable.iter().chain(request.transitive).copied(),
    )?;
    let scope = GlobalScope::for_owner(
        &importable,
        request.transitive,
        request.owner.package(),
        &[],
    )?;
    let modules = [SourceModule {
        path: SCRIPT_PATH,
        file,
        text: tree.source(),
    }];
    let resolution: Rc<Resolution> = Resolution::new(Modules::Script, &scope);
    let options = program_options(&modules, Library::Declarations(&scope), &resolution)?;
    let detected = boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        let files = Files::of(program, &modules, CompilerStage::Infer)?;
        let root = files.only()?;
        // TypeScript's errors and the Submilli checks', as `TscFrontEnd`
        // reports them before it lowers (`front_end::check`).
        let mut reported = files.project_all(diagnostics)?;
        // (The check is over, as `front_end::check` settles it: D-392.)
        pool.checker().settle_typed_facts();
        reported.extend(crate::front_end::submilli_checks(
            program,
            pool,
            &files,
            &scope,
            submilli_front_end::mangle::USER_PACKAGE,
            &resolution,
        )?);
        let type_errors = crate::front_end::has_errors(&reported);
        let ast = pool.program().ast();
        let detections = Scan::new(ast, pool.checker(), &files, root, source).detect()?;
        Ok::<_, CompilerFailure>(Detected {
            detections,
            type_errors,
        })
    })
    .map_err(|failure| crate::front_end::located(failure, &modules))?;
    Ok(detected?)
}

/// The checked program a detector reads, and what the detectors found.
struct Scan<'s, 'a> {
    ast: &'a Ast,
    checker: &'s mut Checker<'a>,
    files: &'s Files<'s>,
    root: Node,
    /// The script's text, which a span is of.
    source: &'s str,
    /// Every node of the script, parents before children, in source order.
    nodes: Vec<Node>,
    found: Vec<Detection>,
}

impl<'s, 'a> Scan<'s, 'a> {
    fn new(
        ast: &'a Ast,
        checker: &'s mut Checker<'a>,
        files: &'s Files<'s>,
        root: Node,
        source: &'s str,
    ) -> Self {
        // A work stack, not a recursion: the script may be deep.
        let mut nodes = Vec::new();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            nodes.push(node);
            let mut children = Vec::new();
            node.for_each_child(ast, |child| {
                children.push(child);
                false
            });
            pending.extend(children.into_iter().rev());
        }
        Scan {
            ast,
            checker,
            files,
            root,
            source,
            nodes,
            found: Vec::new(),
        }
    }

    /// Every detector over the script, its sites in source order.
    fn detect(mut self) -> Result<Vec<Detection>, CompilerFailure> {
        self.narrowing_across_calls()?;
        self.coalesce_condition_narrowing()?;
        self.path_narrowing_across_calls()?;
        self.delete_element_narrowing()?;
        self.and_falsy_operand()?;
        self.loop_incomplete_narrowing()?;
        self.object_type_truthiness()?;
        self.flows()?;
        self.written_predicates()?;
        self.guards_taken_at_another_type()?;
        self.flat_static_type()?;
        let mut found = self.found;
        found.sort_by_key(|detection| {
            (
                detection.span.start,
                detection.span.end,
                detection.cause,
                detection.note.clone(),
            )
        });
        found.dedup();
        Ok(found)
    }

    /// Notes that the program reaches `cause` at `node`.
    fn found(&mut self, cause: Cause, node: Node, note: String) -> Result<(), CompilerFailure> {
        let start = get_token_pos_of_node(self.ast, node, self.root, false);
        let span = self.files.span(self.root, start, node.end(self.ast))?;
        self.found.push(Detection { cause, span, note });
        Ok(())
    }

    /// The source text of `node`, for a note.
    fn text(&self, node: Node) -> String {
        let start = get_token_pos_of_node(self.ast, node, self.root, false);
        let Ok(span) = self.files.span(self.root, start, node.end(self.ast)) else {
            return String::new();
        };
        let (Ok(start), Ok(end)) = (usize::try_from(span.start), usize::try_from(span.end)) else {
            return String::new();
        };
        self.source.get(start..end).unwrap_or_default().to_string()
    }

    /// The nodes of the script of kind `kind`.
    fn of_kind(&self, kind: SyntaxKind) -> Vec<Node> {
        self.nodes
            .iter()
            .copied()
            .filter(|node| node.kind(self.ast) == kind)
            .collect()
    }

    /// What the check recorded for the expression `node`.
    fn facts(&self, node: Node) -> Option<ExpressionFacts> {
        self.checker.typed_facts().expression(node).copied()
    }

    /// The symbol and the facts of `node` when it is a read of a variable
    /// or a parameter that the checker narrowed: its recorded type is not
    /// the variable's declared one. (The target of `x = …` records the
    /// declared type; that of `x += …` is a read, with the type the walk
    /// gives it.)
    fn narrowed_read(&self, node: Node) -> Option<(SymbolId, ExpressionFacts)> {
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let facts = self.facts(node)?;
        let symbol = facts.symbol?;
        let declared = facts.declared?;
        (declared != facts.ty).then_some((symbol, facts))
    }

    /// The flow type of the reference `read` at `flow` (its own flow node
    /// for `NIL`), asked as its own walk asked it (the walk record,
    /// `TypedFacts::walk_of`, D-238).
    fn walk_from(&mut self, read: Node, walk: FlowWalk, flow: FlowNodeId) -> TypeId {
        self.checker.get_flow_type_of_reference_ex(
            read,
            walk.declared,
            walk.initial,
            walk.container,
            flow,
        )
    }

    /// The symbol the check of the expression `node` recorded (an
    /// identifier's, an assignment's target too): no name is resolved
    /// again after the check.
    fn recorded_symbol(&self, node: Node) -> Option<SymbolId> {
        self.facts(node).and_then(|facts| facts.symbol)
    }

    /// The members of `t` when it is a union, else `t` alone; a member of
    /// a type parameter's kind (a type parameter, an indexed access, a
    /// conditional type) is given by the members of its base constraint,
    /// as the checker's type facts read it (`getTypeFacts`), and is
    /// dropped where it has none.
    fn constrained_constituents(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut members = Vec::new();
        for member in self.constituents(t) {
            if !self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
            {
                members.push(member);
                continue;
            }
            let constraint = self.checker.get_base_constraint_of_type(member);
            if constraint.is_some() && constraint != member {
                members.extend(self.constituents(constraint));
            }
        }
        members
    }

    /// The members of `t` when it is a union, else `t` alone.
    fn constituents(&self, t: TypeId) -> Vec<TypeId> {
        let ty = self.checker.ty(t);
        if ty.flags.intersects(TypeFlags::UNION) {
            ty.types().to_vec()
        } else {
            vec![t]
        }
    }

    /// The parts of `t` when it is an intersection, else `t` alone.
    fn intersected(&self, t: TypeId) -> Vec<TypeId> {
        let ty = self.checker.ty(t);
        if ty.flags.intersects(TypeFlags::INTERSECTION) {
            ty.types().to_vec()
        } else {
            vec![t]
        }
    }

    /// The node over `node` and the child of it that holds `node`, past
    /// any parentheses: `(parent, child)`, `None` at the top.
    fn up(&self, node: Node) -> Option<(Node, Node)> {
        let mut child = node;
        let mut parent = node.parent(self.ast);
        while parent.is_some() && parent.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(self.ast);
        }
        parent.is_some().then_some((parent, child))
    }
}
