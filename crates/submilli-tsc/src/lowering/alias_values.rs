//! Where a value's type is written, for the alias-root walk
//! (`alias_roots`, I-526): the parts of an expression and of a read's
//! declaration, by the forms TypeScript types them by. A read is of its
//! declaration's annotation, or of its value where it has none: a
//! variable's or a parameter's initializer, a literal's member, a binding
//! element's member of its pattern's source, a `for…of` variable's
//! iterated value, an evolving variable's assigned values (TypeScript's
//! auto types, as the covering walk's `value_decided` finds them), a
//! `const` of a union annotation read at its initializer's type (the
//! assignment's narrowing). A call is of its written type arguments and
//! its declaration's written return type or returned values; a call of
//! an instance (a generic signature, a member of a generic type) also of
//! its arguments and its receiver, which instantiate it. A closure or a
//! method is of its parameters and its written or returned types; a read
//! of an instance's member of its declaration's written type and its
//! receiver; an element read through an index signature of its receiver.
//!
//! INT-111 (I-535): a call's arguments, and an instance's receiver, reach
//! its result only where its written return type names their parameters
//! (`this` and a class's type parameters for the receiver); an object literal is of its members,
//! methods and accessors, and of a spread's members no later member
//! overrides; a member read or a binding of a written source (an
//! annotation, a literal through its declaration, a call of a written
//! return type or one returned value) is of that member; a variable of a
//! union annotation, an evolving one and a pattern's element of one are of
//! the values the flow assigns them before the read.
//!
//! What it does not tell (a generator function, a member of no written
//! type, a hole) is of its own type. Each node or member it reads
//! is charged to the walks' budget; the script's assigned values are
//! indexed once per lowering, in a walk of its source charged likewise.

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

use super::alias_roots::Parts;
use super::script::{Lowerer, present};
use crate::ast::is_type_node;
use crate::prelude::{FlowFlags, FlowNodeId, Node, SymbolFlags, SymbolId, SyntaxKind};

/// How many reads and calls [`Lowerer::written_source`] follows at most.
const MAX_SOURCE_STEPS: usize = 16;

/// The values that decide declarations that do not hold them, by
/// declaration (a `for…of` head's variables, an evolving variable's
/// assignments, an evolving array's pushes), found once per lowering.
#[derive(Debug, Default)]
pub(super) struct ValueIndex {
    decided: Option<FxHashMap<Node, Vec<Node>>>,
    /// The values each function of no written return type returns.
    returned: FxHashMap<Node, Vec<Node>>,
    /// Each binding element's source.
    elements: FxHashMap<Node, ElementSource>,
    /// The members each source a pattern selects from writes.
    written: FxHashMap<Node, Option<std::rc::Rc<Written>>>,
    /// Each array pattern's elements' indexes, and the patterns indexed.
    pattern_index: FxHashMap<Node, usize>,
    indexed_patterns: rustc_hash::FxHashSet<Node>,
    /// The values the flow assigns a declaration before each flow node a
    /// walk began at ([`Lowerer::flow_values`]): a later read whose walk
    /// meets the node takes them.
    flows: FxHashMap<(SymbolId, FlowNodeId), Option<std::rc::Rc<[Node]>>>,
    /// What each signature declaration's written result is made of
    /// ([`Lowerer::result_parameters`]), the same at every call.
    results: FxHashMap<Node, Option<std::rc::Rc<ResultReach>>>,
}

/// What a binding element's type is found in ([`Lowerer::element_source`]).
#[derive(Clone, Debug)]
pub(super) struct ElementSource {
    /// Parts taken whole: a source no step could select from, a `for…of`
    /// head's iterated values, the defaults on the way.
    parts: Vec<Node>,
    /// The source's member every step selected, if each did.
    selected: Option<Node>,
}

/// The members a source writes, by the keys a pattern selects them with
/// (a member written of no type is `None`).
#[derive(Debug)]
pub(super) enum Written {
    Named(FxHashMap<String, Option<Node>>),
    Indexed(Vec<Option<Node>>),
}

/// Which parameters of a generic signature, and whether its receiver,
/// its written result is made of ([`Lowerer::result_parameters`]).
#[derive(Debug)]
pub(super) struct ResultReach {
    /// Of each parameter an argument is passed to, in order (a `this`
    /// parameter is none).
    parameters: Vec<bool>,
    /// Whether the last of them is a rest parameter.
    rest: bool,
    receiver: bool,
}

impl ResultReach {
    /// Whether the argument at `index` of a call reaches the result: its
    /// parameter's (a rest parameter's past it), any past every parameter
    /// (fail-safe).
    fn reaches_argument(&self, index: usize) -> bool {
        let at = if self.rest {
            index.min(self.parameters.len().saturating_sub(1))
        } else {
            index
        };
        self.parameters.get(at).copied().unwrap_or(true)
    }
}

/// A step from a pattern's source to an element of it.
enum Key {
    /// A property's name.
    Name(String),
    /// An array pattern's element at its index.
    Index(usize),
}

