//! Labels (INT-058, D-359, D-397): a labeled statement, and `break` and
//! `continue`, with a label or without, each lowered with the contract's
//! nodes, whose `Break` ends the innermost loop or `Switch` and whose
//! `Continue` ends the pass of the innermost loop, through a `Switch`.
//!
//! - **Targets.** A jump's target is the checker's
//!   (`checkGrammarBreakOrContinueStatement`, [`jump_target`]): the
//!   enclosing statement of its label, or, with none, the nearest loop or
//!   `switch` of a `break`, the nearest loop of a `continue`, never across
//!   a function. A labeled statement stands for its *construct*, its
//!   statement with its labels stripped ([`construct_of`]). A jump with no
//!   target is the pin's error at it (TS1104, TS1105, TS1107, TS1115,
//!   TS1116), which covers it.
//! - **Frames.** The constructs the tree's jumps end are its loops and
//!   `Switch`es. A labeled construct that is neither and that a `break`
//!   names (`l: { … break l; … }`, `l: if (c) { … }`) is lowered in a
//!   frame `switch (0) { default: { … } }`, as INT-055's clauses that run
//!   on are; any other label adds nothing to the tree.
//! - **Direct jumps.** A `break` with no frame between it and its target's
//!   construct is `Break`; a `continue` with no loop between (a `switch`'s
//!   frame is passed through) is `Continue`.
//! - **Flagged jumps.** Any other jump is `{ #break_n = true; break; }` (or
//!   `#continue_n`), its flag a `let` of `false` in a block before its
//!   target's construct ([`Jumps::flags`]). After each frame the jump
//!   leaves on its way out, the frame's parent tests the flag
//!   ([`Jumps::crossing`]): `if (#break_n) { break; }`, which ends the next
//!   frame out, and, where that next one is the target's construct, a
//!   `continue`'s `if (#continue_n) { #continue_n = false; continue; }`.
//!   No statement runs between a flag's write and its test but a
//!   `finally` the jump leaves through: such a `finally` holds its flags
//!   in a `const` (`#saved_n`) and clears them first, and gives them back
//!   at its end ([`Jumps::saves`]), so that one which ends by a jump or a
//!   throw of its own leaves no flag set, as JavaScript discards the jump
//!   it ends.
//! - **A label's declaration** (`l: const x = 1;`, `l: function f() {}`)
//!   is the binder's error, TS1344 at the label of the declaration (the
//!   innermost of labels on a label), which covers that labeled
//!   statement; the names its statement declares are refused with it, so
//!   a read of one is that error's (I-202).
//!
//! The analysis is one walk of the script's syntax, done at the first
//! statement that asks for it, and a walk from each jump up to its
//! target, as the checker's own check of the jump walks.

use std::rc::Rc;

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{Ident, Span, StmtId, Type};

use super::script::{Lowerer, Step, present};
use crate::prelude::{
    Ast, FxHashMap, FxHashSet, Node, SyntaxKind, is_declaration_statement,
    is_function_like_or_class_static_block_declaration, is_iteration_statement,
};

/// The role of the flag of the `break`s that leave frames on their way to
/// a construct, `#break_<n>`.
const BREAK_FLAG: &str = "break";

/// The role of the flag of the `continue`s that leave loops on their way
/// to a loop, `#continue_<n>`.
const CONTINUE_FLAG: &str = "continue";

/// The role of the `const` that holds a flag while a `finally` runs,
/// `#saved_<n>`.
const SAVED_FLAG: &str = "saved";

/// A jump's kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum JumpKind {
    Break,
    Continue,
}

/// The flag of the jumps of one kind to one construct that leave a frame
/// on their way to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Flag {
    construct: Node,
    kind: JumpKind,
}

/// A flag a frame's parent tests after it, and whether the next frame out
/// is the flag's construct.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Check {
    flag: Flag,
    outermost: bool,
}

