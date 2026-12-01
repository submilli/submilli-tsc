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
//! What it does not tell (an async or generator function, a member of no
//! written type, a hole) is of its own type. Each node or member it reads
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
use super::script::Lowerer;
use crate::ast::is_type_node;
use crate::prelude::{Node, NodeFlags, SymbolFlags, SymbolId, SyntaxKind};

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
            SyntaxKind::ObjectLiteralExpression => {
                let mut parts = Vec::new();
                for member in node.properties(ast).iter() {
                    match member.kind(ast) {
                        SyntaxKind::PropertyAssignment => parts.push(member.initializer(ast)),
                        // (A shorthand's default, the pin's TS1312 outside a
                        // pattern, is of its type too.)
                        SyntaxKind::ShorthandPropertyAssignment => {
                            parts.push(member.name(ast));
                            let default = member.object_assignment_initializer(ast);
                            if default.is_some() {
                                parts.push(default);
                            }
                        }
                        SyntaxKind::SpreadAssignment => parts.push(member.expression(ast)),
                        // A method: of its parameters and its written or
                        // returned types.
                        SyntaxKind::MethodDeclaration => parts.push(member),
                        // (An accessor: the lowering refuses it in a
                        // literal whatever its type is.)
                        SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                            return Parts::Refused;
                        }
                        _ => return Parts::Own,
                    }
                }
                Parts::Made(parts)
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
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return if node.kind(ast) == SyntaxKind::ElementAccessExpression {
                Parts::Made(vec![receiver])
            } else {
                Parts::Own
            };
        };
        self.member_parts(symbol, receiver, Some(node))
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
            Some(written) => Parts::Made(vec![written, receiver]),
            None => Parts::Own,
        }
    }

    /// Whether `symbol`'s value declaration is its own (not an instance's
    /// member: a member of a generic type read at its type arguments).
    fn is_own_declaration_of(&mut self, symbol: SymbolId) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        !declaration.is_nil() && self.checker.get_symbol_of_declaration(declaration) == symbol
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
                let initializer = declaration.initializer(ast);
                if annotation.is_some() {
                    // A `const` of a union annotation is read at its
                    // initializer's type (the assignment's narrowing,
                    // `getAssignmentReducedType`), where the read is of it.
                    if let Some(read) = read
                        && initializer.is_some()
                        && self.is_read_at_initializer(declaration, read)
                    {
                        return Parts::Made(vec![initializer]);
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
            SyntaxKind::BindingElement => Parts::Made(vec![declaration]),
            _ => Parts::Own,
        }
    }

    /// Whether `read` of the `const` `declaration`, of a union annotation,
    /// is of its initializer's type: the assignment's narrowing of the
    /// declared union, whose members the initializer's parts are.
    fn is_read_at_initializer(&mut self, declaration: Node, read: Node) -> bool {
        let ast = self.ast;
        let list = declaration.parent(ast);
        let is_const = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && list.kind(ast) == SyntaxKind::VariableDeclarationList
            && list.flags(ast).intersects(NodeFlags::CONST);
        let mut annotation = declaration.type_(ast);
        while annotation.kind(ast) == SyntaxKind::ParenthesizedType {
            annotation = annotation.type_(ast);
        }
        if !is_const || annotation.kind(ast) != SyntaxKind::UnionType {
            return false;
        }
        // (TypeScript's flow container of the read, extended through the
        // closures, literal methods and accessors around it to the
        // declaration's, as `checkIdentifier` does for a `const`: a read
        // in a function declaration or a class's method is of the declared
        // type, not narrowed.)
        let declared_in = self.checker.get_control_flow_container(declaration);
        let mut flow = self.checker.get_control_flow_container(read);
        while flow != declared_in
            && flow.is_some()
            && (crate::ast::is_function_expression_or_arrow_function(ast, flow)
                || crate::ast::is_object_literal_or_class_expression_method_or_accessor(ast, flow))
        {
            self.charge_alias_walk(1);
            flow = self.checker.get_control_flow_container(flow);
        }
        if flow != declared_in {
            return false;
        }
        let read_type = self.expression_facts(read).map(|facts| facts.ty);
        let initial = self
            .expression_facts(declaration.initializer(ast))
            .map(|facts| facts.ty);
        read_type.is_some() && read_type == initial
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
        let mut node = source;
        loop {
            node = match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                    node.expression(ast)
                }
                SyntaxKind::ParenthesizedType => node.type_(ast),
                SyntaxKind::AsExpression if crate::ast::is_const_assertion(ast, node) => {
                    node.expression(ast)
                }
                _ => break,
            };
        }
        let members = match self.alias_causes.values.written.get(&node) {
            Some(members) => members.clone(),
            None => {
                let members = self.members_written(node);
                self.alias_causes
                    .values
                    .written
                    .insert(node, members.clone());
                members
            }
        };
        match (&*members?, key) {
            (Written::Named(named), Key::Name(name)) => named.get(name).copied().flatten(),
            (Written::Indexed(indexed), Key::Index(index)) => {
                indexed.get(*index).copied().flatten()
            }
            _ => None,
        }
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
        let mut pending = vec![self.root];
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
    /// the values it returns. An async function's or a generator's value
    /// is refused for itself (fail-safe: its result is not its returned
    /// values', and the lowering need not take its form).
    fn function_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        if node.asterisk_token(ast).is_some() || crate::ast::is_async_function(ast, node) {
            return Parts::Refused;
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
            for argument in arguments {
                parts.push(if argument.kind(ast) == SyntaxKind::SpreadElement {
                    argument.expression(ast)
                } else {
                    argument
                });
            }
            if matches!(
                callee.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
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
                    let symbol = self.checker.get_symbol_at_location(at.type_name(ast), true);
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

/// Whether `kind` declares a class, whose members a function's returns
/// are not among.
fn is_class_like(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
    )
}