impl Lowerer<'_, '_> {
    /// The parts of the value `node` (`alias_roots`' `parts_of`).
    pub(super) fn value_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => Parts::Made(vec![node.expression(ast)]),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if crate::ast::is_const_assertion(ast, node) {
                    Parts::Made(vec![node.expression(ast)])
                } else {
                    Parts::Made(vec![node.type_(ast)])
                }
            }
            SyntaxKind::ConditionalExpression => {
                Parts::Made(vec![node.when_true(ast), node.when_false(ast)])
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                ) =>
            {
                Parts::Made(vec![node.left(ast), node.right(ast)])
            }
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration => self.function_parts(node),
            // A pattern refused for its type: of its declaration's source.
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                Parts::Made(vec![node.parent(ast)])
            }
            SyntaxKind::ArrayLiteralExpression => {
                let mut parts = Vec::new();
                for element in node.elements(ast).iter() {
                    match element.kind(ast) {
                        SyntaxKind::SpreadElement => parts.push(element.expression(ast)),
                        SyntaxKind::OmittedExpression => return Parts::Own,
                        _ => parts.push(element),
                    }
                }
                Parts::Made(parts)
            }
            SyntaxKind::ObjectLiteralExpression => self.object_literal_parts(node),
            // A literal's accessor: of its written or returned type, as a
            // method; the lowering's refusal of its form is its own, at
            // its place (I-535).
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor if node.body(ast).is_some() => {
                self.function_parts(node)
            }
            SyntaxKind::Identifier => self.read_parts(node),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.member_read_parts(node)
            }
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression => self.call_parts(node),
            // A binding element: of its member of its pattern's source.
            SyntaxKind::BindingElement => self.binding_parts(node),
            // A function's block body, as its result: of the values it
            // returns alone (a block has no type of its own).
            SyntaxKind::Block if crate::ast::is_function_like(ast, node.parent(ast)) => {
                Parts::Of(self.returned_values(node.parent(ast)))
            }
            // A declaration refused for its type (a class's property, a
            // variable): of its annotation, or of its values or initializer
            // where it has none.
            SyntaxKind::PropertyDeclaration | SyntaxKind::VariableDeclaration => {
                let annotation = node.type_(ast);
                let initializer = node.initializer(ast);
                if annotation.is_some() {
                    Parts::Of(vec![annotation])
                } else if let Some(mut values) = self.decided_values(node) {
                    // (A `for…of` variable, an evolving variable.)
                    if initializer.is_some() {
                        values.push(initializer);
                    }
                    Parts::Of(values)
                } else if initializer.is_some() {
                    Parts::Of(vec![initializer])
                } else {
                    Parts::Own
                }
            }
            _ => Parts::Own,
        }
    }

    /// The parts of the object literal `node`: each member's value, a
    /// method's or an accessor's type, and of a spread the members of its
    /// source no later member of the literal overrides (all of it where its
    /// members are not written, I-535).
    fn object_literal_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let members: Vec<Node> = node.properties(ast).iter().collect();
        // (The last member that declares each name written literally: what
        // overrides a spread before it.)
        let mut last: FxHashMap<String, usize> = FxHashMap::default();
        let mut last_named = None;
        for (index, member) in members.iter().enumerate() {
            self.charge_alias_walk(1);
            if member.kind(ast) != SyntaxKind::SpreadAssignment
                && let Some(name) = literal_name(ast, member.name(ast))
            {
                last.insert(name, index);
                last_named = Some(index);
            }
        }
        let mut parts = Vec::new();
        for (index, member) in members.into_iter().enumerate() {
            match member.kind(ast) {
                SyntaxKind::PropertyAssignment => parts.push(member.initializer(ast)),
                // (A shorthand's default, the pin's TS1312 outside a
                // pattern, is its type, not the name's.)
                SyntaxKind::ShorthandPropertyAssignment => {
                    let default = member.object_assignment_initializer(ast);
                    parts.push(if default.is_some() {
                        default
                    } else {
                        member.name(ast)
                    });
                }
                SyntaxKind::SpreadAssignment => {
                    let spread = member.expression(ast);
                    // (None is overridden past the last member that
                    // declares a name.)
                    let kept = last_named
                        .is_some_and(|last_named| last_named > index)
                        .then(|| self.members_not_overridden(spread, index, &last))
                        .flatten();
                    match kept {
                        Some(kept) => parts.extend(kept),
                        None => parts.push(spread),
                    }
                }
                // A method or an accessor: of its parameters and its
                // written or returned types.
                SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => parts.push(member),
                _ => return Parts::Own,
            }
        }
        Parts::Made(parts)
    }

    /// The members of the spread source `spread`, the literal's member at
    /// `index`, that no later member overrides (`last`: the last member
    /// declaring each name), where its members are written as a literal's
    /// or a type literal's (through reads, [`Self::written_source`]);
    /// `None` where they are not, or one is of no written type.
    fn members_not_overridden(
        &mut self,
        spread: Node,
        index: usize,
        last: &FxHashMap<String, usize>,
    ) -> Option<Vec<Node>> {
        let source = self.written_source(spread);
        let members = self.source_members(source)?;
        let Written::Named(named) = &*members else {
            return None;
        };
        self.charge_alias_walk(named.len());
        let mut kept = Vec::new();
        for (name, value) in named {
            if last.get(name).is_some_and(|at| *at > index) {
                continue;
            }
            kept.push((*value)?);
        }
        // (In the source's order: the walk's order of its parts.)
        kept.sort_by_key(|member| member.pos(self.ast));
        Some(kept)
    }

    /// The parts of the read `node` of a name: where its declaration
    /// writes its type.
    fn read_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return self.declared_parts(symbol, Some(node));
        }
        // (A declaration's name, refused for the declaration's type: a
        // `for…of` head's variable.)
        let parent = node.parent(ast);
        if matches!(
            parent.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement | SyntaxKind::Parameter
        ) && parent.name(ast) == node
        {
            let symbol = self.checker.get_symbol_of_declaration(parent);
            return self.declared_parts(symbol, None);
        }
        // (A function's name, refused for the function's type.)
        if parent.kind(ast) == SyntaxKind::FunctionDeclaration && parent.name(ast) == node {
            return Parts::Made(vec![parent]);
        }
        Parts::Own
    }

    /// The parts of the member read `node` (`o.k`, `o["k"]`, `a[i]`): of
    /// the member's own declaration; of an instance's (a member of a
    /// generic type, read at its type arguments), of the type its
    /// declaration writes and of the receiver that instantiates it; of an
    /// element read through an index signature, of the receiver.
    fn member_read_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let receiver = node.expression(ast);
        // (A member its receiver's source writes, at a name or a tuple's
        // literal index: that member, I-535.)
        if let Some(key) = self.read_key(node)
            && let Some(member) = self.select(receiver, &key)
        {
            return Parts::Made(vec![member]);
        }
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return if node.kind(ast) == SyntaxKind::ElementAccessExpression {
                Parts::Made(vec![receiver])
            } else {
                Parts::Own
            };
        };
        self.member_parts(symbol, receiver, Some(node))
    }

    /// The key the member read `node` reads at: a property's name, an
    /// element read's string literal, or its numeric literal of a tuple
    /// receiver (an array's element is any of its elements).
    fn read_key(&mut self, node: Node) -> Option<Key> {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return literal_name(ast, node.name(ast)).map(Key::Name);
        }
        let argument = node.argument_expression(ast);
        match argument.kind(ast) {
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                Some(Key::Name(argument.text(ast).to_string()))
            }
            SyntaxKind::NumericLiteral => {
                let receiver = self.expression_facts(node.expression(ast))?.ty;
                if !self.checker.is_tuple_type(receiver) {
                    return None;
                }
                argument.text(ast).parse::<usize>().ok().map(Key::Index)
            }
            _ => None,
        }
    }

    /// The parts of a read (`read`, where it is one) of the member
    /// `symbol` of `receiver` ([`Self::member_read_parts`]).
    pub(super) fn member_parts(
        &mut self,
        symbol: SymbolId,
        receiver: Node,
        read: Option<Node>,
    ) -> Parts {
        if symbol.is_nil() {
            return Parts::Own;
        }
        if self.is_own_declaration_of(symbol) {
            return self.declared_parts(symbol, read);
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            // (A tuple's element: of the receiver.)
            return Parts::Made(vec![receiver]);
        }
        match self.written_type_of(declaration) {
            // (The receiver instantiates the member's type only where its
            // declaration's own type is of a type variable, I-535: a
            // literal's or a generic class's member written of none is its
            // declaration's alone.)
            Some(written) if self.is_declared_of_type_variables(declaration) => {
                Parts::Made(vec![written, receiver])
            }
            Some(written) => Parts::Made(vec![written]),
            None => Parts::Own,
        }
    }

    /// Whether `symbol`'s value declaration is its own (not an instance's
    /// member: a member of a generic type read at its type arguments).
    fn is_own_declaration_of(&mut self, symbol: SymbolId) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        !declaration.is_nil() && self.checker.get_symbol_of_declaration(declaration) == symbol
    }

    /// Whether the member `declaration`'s own type (its symbol's at the
    /// declaration, not an instance's) may hold a type variable, which an
    /// instance's receiver instantiates.
    fn is_declared_of_type_variables(&mut self, declaration: Node) -> bool {
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            return true;
        }
        let ty = self.checker.get_type_of_symbol(symbol);
        self.checker.could_contain_type_variables(ty)
    }

    /// The type node or value a member's declaration writes its type
    /// with: its annotation, else a property's initializer.
    fn written_type_of(&self, declaration: Node) -> Option<Node> {
        let ast = self.ast;
        match declaration.kind(ast) {
            SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter => {
                let annotation = declaration.type_(ast);
                if annotation.is_some() {
                    Some(annotation)
                } else if declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                    && declaration.initializer(ast).is_some()
                {
                    Some(declaration.initializer(ast))
                } else {
                    None
                }
            }
            SyntaxKind::PropertyAssignment => Some(declaration.initializer(ast)),
            SyntaxKind::MethodSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => Some(declaration),
            _ => None,
        }
    }

    /// Where the type of a read (`read`, where it is one) of `symbol` is
    /// written: its declaration's annotation, or a variable's or a
    /// parameter's initializer where it has none; a literal's member's
    /// value; a binding element's member of its source; a `for…of`
    /// variable's iterated value; an evolving variable's assigned values;
    /// only of the declaration's own symbol, not an instance's (a member
    /// of a generic type read at its type arguments).
    pub(super) fn declared_parts(&mut self, symbol: SymbolId, read: Option<Node>) -> Parts {
        let ast = self.ast;
        if symbol.is_nil() || !self.is_own_declaration_of(symbol) {
            return Parts::Own;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => {
                let annotation = declaration.type_(ast);
                if annotation.is_some() {
                    // A variable of a union annotation is read at the
                    // types of the values assigned to it where the read is
                    // (the assignment's narrowing, `getAssignmentReducedType`).
                    if let Some(read) = read
                        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                        && is_union_type_node(ast, annotation)
                        && let Some(values) = self.flow_values(declaration, read)
                    {
                        return Parts::Made(values);
                    }
                    return Parts::Made(vec![annotation]);
                }
                if !matches!(
                    declaration.kind(ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                ) || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
                {
                    return Parts::Own;
                }
                // (An evolving variable's read: of the values assigned to it
                // where the read is, I-535.)
                if let Some(read) = read
                    && self.is_evolving_read(read)
                    && let Some(values) = self.flow_values(declaration, read)
                {
                    return Parts::Made(values);
                }
                // (Of the declaration, weighed once for all its reads: a
                // `for…of` variable's, an evolving variable's values, else
                // its initializer.)
                Parts::Made(vec![declaration])
            }
            SyntaxKind::PropertyAssignment => Parts::Made(vec![declaration.initializer(ast)]),
            SyntaxKind::ShorthandPropertyAssignment
                if declaration.object_assignment_initializer(ast).is_nil() =>
            {
                Parts::Made(vec![declaration.name(ast)])
            }
            SyntaxKind::MethodDeclaration
                if declaration.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression =>
            {
                Parts::Made(vec![declaration])
            }
            // (A read of an element of a union its declaration's annotation
            // declares: of the values assigned to it where the read is.)
            SyntaxKind::BindingElement => {
                if let Some(read) = read
                    && declaration.dot_dot_dot_token(ast).is_nil()
                    && self.is_declared_union_element(declaration)
                    && let Some(values) = self.flow_values(declaration, read)
                {
                    return Parts::Made(values);
                }
                Parts::Made(vec![declaration])
            }
            // (A function's, `typeof f`: of its parameters and its written
            // or returned type, I-535.)
            SyntaxKind::FunctionDeclaration => Parts::Made(vec![declaration]),
            _ => Parts::Own,
        }
    }

    /// The values the read `read` of `declaration` (a variable, or a
    /// binding element of a declaration's pattern) is of, where TypeScript
    /// types it by the assignments that reach it (I-535): a declaration of
    /// a union annotation (`getAssignmentReducedType` narrows the declared
    /// union to an assigned value's type) or an evolving variable (its
    /// auto type is its assignments'), read in the flow container of its
    /// declaration, as `checkIdentifier` extends it through closures,
    /// literal methods and accessors for a `const` or a variable past its
    /// last assignment. The flow is walked back from the read to the
    /// assignments of the name on every path (each flow node once,
    /// charged; a condition's narrowing is a part of what is assigned, so
    /// its values are kept whole); `None` where a path reaches the start
    /// of the container (the declared type, or `undefined`), an
    /// assignment whose value is not written (`+=`, a destructuring
    /// assignment, a `for…of` head), an evolving array's mutation, or
    /// past the walks' budget.
    fn flow_values(&mut self, declaration: Node, read: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        if read.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            return None;
        }
        let declared_in = self.checker.get_control_flow_container(declaration);
        let mut container = self.checker.get_control_flow_container(read);
        while container != declared_in
            && container.is_some()
            && (crate::ast::is_function_expression_or_arrow_function(ast, container)
                || crate::ast::is_object_literal_or_class_expression_method_or_accessor(
                    ast, container,
                ))
            && (self.checker.is_constant_variable(symbol)
                || self.checker.is_parameter_or_mutable_local_variable(symbol)
                    && self.checker.is_past_last_assignment(symbol, read))
        {
            self.charge_alias_walk(1);
            container = self.checker.get_control_flow_container(container);
        }
        if container != declared_in {
            return None;
        }
        let start = read.flow_node(ast);
        let found = self.flow_values_from(symbol, container, read, start);
        if !start.is_nil() {
            self.alias_causes.values.flows.insert(
                (symbol, start),
                found.as_ref().map(|values| values.as_slice().into()),
            );
        }
        found.filter(|values| !values.is_empty())
    }

    /// [`Self::flow_values`] of the read `read` of `symbol`, from the flow
    /// node `start`, in `container`: a walk that meets a node an earlier
    /// walk began at takes its values (each charged to the walks' budget).
    fn flow_values_from(
        &mut self,
        symbol: SymbolId,
        container: Node,
        read: Node,
        start: FlowNodeId,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut values = Vec::new();
        let mut seen: rustc_hash::FxHashSet<FlowNodeId> = rustc_hash::FxHashSet::default();
        let mut pending = vec![start];
        while let Some(flow) = pending.pop() {
            if flow.is_nil() {
                return None;
            }
            if !seen.insert(flow) {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            if let Some(known) = self.alias_causes.values.flows.get(&(symbol, flow)) {
                let known = known.clone()?;
                self.charge_alias_walk(known.len());
                values.extend(known.iter().copied());
                continue;
            }
            let data = flow.get_flow(ast);
            let flags = data.flags;
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                let target = data.node;
                if target.is_some() && self.checker.is_matching_reference(read, target) {
                    values.extend(self.assigned_values(target)?);
                } else {
                    pending.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::START) {
                // (Into the function around a closure, up to the
                // container, as the checker's walk of a name goes.)
                let function = data.node;
                if function.is_nil() || function == container {
                    return None;
                }
                pending.push(function.flow_node(ast));
            } else if flags.intersects(FlowFlags::LABEL) {
                pending.extend(data.antecedents.iter().copied());
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION) {
                return None;
            } else if flags.intersects(
                FlowFlags::CONDITION
                    | FlowFlags::SWITCH_CLAUSE
                    | FlowFlags::CALL
                    | FlowFlags::REDUCE_LABEL,
            ) {
                // (A reduce label's antecedent is the label whose
                // antecedents it narrows: all of them, a superset.)
                pending.push(data.antecedent);
            } else if !flags.intersects(FlowFlags::UNREACHABLE) {
                return None;
            }
        }
        Some(values)
    }

    /// The values the assignment of the flow at `target` assigns
    /// ([`Self::flow_values`]): a variable's initializer, a binding
    /// element's member of its declaration's initializer, the right
    /// operand of an `=` to the name; `None` where it is not written.
    fn assigned_values(&mut self, target: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        match target.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                present(target.initializer(ast)).map(|value| vec![value])
            }
            SyntaxKind::BindingElement => self.initializer_element(target),
            // (`(x) = …` is an assignment of the parenthesized target, and
            // `(x satisfies T) = …` one of the name, O-203.)
            SyntaxKind::Identifier | SyntaxKind::ParenthesizedExpression => {
                let mut at = target;
                while matches!(
                    at.parent(ast).kind(ast),
                    SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
                ) {
                    at = at.parent(ast);
                }
                let assignment = at.parent(ast);
                (assignment.kind(ast) == SyntaxKind::BinaryExpression
                    && assignment.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && assignment.left(ast) == at)
                    .then(|| vec![assignment.right(ast)])
            }
            _ => None,
        }
    }

    /// The parts of the binding element `element`'s member of its
    /// declaration's initializer (its initial type, which narrows a union
    /// its annotation declares it of), and the defaults on the way; `None`
    /// where its outermost holder is no variable of an initializer.
    fn initializer_element(&mut self, element: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut chain = vec![element];
        let mut at = element;
        loop {
            self.charge_alias_walk(1);
            let holder = at.parent(ast).parent(ast);
            match holder.kind(ast) {
                SyntaxKind::BindingElement => {
                    chain.push(holder);
                    at = holder;
                }
                SyntaxKind::VariableDeclaration => break,
                _ => return None,
            }
        }
        let declaration = at.parent(ast).parent(ast);
        let initializer = present(declaration.initializer(ast))?;
        let mut source = ElementSource {
            parts: Vec::new(),
            selected: Some(initializer),
        };
        for at in chain.into_iter().rev() {
            source = self.element_of(source, at);
        }
        Some(source.parts.into_iter().chain(source.selected).collect())
    }

    /// Whether the read `read` is of an evolving variable (TypeScript's
    /// auto type of a variable of no annotation and no initializer, or of
    /// `null` or `undefined`; not an evolving array, whose mutations type
    /// it), as its check recorded its declared type.
    fn is_evolving_read(&self, read: Node) -> bool {
        self.expression_facts(read)
            .and_then(|facts| facts.declared)
            .is_some_and(|declared| declared == self.checker.auto_type)
    }

    /// Whether the binding element `element`'s declared type, the member of
    /// its declaration's annotation it selects, is written as a union (a
    /// declared union an assignment narrows).
    fn is_declared_union_element(&mut self, element: Node) -> bool {
        let ast = self.ast;
        let mut outermost = element;
        while outermost.parent(ast).parent(ast).kind(ast) == SyntaxKind::BindingElement {
            self.charge_alias_walk(1);
            outermost = outermost.parent(ast).parent(ast);
        }
        let declaration = outermost.parent(ast).parent(ast);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_nil()
        {
            return false;
        }
        self.element_source(element)
            .and_then(|source| source.selected)
            .is_some_and(|selected| is_union_type_node(ast, selected))
    }

    /// The parts of the binding element `element`: the member of its
    /// pattern's source at its key, each step taken where the source
    /// writes the member (a literal, a type literal, a tuple type), and
    /// the defaults of the elements on the way; where a step is not
    /// written, the source there whole; a rest element's source whole.
    fn binding_parts(&mut self, element: Node) -> Parts {
        match self.element_source(element) {
            Some(source) => Parts::Made(source.parts.into_iter().chain(source.selected).collect()),
            None => Parts::Own,
        }
    }

    /// The [`ElementSource`] of the binding element `element`, kept per
    /// element: found from its pattern's holder down, each element of the
    /// way once (a work list: patterns nest as deep as the parser allows).
    /// `None` where the outermost pattern's holder is no variable or
    /// parameter (a catch clause's).
    fn element_source(&mut self, element: Node) -> Option<ElementSource> {
        let ast = self.ast;
        // The elements from `element` up to one whose source is known, or
        // to the outermost one.
        let mut chain = Vec::new();
        let mut at = element;
        let mut known = None;
        loop {
            if let Some(source) = self.alias_causes.values.elements.get(&at) {
                known = Some(source.clone());
                break;
            }
            self.charge_alias_walk(1);
            chain.push(at);
            let holder = at.parent(ast).parent(ast);
            match holder.kind(ast) {
                SyntaxKind::BindingElement => at = holder,
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => break,
                _ => return None,
            }
        }
        let mut source = match known {
            Some(source) => source,
            None => {
                let outermost = chain.last().copied()?;
                self.declaration_source(outermost.parent(ast).parent(ast))?
            }
        };
        for at in chain.into_iter().rev() {
            source = self.element_of(source, at);
            self.alias_causes.values.elements.insert(at, source.clone());
        }
        Some(source)
    }

    /// The source of the pattern of the variable or parameter
    /// `declaration`: its annotation, its `for…of` head's iterated values
    /// (whole), or its initializer.
    fn declaration_source(&mut self, declaration: Node) -> Option<ElementSource> {
        let ast = self.ast;
        if declaration.type_(ast).is_some() {
            return Some(ElementSource {
                parts: Vec::new(),
                selected: Some(declaration.type_(ast)),
            });
        }
        if let Some(values) = self.decided_values(declaration) {
            return Some(ElementSource {
                parts: values,
                selected: None,
            });
        }
        let initializer = declaration.initializer(ast);
        initializer.is_some().then(|| ElementSource {
            parts: Vec::new(),
            selected: Some(initializer),
        })
    }

    /// The source of the binding element `at` of a pattern of the source
    /// `source`: its member at `at`'s key, and `at`'s default.
    fn element_of(&mut self, source: ElementSource, at: Node) -> ElementSource {
        let ast = self.ast;
        let ElementSource {
            mut parts,
            selected,
        } = source;
        self.charge_alias_walk(parts.len());
        let key = self.element_key(at);
        let selected = match (selected, key) {
            (Some(written), Some(key)) => match self.select(written, &key) {
                Some(member) => Some(member),
                None => {
                    parts.push(written);
                    None
                }
            },
            (Some(written), None) => {
                parts.push(written);
                None
            }
            (None, _) => None,
        };
        if at.initializer(ast).is_some() {
            parts.push(at.initializer(ast));
        }
        ElementSource { parts, selected }
    }

    /// The key of the binding element `at` in its pattern: its index in an
    /// array pattern (each pattern's indexed once), its property's name
    /// written literally in an object pattern; none for a rest element or
    /// a computed name.
    fn element_key(&mut self, at: Node) -> Option<Key> {
        let ast = self.ast;
        if at.dot_dot_dot_token(ast).is_some() {
            return None;
        }
        let pattern = at.parent(ast);
        if pattern.kind(ast) == SyntaxKind::ArrayBindingPattern {
            if !self.alias_causes.values.indexed_patterns.contains(&pattern) {
                let elements = pattern.elements(ast);
                self.charge_alias_walk(elements.len());
                for (index, element) in elements.iter().enumerate() {
                    self.alias_causes
                        .values
                        .pattern_index
                        .insert(element, index);
                }
                self.alias_causes.values.indexed_patterns.insert(pattern);
            }
            return self
                .alias_causes
                .values
                .pattern_index
                .get(&at)
                .copied()
                .map(Key::Index);
        }
        let name = if at.property_name(ast).is_some() {
            at.property_name(ast)
        } else {
            at.name(ast)
        };
        literal_name(ast, name).map(Key::Name)
    }

    /// The member of `source` at `key` where `source` writes it: an
    /// object literal's property, an array literal's element before any
    /// spread, a type literal's property, a tuple type's element before
    /// any rest (in parentheses, `satisfies` or `as const`). Each source's
    /// members are read once ([`Self::members_written`]).
    fn select(&mut self, source: Node, key: &Key) -> Option<Node> {
        let ast = self.ast;
        let node = self.written_source(source);
        let members = self.source_members(node)?;
        match (&*members, key) {
            (Written::Named(named), Key::Name(name)) => named.get(name).copied().flatten(),
            (Written::Indexed(indexed), Key::Index(index)) => {
                indexed.get(*index).copied().flatten()
            }
            _ => None,
        }
    }

    /// The node whose members `source` has, where they are written (I-535):
    /// through parentheses, `satisfies` and `as const`; a read of a name to
    /// its declaration's annotation, or, of none, to its initializer where
    /// nothing else assigns its type (no `for…of` head, no evolving
    /// variable); a call of a signature of no type parameters to its
    /// written return type, or to the one value its body returns. At most
    /// [`MAX_SOURCE_STEPS`] reads and calls, each charged.
    fn written_source(&mut self, source: Node) -> Node {
        let ast = self.ast;
        let mut node = source;
        let mut steps = 0usize;
        loop {
            self.charge_alias_walk(1);
            let next = match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                    Some(node.expression(ast))
                }
                SyntaxKind::ParenthesizedType => Some(node.type_(ast)),
                SyntaxKind::AsExpression if crate::ast::is_const_assertion(ast, node) => {
                    Some(node.expression(ast))
                }
                SyntaxKind::Identifier if steps < MAX_SOURCE_STEPS => {
                    steps = steps.saturating_add(1);
                    self.read_source(node)
                }
                SyntaxKind::CallExpression if steps < MAX_SOURCE_STEPS => {
                    steps = steps.saturating_add(1);
                    self.call_source(node)
                }
                _ => None,
            };
            match next {
                Some(next) if next.is_some() && !self.is_alias_walk_spent() => node = next,
                _ => return node,
            }
        }
    }

    /// Where the read `node` of a name takes its members from
    /// ([`Self::written_source`]).
    fn read_source(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.expression_facts(node)?.symbol?;
        if symbol.is_nil() || !self.is_own_declaration_of(symbol) {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
        ) || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
        {
            return None;
        }
        let annotation = declaration.type_(ast);
        if annotation.is_some() {
            return Some(annotation);
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || self.decided_values(declaration).is_some()
        {
            return None;
        }
        present(declaration.initializer(ast))
    }

    /// Where the call `node` takes its members from: its signature's
    /// written return type, or the one value its body returns, of a
    /// signature of no type parameters of its own or around it
    /// ([`Self::written_source`]).
    fn call_source(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let signature = self.expression_facts(node)?.signature?;
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil()
            || !self.checker.sig(signature).type_parameters.is_empty()
            || self.checker.get_signature_from_declaration(declaration) != signature
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::FunctionDeclaration
                    | SyntaxKind::FunctionExpression
                    | SyntaxKind::ArrowFunction
                    | SyntaxKind::MethodDeclaration
            )
            || declaration.asterisk_token(ast).is_some()
            || crate::ast::is_async_function(ast, declaration)
        {
            return None;
        }
        if let Some(written) = present(declaration.type_(ast)) {
            return Some(written);
        }
        match self.returned_values(declaration).as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// [`Self::members_written`] of `node`, found once per node.
    fn source_members(&mut self, node: Node) -> Option<std::rc::Rc<Written>> {
        if let Some(members) = self.alias_causes.values.written.get(&node) {
            return members.clone();
        }
        let members = self.members_written(node);
        self.alias_causes
            .values
            .written
            .insert(node, members.clone());
        members
    }

    /// The members `node` writes ([`Written`]), each read charged; `None`
    /// where it writes none a key can select (a member of a computed name,
    /// a spread before an element, a method).
    fn members_written(&mut self, node: Node) -> Option<std::rc::Rc<Written>> {
        let ast = self.ast;
        let written = match node.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => {
                let properties = node.properties(ast);
                self.charge_alias_walk(properties.len());
                let mut named = FxHashMap::default();
                for property in properties.iter() {
                    let value = match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => property.initializer(ast),
                        SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                        // (A spread, a method or an accessor may write it.)
                        _ => return None,
                    };
                    // (A later property of a name is the member.)
                    named.insert(literal_name(ast, property.name(ast))?, Some(value));
                }
                Written::Named(named)
            }
            SyntaxKind::TypeLiteral => {
                let members = node.members(ast);
                self.charge_alias_walk(members.len());
                let mut named = FxHashMap::default();
                for member in members.iter() {
                    if member.kind(ast) != SyntaxKind::PropertySignature {
                        return None;
                    }
                    let ty = member.type_(ast);
                    named.insert(
                        literal_name(ast, member.name(ast))?,
                        ty.is_some().then_some(ty),
                    );
                }
                Written::Named(named)
            }
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::TupleType => {
                let elements = node.elements(ast);
                self.charge_alias_walk(elements.len());
                let mut indexed = Vec::new();
                for element in elements.iter() {
                    let rest = matches!(
                        element.kind(ast),
                        SyntaxKind::SpreadElement | SyntaxKind::RestType
                    ) || (element.kind(ast) == SyntaxKind::NamedTupleMember
                        && element.dot_dot_dot_token(ast).is_some());
                    if rest {
                        break;
                    }
                    indexed.push(
                        (element.kind(ast) != SyntaxKind::OmittedExpression).then_some(element),
                    );
                }
                Written::Indexed(indexed)
            }
            _ => return None,
        };
        Some(std::rc::Rc::new(written))
    }

    /// The values that decide the declaration `declaration` where it does
    /// not hold them (a `for…of` head's variable, an evolving variable), as
    /// the covering walk's `value_decided` finds them, indexed once for the
    /// whole lowering in a walk of the script's source.
    fn decided_values(&mut self, declaration: Node) -> Option<Vec<Node>> {
        if self.alias_causes.values.decided.is_none() {
            let index = self.index_decided_values();
            self.alias_causes.values.decided = Some(index);
        }
        let count = self
            .alias_causes
            .values
            .decided
            .as_ref()
            .and_then(|decided| decided.get(&declaration))?
            .len();
        // (Each copy charged before it is made: past the budget, of its
        // own type.)
        self.charge_alias_walk(count);
        if self.is_alias_walk_spent() {
            return None;
        }
        self.alias_causes
            .values
            .decided
            .as_ref()
            .and_then(|decided| decided.get(&declaration))
            .cloned()
    }

    /// The index of [`Self::decided_values`]: every node of the script's
    /// source, each charged to the walks' budget.
    fn index_decided_values(&mut self) -> FxHashMap<Node, Vec<Node>> {
        let ast = self.ast;
        let mut decided: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
        let mut pending: Vec<Node> = self.modules.roots().collect();
        while let Some(node) = pending.pop() {
            self.charge_alias_walk(1);
            if let Some(found) = super::covering::value_decided(ast, self.checker, node) {
                for declaration in &found.declarations {
                    decided
                        .entry(*declaration)
                        .or_default()
                        .extend(found.values.iter().copied());
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        decided
    }

    /// The parts of the function, closure or method `node`: its
    /// parameters, type parameters and written return type, or, of none,
    /// the values it returns. A generator's value is of its own type (its
    /// result is of its yields too).
    fn function_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        // (A generator's result is of its yields too: of its own type. An
        // async function's is a promise of its returned values, which the
        // walk reads as it reads a function's; the lowering's refusal of
        // its form is its own, at its place, I-535.)
        if node.asterisk_token(ast).is_some() {
            return Parts::Own;
        }
        let mut parts = self.type_parts(node);
        if node.type_(ast).is_some() {
            return Parts::Made(parts);
        }
        // (Its result: its body, weighed once for every use.)
        let body = node.body(ast);
        if body.is_some() {
            parts.push(body);
        }
        Parts::Made(parts)
    }

    /// The values the function `node` of no written return type returns:
    /// an arrow function's expression body, or each `return`'s value in
    /// its body outside the functions and classes it declares, each
    /// statement charged to the walks' budget.
    fn returned_values(&mut self, node: Node) -> Vec<Node> {
        if let Some(count) = self.alias_causes.values.returned.get(&node).map(Vec::len) {
            // (Each copy charged before it is made.)
            self.charge_alias_walk(count);
            if self.is_alias_walk_spent() {
                return Vec::new();
            }
            return self
                .alias_causes
                .values
                .returned
                .get(&node)
                .cloned()
                .unwrap_or_default();
        }
        let values = self.find_returned_values(node);
        self.alias_causes
            .values
            .returned
            .insert(node, values.clone());
        values
    }

    /// [`Self::returned_values`] found in a walk of `node`'s body.
    fn find_returned_values(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let body = node.body(ast);
        if body.is_nil() {
            return Vec::new();
        }
        if body.kind(ast) != SyntaxKind::Block {
            return vec![body];
        }
        let mut values = Vec::new();
        let mut pending = vec![body];
        while let Some(at) = pending.pop() {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                break;
            }
            match at.kind(ast) {
                SyntaxKind::ReturnStatement => {
                    let value = at.expression(ast);
                    if value.is_some() {
                        values.push(value);
                    }
                }
                kind if crate::ast::is_function_like(ast, at) || is_class_like(kind) => {}
                _ if is_type_node(ast, at) => {}
                _ => {
                    at.for_each_child(ast, |child| {
                        pending.push(child);
                        false
                    });
                }
            }
        }
        values
    }

    /// Where the type of the call `node` is written: its type arguments,
    /// where it writes them (`new Map<string, S>()`), and the return type
    /// its signature's declaration writes, or of none the values it
    /// returns; of a call of an instance (a generic signature, a member of
    /// a generic type), also its arguments and its receiver, which
    /// instantiate it.
    pub(super) fn call_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let mut parts: Vec<Node> = node.type_arguments(ast).iter().collect();
        let Some(signature) = self
            .expression_facts(node)
            .and_then(|facts| facts.signature)
        else {
            return if parts.is_empty() {
                Parts::Own
            } else {
                Parts::Made(parts)
            };
        };
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::FunctionDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::FunctionExpression
                    | SyntaxKind::ArrowFunction
                    | SyntaxKind::CallSignature
                    | SyntaxKind::FunctionType
            )
        {
            return if parts.is_empty() {
                Parts::Own
            } else {
                Parts::Made(parts)
            };
        }
        let instance = !self.checker.sig(signature).type_parameters.is_empty()
            || self.checker.get_signature_from_declaration(declaration) != signature;
        // (A type argument inference may take from no argument, a default's
        // or a constraint's, is no part the walk reads: of its own type,
        // fail-safe.)
        if instance
            && node.type_arguments(ast).len() == 0
            && !self.is_inferred_from_arguments(declaration, node)
        {
            return Parts::Own;
        }
        let returned = declaration.type_(ast);
        if returned.is_some() {
            parts.push(returned);
        } else if declaration.body(ast).is_some()
            && declaration.asterisk_token(ast).is_nil()
            && !crate::ast::is_async_function(ast, declaration)
        {
            // (Its result: its body, weighed once for every call.)
            parts.push(declaration.body(ast));
        } else {
            return Parts::Own;
        }
        if instance {
            // (A tagged template's arguments are its substitutions.)
            let (arguments, callee): (Vec<Node>, Node) =
                if node.kind(ast) == SyntaxKind::TaggedTemplateExpression {
                    let template = node.template(ast);
                    let substitutions = if template.kind(ast) == SyntaxKind::TemplateExpression {
                        template
                            .template_spans(ast)
                            .nodes(ast)
                            .iter()
                            .map(|span| span.expression(ast))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    (substitutions, node.tag(ast))
                } else {
                    (node.arguments(ast).iter().collect(), node.expression(ast))
                };
            self.charge_alias_walk(arguments.len());
            // (Only the arguments and the receiver that instantiate a type
            // parameter the written result names, I-535; all of them where
            // the result is not written.)
            let reach = self.result_parameters(declaration);
            // (A tagged template's first parameter is its strings.)
            let offset = usize::from(node.kind(ast) == SyntaxKind::TaggedTemplateExpression);
            for (index, argument) in arguments.into_iter().enumerate() {
                let spread = argument.kind(ast) == SyntaxKind::SpreadElement;
                let reaches = spread
                    || reach
                        .as_ref()
                        .is_none_or(|reach| reach.reaches_argument(index.saturating_add(offset)));
                if !reaches {
                    continue;
                }
                parts.push(if spread {
                    argument.expression(ast)
                } else {
                    argument
                });
            }
            if matches!(
                callee.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) && reach.as_ref().is_none_or(|reach| reach.receiver)
            {
                parts.push(callee.expression(ast));
            }
        }
        Parts::Made(parts)
    }

    /// Whether every type parameter `declaration` declares is one its
    /// call `call` infers from an argument it is given: of no default and
    /// no constraint, written in a parameter's annotation that an argument
    /// is passed to (or a rest parameter's). Each parameter read charged.
    fn is_inferred_from_arguments(&mut self, declaration: Node, call: Node) -> bool {
        let ast = self.ast;
        let own: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        if own.iter().any(|parameter| {
            parameter.default_type(ast).is_some() || parameter.constraint(ast).is_some()
        }) {
            return false;
        }
        let given = if call.kind(ast) == SyntaxKind::TaggedTemplateExpression {
            usize::MAX
        } else {
            call.arguments(ast).len()
        };
        let symbols: Vec<SymbolId> = own
            .iter()
            .map(|parameter| self.checker.get_symbol_of_declaration(*parameter))
            .collect();
        let mut inferred = vec![false; own.len()];
        for (index, parameter) in declaration.parameters(ast).iter().enumerate() {
            let passed = index < given || parameter.dot_dot_dot_token(ast).is_some();
            let annotation = parameter.type_(ast);
            if !passed || annotation.is_nil() {
                continue;
            }
            let mut pending = vec![annotation];
            while let Some(at) = pending.pop() {
                self.charge_alias_walk(1);
                if self.is_alias_walk_spent() {
                    return false;
                }
                if at.kind(ast) == SyntaxKind::TypeReference {
                    let symbol = self.symbol_at(at.type_name(ast));
                    if let Some(at) = symbols.iter().position(|own| *own == symbol)
                        && let Some(flag) = inferred.get_mut(at)
                    {
                        *flag = true;
                    }
                }
                at.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        inferred.iter().all(|flag| *flag)
    }

    /// Which parameters of the generic signature `declaration` (and
    /// whether the receiver, which instantiates the type around it) its
    /// written result is made of: a parameter whose written type names a
    /// type parameter the result names; a parameter of no written type
    /// reaches. `None` where
    /// the result is not written, or written of a value (`typeof x`):
    /// every argument reaches. Each node read charged; kept per
    /// declaration.
    fn result_parameters(&mut self, declaration: Node) -> Option<std::rc::Rc<ResultReach>> {
        if let Some(known) = self.alias_causes.values.results.get(&declaration) {
            return known.clone();
        }
        let reach = self.result_parameters_of(declaration).map(std::rc::Rc::new);
        self.alias_causes
            .values
            .results
            .insert(declaration, reach.clone());
        reach
    }

    /// [`Self::result_parameters`], unkept.
    fn result_parameters_of(&mut self, declaration: Node) -> Option<ResultReach> {
        let ast = self.ast;
        let returned = declaration.type_(ast);
        if returned.is_nil() {
            return None;
        }
        // (The type parameters in scope: the signature's own, and those of
        // the class or interface it is a member of, the receiver's.)
        let own: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        let holder = declaration.parent(ast);
        let outer: Vec<Node> = if matches!(
            holder.kind(ast),
            SyntaxKind::ClassDeclaration
                | SyntaxKind::ClassExpression
                | SyntaxKind::InterfaceDeclaration
        ) {
            holder.type_parameters(ast).iter().collect()
        } else {
            Vec::new()
        };
        let declared: Vec<Node> = own.iter().chain(&outer).copied().collect();
        let symbols: Vec<SymbolId> = declared
            .iter()
            .map(|parameter| self.checker.get_symbol_of_declaration(*parameter))
            .collect();
        // (No bound is read: a call that infers a type parameter of a
        // constraint or a default is of its own type, `call_parts`, and
        // where the type arguments are written, or the receiver's, no
        // argument infers them.)
        let named = self.type_parameters_named(&symbols, returned)?;
        let mut parameters = Vec::new();
        let mut rest = false;
        for parameter in declaration.parameters(ast).iter() {
            // (No argument is passed to a `this` parameter.)
            if crate::ast::is_this_parameter(ast, parameter) {
                continue;
            }
            rest = parameter.dot_dot_dot_token(ast).is_some();
            let annotation = parameter.type_(ast);
            let reaches = annotation.is_nil()
                || self
                    .type_parameters_named(&symbols, annotation)
                    .is_none_or(|names| names.iter().zip(&named).any(|(a, b)| *a && *b));
            parameters.push(reaches);
        }
        // (A method of a type literal or an object literal: the type
        // parameters around it are not read, so its receiver reaches,
        // fail-safe.)
        let receiver = named.iter().skip(own.len()).any(|flag| *flag)
            || self.names_this_type(returned)
            || (!matches!(
                holder.kind(ast),
                SyntaxKind::ClassDeclaration
                    | SyntaxKind::ClassExpression
                    | SyntaxKind::InterfaceDeclaration
            ) && matches!(
                declaration.kind(ast),
                SyntaxKind::MethodSignature | SyntaxKind::CallSignature | SyntaxKind::FunctionType
            ));
        Some(ResultReach {
            parameters,
            rest,
            receiver,
        })
    }

    /// Which of the type parameters `symbols` the type node `node` names
    /// by a reference; `None` where it writes a value's type (`typeof x`)
    /// or past the walks' budget. Each node read charged.
    fn type_parameters_named(&mut self, symbols: &[SymbolId], node: Node) -> Option<Vec<bool>> {
        let ast = self.ast;
        let mut named = vec![false; symbols.len()];
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() || at.kind(ast) == SyntaxKind::TypeQuery {
                return None;
            }
            if at.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self.symbol_at(at.type_name(ast));
                if let Some(index) = symbols.iter().position(|own| *own == symbol)
                    && let Some(flag) = named.get_mut(index)
                {
                    *flag = true;
                }
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Some(named)
    }

    /// Whether the type node `node` writes the `this` type, each node read
    /// charged.
    fn names_this_type(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            self.charge_alias_walk(1);
            if at.kind(ast) == SyntaxKind::ThisType || self.is_alias_walk_spent() {
                return true;
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// The declaration of `symbol` where it names an interface of the
    /// script of no type parameters, whose members the walk reads.
    pub(super) fn script_interface(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::INTERFACE)
            || self
                .library
                .script()
                .and_then(|script| script.of_symbol(symbol))
                .is_none()
        {
            return None;
        }
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        (declaration.kind(ast) == SyntaxKind::InterfaceDeclaration
            && declaration.type_parameters(ast).is_empty())
        .then_some(declaration)
    }

    /// What the interface `declaration` (and the declarations it merges
    /// with) is written of: its members and the types it extends.
    pub(super) fn interface_parts(&mut self, declaration: Node) -> Vec<Node> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declarations = if symbol.is_nil() {
            vec![declaration]
        } else {
            self.checker
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .collect()
        };
        let mut parts = Vec::new();
        for declaration in declarations {
            if declaration.kind(ast) != SyntaxKind::InterfaceDeclaration {
                continue;
            }
            let members = declaration.members(ast);
            self.charge_alias_walk(members.len());
            parts.extend(members.iter());
            for clause in declaration.heritage_clauses(ast).nodes(ast).iter() {
                self.charge_alias_walk(1);
                parts.extend(clause.types(ast).nodes(ast).iter());
            }
        }
        parts
    }
}

/// The text of the property name `name` where it is written literally (an
/// identifier, a string or a numeric literal), else `None`.
fn literal_name(ast: &crate::ast::Ast, name: Node) -> Option<String> {
    (name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
        ))
    .then(|| name.text(ast).to_string())
}

/// Whether the type node `node` is a union, in parentheses.
fn is_union_type_node(ast: &crate::ast::Ast, node: Node) -> bool {
    super::alias_operators::skip_parenthesized_types(ast, node).kind(ast) == SyntaxKind::UnionType
}

/// Whether `kind` declares a class, whose members a function's returns
/// are not among.
fn is_class_like(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
    )
}