/// What the jumps of a script need of the tree beyond `Break` and
/// `Continue` (the module's comment), from its syntax. Empty for a script
/// of no label: every jump of it is direct.
#[derive(Default)]
pub(super) struct Jumps {
    /// The labeled constructs a `break` names that are no loop or
    /// `switch`: each lowered in a frame.
    framed: FxHashSet<Node>,
    /// Each flagged jump's flag.
    flagged: FxHashMap<Node, Flag>,
    /// Each construct's flags, in the order of the source's jumps.
    flags: FxHashMap<Node, Vec<Flag>>,
    /// The checks after each frame, in the order of the source's jumps.
    crossing: FxHashMap<Node, Vec<Check>>,
    /// The flags the `finally` of each `try` holds while it runs.
    saves: FxHashMap<Node, Vec<Flag>>,
    /// What `flags`, `crossing` and `saves` hold, by key, to keep each
    /// once in constant time.
    noted: FxHashSet<(Node, Noted)>,
}

/// An entry of [`Jumps`]' tables, for [`Jumps::noted`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Noted {
    Flag(Flag),
    Check(Check),
    Save(Flag),
}

impl Jumps {
    /// The jumps of the modules `roots`: one walk of their syntax (a
    /// work list), then a walk from each jump up to its target.
    pub(super) fn of(ast: &Ast, roots: Vec<Node>) -> Self {
        let mut jumps = Vec::new();
        let mut labeled = false;
        let mut pending = roots;
        while let Some(node) = pending.pop() {
            match node.kind(ast) {
                SyntaxKind::BreakStatement | SyntaxKind::ContinueStatement => jumps.push(node),
                SyntaxKind::LabeledStatement => labeled = true,
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        let mut found = Self::default();
        if !labeled {
            return found;
        }
        jumps.sort_unstable_by_key(|jump| jump.pos(ast));
        let targeted: Vec<(Node, JumpKind, Node)> = jumps
            .into_iter()
            .filter_map(|jump| {
                let target = jump_target(ast, jump)?;
                Some((jump, jump_kind(ast, jump), construct_of(ast, target)))
            })
            .collect();
        for (_, kind, construct) in &targeted {
            if *kind == JumpKind::Break && !is_loop_or_switch(ast, *construct) {
                found.framed.insert(*construct);
            }
        }
        for (jump, kind, construct) in targeted {
            found.note_path(ast, jump, Flag { construct, kind });
        }
        found
    }

    /// Notes what the jump `jump` needs on its way to the construct of
    /// `flag`: nothing where it is direct; otherwise its flag, the checks
    /// after the frames it leaves (innermost first) and the saves of the
    /// `finally`s it leaves through.
    fn note_path(&mut self, ast: &Ast, jump: Node, flag: Flag) {
        // (`l: break l;` is its own construct, a frame it ends.)
        if jump == flag.construct {
            return;
        }
        let mut frames = Vec::new();
        let mut tries = Vec::new();
        let mut child = jump;
        let mut current = jump.parent(ast);
        // (A defence: the construct is an ancestor of the jump.)
        while current != flag.construct && !current.is_nil() {
            if self.is_frame(ast, current) {
                frames.push(current);
            }
            if current.kind(ast) == SyntaxKind::TryStatement
                && present(current.finally_block(ast)).is_some_and(|block| block != child)
            {
                tries.push(current);
            }
            child = current;
            current = current.parent(ast);
        }
        let direct = match flag.kind {
            JumpKind::Break => frames.is_empty(),
            JumpKind::Continue => !frames
                .iter()
                .any(|frame| is_iteration_statement(ast, *frame, false)),
        };
        if direct {
            return;
        }
        self.flagged.insert(jump, flag);
        if self.noted.insert((flag.construct, Noted::Flag(flag))) {
            self.flags.entry(flag.construct).or_default().push(flag);
        }
        let outermost = frames.len().saturating_sub(1);
        for (index, frame) in frames.into_iter().enumerate() {
            let check = Check {
                flag,
                outermost: index == outermost,
            };
            if self.noted.insert((frame, Noted::Check(check))) {
                self.crossing.entry(frame).or_default().push(check);
            }
        }
        for statement in tries {
            if self.noted.insert((statement, Noted::Save(flag))) {
                self.saves.entry(statement).or_default().push(flag);
            }
        }
    }

    /// Whether `node` is a construct of the tree that `Break` ends: a loop,
    /// a `switch`, or a labeled construct in a frame.
    fn is_frame(&self, ast: &Ast, node: Node) -> bool {
        is_loop_or_switch(ast, node) || self.framed.contains(&node)
    }
}

/// Whether `node` is a loop or a `switch`.
fn is_loop_or_switch(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::SwitchStatement || is_iteration_statement(ast, node, false)
}

/// The kind of the jump `jump`.
fn jump_kind(ast: &Ast, jump: Node) -> JumpKind {
    if jump.kind(ast) == SyntaxKind::ContinueStatement {
        JumpKind::Continue
    } else {
        JumpKind::Break
    }
}

/// The target of the jump `jump`, as the checker finds it
/// (`checkGrammarBreakOrContinueStatement`): the nearest enclosing
/// labeled statement of its label (for a `continue`, `None` where that
/// statement's construct is no loop, TS1115), or, with no label, the
/// nearest loop or (for a `break`) `switch`; `None` across a function or
/// a class's static block (TS1107) or where none encloses it (TS1104,
/// TS1105, TS1116).
fn jump_target(ast: &Ast, jump: Node) -> Option<Node> {
    let label = present(jump.label(ast));
    let kind = jump_kind(ast, jump);
    let mut current = jump;
    while !current.is_nil() {
        if is_function_like_or_class_static_block_declaration(ast, current) {
            return None;
        }
        match current.kind(ast) {
            SyntaxKind::LabeledStatement => {
                if let Some(label) = label
                    && current.label(ast).text(ast) == label.text(ast)
                {
                    let misplaced = kind == JumpKind::Continue
                        && !is_iteration_statement(ast, current.statement(ast), true);
                    return (!misplaced).then_some(current);
                }
            }
            SyntaxKind::SwitchStatement => {
                if kind == JumpKind::Break && label.is_none() {
                    return Some(current);
                }
            }
            _ => {
                if label.is_none() && is_iteration_statement(ast, current, false) {
                    return Some(current);
                }
            }
        }
        current = current.parent(ast);
    }
    None
}

/// The construct the statement `statement` stands for: its statement with
/// its labels stripped, `statement` where it is no labeled statement. (A
/// work loop: labels nest as deep as the parser allows.)
pub(super) fn construct_of(ast: &Ast, statement: Node) -> Node {
    let mut construct = statement;
    while construct.kind(ast) == SyntaxKind::LabeledStatement {
        let inner = construct.statement(ast);
        // (A defence: the parser gives every label a statement.)
        if inner.is_nil() {
            break;
        }
        construct = inner;
    }
    construct
}

/// Whether the construct `construct` of a labeled statement is a
/// declaration, which the binder does not allow a label (TS1344, a
/// module's code being strict): a function's, a type's, a `let`'s, a
/// `const`'s or a `var`'s.
pub(super) fn is_labeled_declaration(ast: &Ast, construct: Node) -> bool {
    construct.kind(ast) == SyntaxKind::VariableStatement || is_declaration_statement(ast, construct)
}

impl Lowerer<'_, '_> {
    /// Refuses the names of the declarations that are labeled statements of
    /// `holder` (a block, a clause or the script) when it opens: each is
    /// the binder's error (TS1344), and a read of a function's name may
    /// come before it (a function is hoisted).
    pub(super) fn refuse_labeled_declarations(&mut self, holder: Node) {
        let ast = self.ast;
        for statement in holder.statements(ast).iter() {
            if statement.kind(ast) != SyntaxKind::LabeledStatement {
                continue;
            }
            let construct = construct_of(ast, statement);
            if is_labeled_declaration(ast, construct) {
                self.refuse_declarations(construct);
            }
        }
    }

    /// The jumps of the script, found once.
    fn jumps(&mut self) -> Rc<Jumps> {
        if let Some(jumps) = &self.jumps {
            return Rc::clone(jumps);
        }
        let jumps = Rc::new(Jumps::of(self.ast, self.modules.roots().collect()));
        self.jumps = Some(Rc::clone(&jumps));
        jumps
    }

    /// The name of the flag `flag`, given at `span` where it is first
    /// asked for (by its construct, before any jump of it is lowered).
    fn flag_name(&mut self, flag: Flag, span: Span) -> Ident {
        if let Some(name) = self.flag_names.get(&flag) {
            return name.clone();
        }
        let role = match flag.kind {
            JumpKind::Break => BREAK_FLAG,
            JumpKind::Continue => CONTINUE_FLAG,
        };
        let name = self.temporary(role, span);
        self.flag_names.insert(flag, name.clone());
        name
    }

    /// The statement `statement` at the current level (the module's
    /// comment): its construct, in a block after the `let`s of its flags
    /// where it has any, and then the checks of the flags of the jumps that
    /// leave it.
    pub(super) fn lower_labeled_or_plain(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let construct = construct_of(ast, statement);
        if construct != statement && is_labeled_declaration(ast, construct) {
            self.refuse_declarations(construct);
            return Err(self.refuse_syntax_kind(construct.parent(ast)));
        }
        let jumps = self.jumps();
        let mut lowered = match jumps.flags.get(&construct) {
            Some(flags) => vec![self.construct_after_flags(statement, construct, flags)?],
            None => self.lower_construct(statement, construct, &jumps)?,
        };
        if let Some(checks) = jumps.crossing.get(&construct) {
            for check in checks {
                lowered.push(self.check_after(statement, *check)?);
            }
        }
        Ok(lowered)
    }

    /// The construct `construct` of `statement` at the current level: in
    /// its frame where it has one.
    fn lower_construct(
        &mut self,
        statement: Node,
        construct: Node,
        jumps: &Jumps,
    ) -> Step<Vec<StmtId>> {
        if jumps.framed.contains(&construct) {
            Ok(vec![self.frame(statement, construct)?])
        } else {
            self.lower_statement_kind(construct)
        }
    }

    /// `{ let #break_n = false; …; <construct> }` at the current level.
    fn construct_after_flags(
        &mut self,
        statement: Node,
        construct: Node,
        flags: &[Flag],
    ) -> Step<StmtId> {
        let span = self.span(statement)?;
        let mut block = Vec::with_capacity(flags.len().saturating_add(1));
        for flag in flags {
            let name = self.flag_name(*flag, span);
            block.push(self.below(statement, 1, |lowerer| {
                let value = lowerer.below(statement, 1, |lowerer| {
                    lowerer.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)
                })?;
                lowerer.push_stmt(
                    TypedStmtKind::Let {
                        name,
                        ty: Type::Boolean,
                        value,
                        boxed: false,
                        doc: None,
                    },
                    span,
                )
            })?);
        }
        let jumps = self.jumps();
        block.extend(self.below(statement, 1, |lowerer| {
            lowerer.lower_construct(statement, construct, &jumps)
        })?);
        self.push_stmt(TypedStmtKind::Block(block), span)
    }

    /// The frame of the labeled construct `construct` of `statement`,
    /// `switch (0) { default: <construct> }`, at the current level: a block
    /// is the `default`'s body, any other construct in one.
    fn frame(&mut self, statement: Node, construct: Node) -> Step<StmtId> {
        let span = self.span(statement)?;
        let discriminant = self.below(statement, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Number(0.0), span, Type::Number)
        })?;
        let body = self.below(statement, 1, |lowerer| {
            if construct.kind(lowerer.ast) == SyntaxKind::Block {
                return lowerer.lower_block(construct);
            }
            let statements = lowerer.below(construct, 1, |lowerer| {
                lowerer.lower_statement_kind(construct)
            })?;
            let span = lowerer.span(construct)?;
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })?;
        self.push_stmt(
            TypedStmtKind::Switch {
                discriminant,
                discriminant_ty: Type::Number,
                cases: Vec::new(),
                default: Some(body),
                unmatched: None,
            },
            span,
        )
    }

    /// The check of `check` after the frame of `statement`, at the current
    /// level: `if (#break_n) { break; }`, or, where the next frame out is a
    /// `continue`'s target, `if (#continue_n) { #continue_n = false;
    /// continue; }`.
    fn check_after(&mut self, statement: Node, check: Check) -> Step<StmtId> {
        let span = self.span(statement)?;
        let name = self.flag_name(check.flag, span);
        let condition = self.below(statement, 1, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::LocalRef {
                    ident: name.clone(),
                    boxed: false,
                },
                span,
                Type::Boolean,
            )
        })?;
        let then_block = self.below(statement, 1, |lowerer| {
            let mut statements = Vec::with_capacity(2);
            let jump = if check.outermost && check.flag.kind == JumpKind::Continue {
                statements.push(lowerer.below(statement, 1, |lowerer| {
                    lowerer.write_flag(statement, &name, false, span)
                })?);
                TypedStmtKind::Continue
            } else {
                TypedStmtKind::Break
            };
            statements.push(lowerer.below(statement, 1, |lowerer| lowerer.push_stmt(jump, span))?);
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: None,
            },
            span,
        )
    }

    /// `#flag = value` at the current level, at `span`.
    fn write_flag(&mut self, at: Node, name: &Ident, value: bool, span: Span) -> Step<StmtId> {
        let value = self.below(at, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::Boolean(value), span, Type::Boolean)
        })?;
        self.push_stmt(
            TypedStmtKind::AssignLocal {
                ident: name.clone(),
                target_ty: Type::Boolean,
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            span,
        )
    }

    /// The jump `jump` (`break` or `continue`, with a label or without) at
    /// the current level: `Break` or `Continue` where it is direct, its
    /// flag's write and a `Break` where it is flagged. One with no target
    /// is the pin's error at it (TS1104, TS1105, TS1107, TS1115, TS1116),
    /// which covers it; where a suppression directive hides that error it
    /// is refused (INT-026).
    pub(super) fn lower_jump(&mut self, jump: Node) -> Step<StmtId> {
        let ast = self.ast;
        if jump_target(ast, jump).is_none() {
            return Err(self.refuse_syntax_kind(jump));
        }
        let span = self.span(jump)?;
        let flagged = self.jumps().flagged.get(&jump).copied();
        let Some(flag) = flagged else {
            let kind = match jump_kind(ast, jump) {
                JumpKind::Break => TypedStmtKind::Break,
                JumpKind::Continue => TypedStmtKind::Continue,
            };
            return self.push_stmt(kind, span);
        };
        let name = self.flag_name(flag, span);
        let write = self.below(jump, 1, |lowerer| {
            lowerer.write_flag(jump, &name, true, span)
        })?;
        let leave = self.below(jump, 1, |lowerer| {
            lowerer.push_stmt(TypedStmtKind::Break, span)
        })?;
        self.push_stmt(TypedStmtKind::Block(vec![write, leave]), span)
    }

    /// The `finally` block `block` of the `try` `statement`, a block at a
    /// level below the current one: where jumps leave the `try` through it
    /// with flags set, `{ const #saved_n = #break_n; #break_n = false; …;
    /// <block>; #break_n = #saved_n; … }`, so that the block runs with no
    /// flag set and a pending jump goes on with its own where the block
    /// ends.
    pub(super) fn lower_finally(&mut self, statement: Node, block: Node) -> Step<StmtId> {
        let saves = match self.jumps().saves.get(&statement) {
            Some(saves) => saves.clone(),
            None => return self.lower_body(block),
        };
        self.enter(block)?;
        let lowered = self.finally_with_saves(block, &saves);
        self.leave();
        lowered
    }

    fn finally_with_saves(&mut self, block: Node, saves: &[Flag]) -> Step<StmtId> {
        let span = self.span(block)?;
        let mut statements = Vec::with_capacity(saves.len().saturating_mul(3).saturating_add(1));
        let mut saved = Vec::with_capacity(saves.len());
        for flag in saves {
            let name = self.flag_name(*flag, span);
            let held = self.temporary(SAVED_FLAG, span);
            statements.push(self.below(block, 1, |lowerer| {
                let value = lowerer.below(block, 1, |lowerer| {
                    lowerer.push_expr(
                        TypedExprKind::LocalRef {
                            ident: name.clone(),
                            boxed: false,
                        },
                        span,
                        Type::Boolean,
                    )
                })?;
                lowerer.push_stmt(
                    TypedStmtKind::Const {
                        name: held.clone(),
                        ty: Type::Boolean,
                        value,
                        doc: None,
                    },
                    span,
                )
            })?);
            statements.push(self.below(block, 1, |lowerer| {
                lowerer.write_flag(block, &name, false, span)
            })?);
            saved.push((name, held));
        }
        statements.push(self.below(block, 1, |lowerer| lowerer.lower_block(block))?);
        for (name, held) in saved {
            statements.push(self.below(block, 1, |lowerer| {
                let value = lowerer.below(block, 1, |lowerer| {
                    lowerer.push_expr(
                        TypedExprKind::LocalRef {
                            ident: held,
                            boxed: false,
                        },
                        span,
                        Type::Boolean,
                    )
                })?;
                lowerer.push_stmt(
                    TypedStmtKind::AssignLocal {
                        ident: name,
                        target_ty: Type::Boolean,
                        value,
                        boxed: false,
                        narrowed_shadow_ty: None,
                    },
                    span,
                )
            })?);
        }
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }
}
