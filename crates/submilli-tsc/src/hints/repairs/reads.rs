//! The repair of a read that no test narrows (STC0079, `repairs`): the value
//! read once, before the statement that first tests it.
//!
//! A program with fewer reads means the same only where each read it loses
//! gives what the first one gave. So the edit takes the reads from the first
//! test on, up to what may change the value (an assignment, a call), each run
//! once for each run of the first: none in a loop or a function that the
//! first one is not in. The first read itself moves to before its statement,
//! so nothing of the statement may run before it or decide whether it runs.

use super::{Edit, REWRITTEN, Repairs, Site, indent, is_function};
use crate::diagnostic::Help;
use crate::prelude::{
    Checker, Node, NodeFlags, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};

/// The functions of the prelude that change nothing they are given, by the
/// name they are read from.
const HARMLESS: [&str; 5] = ["console", "Math", "String", "Number", "Boolean"];

/// The most reads an edit is tried from.
const FIRSTS: usize = 8;

/// What a pattern takes apart.
enum TakenApart {
    /// A value of the type.
    Value(TypeId),
    /// What a function is called with, which the call before the body reads.
    Argument,
    /// A value of a type the check does not tell.
    Unknown,
}

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0079: the value read once, before the statement that first tests
    /// it.
    pub(super) fn unstable_narrowing(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let read = self.spanned(site)?;
        // (A variable is read once as it is: its error is of what it holds.)
        if read.kind(ast) == SyntaxKind::Identifier {
            return None;
        }
        let written = self.source(site, read)?;
        let function = self.function_around(read)?;
        if self
            .end(function)
            .checked_sub(self.start(function))
            .is_none_or(|length| length > REWRITTEN.saturating_mul(4))
        {
            return None;
        }
        // The blocks around the read that run it once each: up to the
        // function's, or to a loop's.
        let mut blocks = Vec::new();
        let mut at = read;
        while at.is_some() && at != function && !is_loop(at.kind(ast)) {
            if !self.work.charge(1) {
                return None;
            }
            let parent = at.parent(ast);
            if matches!(parent.kind(ast), SyntaxKind::Block | SyntaxKind::SourceFile) {
                blocks.push(parent);
            }
            at = parent;
        }
        let nodes = self.nodes_within(function, |_| false)?;
        let parts = self.nodes_within(read, |_| false)?;
        let mut reads: Vec<Node> = Vec::new();
        for &node in &nodes {
            if node.kind(ast) == read.kind(ast)
                && (site.text.get(self.start(node)..self.end(node)) == Some(written)
                    || self.is_same_read(site, &parts, node)?)
            {
                reads.push(node);
            }
        }
        reads.sort_unstable_by_key(|node| self.start(*node));
        // What may change a value, by where it has run.
        let mut changes = Vec::new();
        for &(start, end) in self.changes_of(function, &nodes)?.iter() {
            // (The reads themselves, of a getter too, are what is made one.)
            let before = reads.partition_point(|&own| self.start(own) <= start);
            let is_read = before
                .checked_sub(1)
                .and_then(|at| reads.get(at))
                .is_some_and(|&own| end <= self.end(own));
            if !is_read {
                changes.push((start, end));
            }
        }
        // From the first read before this one that an edit may start at, in
        // the outermost of the blocks.
        let outer = self.start(*blocks.last()?);
        let firsts = reads.iter().copied().filter(|node| {
            let at = self.start(*node);
            outer <= at && at < site.start
        });
        let firsts: Vec<Node> = firsts.take(FIRSTS).collect();
        for first in firsts {
            let edits = self.read_once(site, (first, read, written), &blocks, &reads, &changes)?;
            if !edits.is_empty() {
                return self.lines(site, edits, "read it once");
            }
        }
        None
    }

    /// The nodes of `nodes`, those of `function`, that may change a value.
    fn changes_of(
        &mut self,
        function: Node,
        nodes: &[Node],
    ) -> Option<std::rc::Rc<[(usize, usize)]>> {
        if let Some(found) = self.changes.get(&function) {
            return Some(std::rc::Rc::clone(found));
        }
        let mut found = Vec::new();
        for &node in nodes {
            if self.may_change(node)? {
                found.push((self.start(node), self.end(node)));
            }
        }
        let found: std::rc::Rc<[(usize, usize)]> = found.into();
        self.changes.insert(function, std::rc::Rc::clone(&found));
        Some(found)
    }

    /// The edits that read `written` once, before the statement of `first`,
    /// for each of `reads` that gives its value; none where `read` is no such
    /// one, or the statement may not start with the read.
    fn read_once(
        &mut self,
        site: Site<'p>,
        (first, read, written): (Node, Node, &str),
        blocks: &[Node],
        reads: &[Node],
        changes: &[(usize, usize)],
    ) -> Option<Vec<Edit>> {
        let none = Some(Vec::new());
        // The innermost block that holds both.
        let at = self.start(first);
        let block = *blocks
            .iter()
            .find(|block| self.start(**block) <= at && at < self.end(**block))?;
        let statement = block
            .statements(self.ast)
            .iter()
            .find(|statement| self.end(*statement) > at)?;
        if !self.starts(statement, first)? || !self.is_declared_before(site, first, statement)? {
            return none;
        }
        // (A read after a write of the path is narrowed by it.)
        if reads
            .iter()
            .any(|&node| self.start(node) <= at && crate::ast::is_write_access(self.ast, node))
        {
            return none;
        }
        let from = self.start(statement);
        let mut limit = self.end(block);
        for &(start, end) in changes {
            if start < from || start >= limit {
                continue;
            }
            if end <= self.end(first) {
                return none;
            }
            limit = limit.min(end);
        }
        let name = self.free_name(site, "value")?;
        let mut edits = vec![Edit::insert(
            from,
            format!("const {name} = {written};\n{}", indent(site.text, from)),
        )];
        let named = self.names_of(first)?;
        let mut holds_read = false;
        for &node in reads {
            let start = self.start(node);
            if start < from
                || start >= limit
                || crate::ast::is_write_access(self.ast, node)
                || !self.runs_once(node, block)?
                // (Another variable of the name, declared in a block between.)
                || self.names_of(node)? != named
            {
                continue;
            }
            holds_read |= node == read;
            edits.push(Edit::new(start, self.end(node), name.as_str()));
        }
        if holds_read { Some(edits) } else { none }
    }

    /// Whether `node` reads what the nodes `parts` of a read do, though it is
    /// spaced or commented otherwise: the same tree of the same names.
    fn is_same_read(&mut self, site: Site<'p>, parts: &[Node], node: Node) -> Option<bool> {
        let ast = self.ast;
        let own = self.nodes_within(node, |_| false)?;
        if own.len() != parts.len() {
            return Some(false);
        }
        for (&part, &own) in parts.iter().zip(&own) {
            if part.kind(ast) != own.kind(ast) {
                return Some(false);
            }
            let mut is_leaf = true;
            own.for_each_child(ast, |_| {
                is_leaf = false;
                true
            });
            if is_leaf && self.source(site, part)? != self.source(site, own)? {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Whether the statement `from` always evaluates its part `first`: no
    /// operand, branch or test before it decides so.
    fn starts(&mut self, from: Node, first: Node) -> Option<bool> {
        let ast = self.ast;
        let mut at = first;
        while at != from {
            if !self.work.charge(1) {
                return None;
            }
            let parent = at.parent(ast);
            let is_chain = parent.flags(ast).intersects(NodeFlags::OPTIONAL_CHAIN);
            let always = match parent.kind(ast) {
                SyntaxKind::BinaryExpression => {
                    let operator = parent.operator_token(ast).kind(ast);
                    parent.left(ast) == at
                        || !(crate::ast::is_logical_or_coalescing_binary_operator(operator)
                            || matches!(
                                operator,
                                SyntaxKind::AmpersandAmpersandEqualsToken
                                    | SyntaxKind::BarBarEqualsToken
                                    | SyntaxKind::QuestionQuestionEqualsToken
                            ))
                }
                SyntaxKind::ConditionalExpression => parent.condition(ast) == at,
                SyntaxKind::IfStatement
                | SyntaxKind::SwitchStatement
                | SyntaxKind::PropertyAccessExpression => parent.expression(ast) == at,
                SyntaxKind::CallExpression | SyntaxKind::ElementAccessExpression => {
                    !is_chain || parent.expression(ast) == at
                }
                SyntaxKind::VariableDeclaration => parent.initializer(ast) == at,
                SyntaxKind::VariableDeclarationList
                | SyntaxKind::VariableStatement
                | SyntaxKind::ExpressionStatement
                | SyntaxKind::ReturnStatement
                | SyntaxKind::ThrowStatement
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::TemplateExpression
                | SyntaxKind::TemplateSpan => true,
                _ => false,
            };
            if !always {
                return Some(false);
            }
            at = parent;
        }
        Some(true)
    }

    /// The variables that `read` reads by, in the order of its text.
    fn names_of(&mut self, read: Node) -> Option<Vec<SymbolId>> {
        let ast = self.ast;
        let mut named = Vec::new();
        for node in self.nodes_within(read, |_| false)? {
            if node.kind(ast) != SyntaxKind::Identifier || self.is_member_name(node) {
                continue;
            }
            if !self.work.charge(super::QUESTION) {
                return None;
            }
            named.push(self.checker.get_resolved_symbol(node));
        }
        Some(named)
    }

    /// Whether each variable that `read` reads by is declared before the
    /// statement `from`.
    fn is_declared_before(&mut self, site: Site<'p>, read: Node, from: Node) -> Option<bool> {
        let ast = self.ast;
        for node in self.nodes_within(read, |_| false)? {
            if node.kind(ast) != SyntaxKind::Identifier || self.is_member_name(node) {
                continue;
            }
            if !self.work.charge(super::QUESTION) {
                return None;
            }
            let symbol = self.checker.get_resolved_symbol(node);
            if symbol.is_nil() {
                return Some(false);
            }
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_some()
                && crate::ast::get_source_file_of_node(ast, declaration) == site.root
                && self.start(declaration) >= self.start(from)
                && self.start(declaration) < self.end(from)
            {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Whether `node` runs once for each run of the block `block` around it
    /// that runs it at all.
    fn runs_once(&mut self, node: Node, block: Node) -> Option<bool> {
        let ast = self.ast;
        let mut at = node;
        while at.is_some() && at != block {
            if !self.work.charge(1) {
                return None;
            }
            let kind = at.kind(ast);
            if is_loop(kind)
                || is_function(kind)
                || matches!(
                    kind,
                    SyntaxKind::PropertyDeclaration | SyntaxKind::ClassStaticBlockDeclaration
                )
            {
                return Some(false);
            }
            at = at.parent(ast);
        }
        Some(true)
    }

    /// Whether `node` itself may change a value held elsewhere: an
    /// assignment; a call but one of a type predicate whose body changes
    /// nothing, which the test is, or of the prelude's [`HARMLESS`]; and what
    /// runs code of the program with no call written (I-2098): an object as a
    /// text or a number, an iteration of no array, and the read of a getter,
    /// by its name, a pattern or a spread.
    fn may_change(&mut self, node: Node) -> Option<bool> {
        self.changes(node, false)
    }

    /// [`Self::may_change`]; a predicate called in the body of another
    /// (`is_nested`) is a call as any other.
    fn changes(&mut self, node: Node, is_nested: bool) -> Option<bool> {
        let ast = self.ast;
        Some(match node.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let operator = node.operator_token(ast).kind(ast);
                crate::ast::is_assignment_operator(operator)
                    || converts(operator)
                        && (self.may_be_object(node.left(ast))?
                            || self.may_be_object(node.right(ast))?)
            }
            SyntaxKind::TemplateSpan => self.may_be_object(node.expression(ast))?,
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => {
                self.runs_an_iterator(node.expression(ast))?
            }
            SyntaxKind::ArrayBindingPattern => match self.taken_apart(node)? {
                TakenApart::Argument => false,
                TakenApart::Value(ty) => self.any_part(ty, runs_code_to_iterate)?,
                TakenApart::Unknown => true,
            },
            SyntaxKind::ObjectBindingPattern => match self.taken_apart(node)? {
                TakenApart::Argument => false,
                TakenApart::Value(ty) => self.type_has_getter(ty)?,
                TakenApart::Unknown => true,
            },
            SyntaxKind::PropertyAccessExpression => {
                if !self.work.charge(super::QUESTION) {
                    return None;
                }
                let symbol = self.checker.get_symbol_at_location(node.name(ast), true);
                symbol.is_some() && self.is_getter(symbol)
            }
            SyntaxKind::ElementAccessExpression | SyntaxKind::SpreadAssignment => {
                self.has_getter(node.expression(ast))?
            }
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                match node.operator(ast) {
                    SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken => true,
                    SyntaxKind::ExclamationToken => false,
                    _ => self.may_be_object(node.operand(ast))?,
                }
            }
            SyntaxKind::DeleteExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::YieldExpression => true,
            SyntaxKind::CallExpression => {
                if !self.work.charge(super::QUESTION) {
                    return None;
                }
                if self.is_harmless(node.expression(ast)) {
                    self.converts_an_object(node)?
                } else {
                    is_nested || !self.is_test(node)?
                }
            }
            _ => false,
        })
    }

    /// Whether the call `call` is of a type predicate that changes nothing:
    /// one of the runtime's, or one whose body does not.
    fn is_test(&mut self, call: Node) -> Option<bool> {
        let ast = self.ast;
        let signature = self.checker.get_resolved_signature_exported(call);
        if signature.is_nil()
            || self
                .checker
                .get_type_predicate_of_signature_exported(signature)
                .is_nil()
        {
            return Some(false);
        }
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil()
            || !self
                .files
                .is_source(crate::ast::get_source_file_of_node(ast, declaration))
        {
            return Some(true);
        }
        if !is_function(declaration.kind(ast)) || declaration.body(ast).is_nil() {
            return Some(false);
        }
        if let Some(&found) = self.predicates.get(&declaration) {
            return Some(found);
        }
        let mut is_test = true;
        // (What a `throw` evaluates, `new Error("…")`, no later read follows,
        // but in a function that catches it.)
        let mut nodes = self.nodes_within(declaration.body(ast), |node| {
            node.kind(ast) == SyntaxKind::ThrowStatement
        })?;
        if nodes
            .iter()
            .any(|node| node.kind(ast) == SyntaxKind::TryStatement)
        {
            nodes = self.nodes_within(declaration.body(ast), |_| false)?;
        }
        for node in nodes {
            if self.changes(node, true)? {
                is_test = false;
                break;
            }
        }
        self.predicates.insert(declaration, is_test);
        Some(is_test)
    }

    /// Whether the call `call` of one of [`HARMLESS`] runs the `toString` or
    /// the `valueOf` of an argument: `console` writes an object by its
    /// fields, and `Boolean` asks it for nothing.
    fn converts_an_object(&mut self, call: Node) -> Option<bool> {
        let ast = self.ast;
        let callee = call.expression(ast);
        let named = if callee.kind(ast) == SyntaxKind::PropertyAccessExpression {
            callee.expression(ast)
        } else {
            callee
        };
        if matches!(named.text(ast), "console" | "Boolean") {
            return Some(false);
        }
        for argument in call.arguments(ast).iter() {
            if self.may_be_object(argument)? {
                return Some(true);
            }
        }
        Some(false)
    }

    /// What the pattern `pattern` takes apart.
    fn taken_apart(&mut self, pattern: Node) -> Option<TakenApart> {
        let ast = self.ast;
        let own = pattern.parent(ast);
        // (The value's own type: one the variable declares may hide a getter.)
        if own.kind(ast) == SyntaxKind::VariableDeclaration && own.initializer(ast).is_some() {
            let value = crate::prelude::skip_parentheses(ast, own.initializer(ast));
            return Some(match self.checker.typed_facts().expression(value) {
                Some(facts) => TakenApart::Value(facts.ty),
                None => TakenApart::Unknown,
            });
        }
        let mut at = own;
        while matches!(
            at.kind(ast),
            SyntaxKind::BindingElement
                | SyntaxKind::ArrayBindingPattern
                | SyntaxKind::ObjectBindingPattern
        ) {
            if !self.work.charge(1) {
                return None;
            }
            at = at.parent(ast);
        }
        if at.kind(ast) == SyntaxKind::Parameter {
            return Some(TakenApart::Argument);
        }
        // A part of another pattern, or an item of a loop.
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(pattern);
        let is_known = !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::ANY.union(TypeFlags::UNKNOWN));
        Some(if is_known {
            TakenApart::Value(ty)
        } else {
            TakenApart::Unknown
        })
    }

    /// Whether `symbol` is a getter, or of a union, one of its members is.
    fn is_getter(&self, symbol: SymbolId) -> bool {
        let symbol = self.checker.sym(symbol);
        symbol.flags.intersects(SymbolFlags::GET_ACCESSOR)
            || symbol
                .declarations
                .iter()
                .any(|declaration| declaration.kind(self.ast) == SyntaxKind::GetAccessor)
    }

    /// Whether a member of the value of `node` is a getter of the program.
    fn has_getter(&mut self, node: Node) -> Option<bool> {
        let node = crate::prelude::skip_parentheses(self.ast, node);
        let Some(facts) = self.checker.typed_facts().expression(node) else {
            return Some(true);
        };
        self.type_has_getter(facts.ty)
    }

    /// Whether a member of a value of the type `ty` is a getter of the
    /// program, read once a type.
    fn type_has_getter(&mut self, ty: TypeId) -> Option<bool> {
        if let Some(&found) = self.getters.get(&ty) {
            return Some(found);
        }
        let mut found = false;
        for part in self.parts_of(ty)? {
            if self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::PRIMITIVE.union(TypeFlags::NEVER))
                || self.checker.is_array_or_tuple_type(part)
            {
                continue;
            }
            let members = self.checker.get_properties_of_type(part).to_vec();
            if !self.work.charge_each(members.len(), 1) {
                return None;
            }
            if members.into_iter().any(|member| self.is_getter(member)) {
                found = true;
                break;
            }
        }
        self.getters.insert(ty, found);
        Some(found)
    }

    /// The members of the union `ty`, or itself.
    fn parts_of(&mut self, ty: TypeId) -> Option<Vec<TypeId>> {
        let data = self.checker.ty(ty);
        let parts = if data.flags.intersects(TypeFlags::UNION) {
            data.types().to_vec()
        } else {
            vec![ty]
        };
        self.work.charge(super::count(parts.len())).then_some(parts)
    }

    /// Whether the value of `node` may be an object, whose `toString` or
    /// `valueOf` a conversion runs.
    fn may_be_object(&mut self, node: Node) -> Option<bool> {
        self.has_part(node, |_, flags, _| {
            !flags.intersects(TypeFlags::PRIMITIVE.union(TypeFlags::NEVER))
        })
    }

    /// Whether iterating the value of `node` may run code of the program: it
    /// is no array and no text.
    fn runs_an_iterator(&mut self, node: Node) -> Option<bool> {
        self.has_part(node, runs_code_to_iterate)
    }

    /// Whether `is` holds of a part of the type of `node`; so it does where
    /// the check recorded none.
    fn has_part(
        &mut self,
        node: Node,
        is: impl Fn(&Checker<'_>, TypeFlags, TypeId) -> bool,
    ) -> Option<bool> {
        let node = crate::prelude::skip_parentheses(self.ast, node);
        let Some(facts) = self.checker.typed_facts().expression(node) else {
            return Some(true);
        };
        self.any_part(facts.ty, is)
    }

    /// Whether `is` holds of a part of the type `ty`.
    fn any_part(
        &mut self,
        ty: TypeId,
        is: impl Fn(&Checker<'_>, TypeFlags, TypeId) -> bool,
    ) -> Option<bool> {
        Some(
            self.parts_of(ty)?
                .into_iter()
                .any(|part| is(self.checker, self.checker.ty(part).flags, part)),
        )
    }

    /// Whether `callee` is one of the prelude's [`HARMLESS`], or a member of
    /// one.
    fn is_harmless(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let name = if callee.kind(ast) == SyntaxKind::PropertyAccessExpression {
            callee.expression(ast)
        } else {
            callee
        };
        if name.kind(ast) != SyntaxKind::Identifier || !HARMLESS.contains(&name.text(ast)) {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        symbol.is_some()
            && !self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| {
                    self.files
                        .is_source(crate::ast::get_source_file_of_node(ast, *declaration))
                })
    }
}

/// Whether iterating a value of the type `part`, of the flags `flags`, may run
/// code of the program: it is no text, array or tuple.
fn runs_code_to_iterate(checker: &Checker<'_>, flags: TypeFlags, part: TypeId) -> bool {
    !flags.intersects(TypeFlags::STRING_LIKE) && !checker.is_array_or_tuple_type(part)
}

/// Whether the binary operator `operator` reads an object as a text or a
/// number.
const fn converts(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::PlusToken
            | SyntaxKind::MinusToken
            | SyntaxKind::AsteriskToken
            | SyntaxKind::AsteriskAsteriskToken
            | SyntaxKind::SlashToken
            | SyntaxKind::PercentToken
            | SyntaxKind::LessThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
    )
}

const fn is_loop(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
    )
}
