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
//! INT-114 (I-549, I-551): a later spread, by its written members or its
//! type's properties, and a computed key of one literal override; a call of
//! no written return type is of what its function returns, by the type
//! parameters that names, one of written type arguments of them and the
//! defaults past them; a comma and an assignment are of their right
//! operand, a short circuit of the operand its left one leaves; a field of
//! no written type is of its initializer. The flow of a name's values is
//! `alias_flows`'.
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
use crate::prelude::{
    FlowNodeId, ModifierFlags, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind,
    TypeData, TypeFacts, TypeFlags, TypeId,
};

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
    /// walk began at (`alias_flows`): a later read whose walk
    /// meets the node takes them.
    pub(super) flows: FxHashMap<(SymbolId, FlowNodeId), Option<std::rc::Rc<[Node]>>>,
    /// What each signature declaration's written result is made of
    /// ([`Lowerer::result_parameters`]), the same at every call.
    results: FxHashMap<Node, Option<std::rc::Rc<ResultReach>>>,
}

/// What the members a spread copies are found in
/// ([`Lowerer::spread_source`]): the node that writes them, or a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum SpreadSource {
    Written(Node),
    Typed(TypeId),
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

impl ElementSource {
    /// The source `source`, whose members a step may select.
    pub(super) fn of(source: Node) -> Self {
        ElementSource {
            parts: Vec::new(),
            selected: Some(source),
        }
    }

    /// The source `source`, taken whole by every step.
    pub(super) fn whole(source: Node) -> Self {
        ElementSource {
            parts: vec![source],
            selected: None,
        }
    }

    /// Everything the element's type is found in.
    pub(super) fn into_parts(self) -> Vec<Node> {
        self.parts.into_iter().chain(self.selected).collect()
    }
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
    /// Of each type parameter the signature declares, whether its result
    /// names it.
    named: Vec<bool>,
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
pub(super) enum Key {
    /// A property's name.
    Name(String),
    /// An array pattern's element at its index.
    Index(usize),
}

impl Lowerer<'_, '_> {
    /// The parts of the value `node` (`alias_roots`' `parts_of`).
    pub(super) fn value_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        // (The name of a class's method or getter of no written result,
        // refused for it: of the values its body returns, I-551.)
        let holder = node.parent(ast);
        if matches!(
            holder.kind(ast),
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor
        ) && holder.name(ast) == node
            && holder.type_(ast).is_nil()
            && holder.body(ast).is_some()
            && holder.asterisk_token(ast).is_nil()
        {
            return Parts::Of(vec![holder.body(ast)]);
        }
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
                let branches = vec![node.when_true(ast), node.when_false(ast)];
                Parts::Made(self.in_union_order(branches))
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                ) =>
            {
                let operands = self.short_circuit_parts(node);
                Parts::Made(self.in_union_order(operands))
            }
            // A comma's value is its right operand's, and so is an
            // assignment's.
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::CommaToken | SyntaxKind::EqualsToken
                ) =>
            {
                Parts::Made(vec![node.right(ast)])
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

    /// The operands the value of the `&&`, `||` or `??` `node` may be of,
    /// as the checker types it by its left operand's type: an object's is
    /// always truthy, so an `||` of one is of it alone and an `&&` of its
    /// right operand's, and so is a `??` of a left operand that is never
    /// `null` or `undefined`. (The type an alias's fix gives a primitive is
    /// not known here: both.)
    fn short_circuit_parts(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let (left, right) = (node.left(ast), node.right(ast));
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return vec![left, right];
        };
        match node.operator_token(ast).kind(ast) {
            SyntaxKind::QuestionQuestionToken => {
                let nullish = TypeFacts::EQ_UNDEFINED | TypeFacts::EQ_NULL;
                if self.checker.has_type_facts(ty, nullish) {
                    vec![left, right]
                } else {
                    vec![left]
                }
            }
            operator if self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT) => {
                vec![if operator == SyntaxKind::BarBarToken {
                    left
                } else {
                    right
                }]
            }
            _ => vec![left, right],
        }
    }

    /// The parts of the object literal `node`: each member's value no later
    /// member of its name overrides, a method's or an accessor's type, and
    /// of a spread the members of its source so kept (all of it where its
    /// members are not written, I-535, I-549).
    fn object_literal_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let members: Vec<Node> = node.properties(ast).iter().collect();
        // (The last member that declares each name: what overrides one
        // before it.)
        let mut last: FxHashMap<String, usize> = FxHashMap::default();
        let mut last_named = None;
        // (From the last on: a source spread again after it writes its names
        // there, so each source's are read once.)
        let mut last_spread: FxHashMap<SpreadSource, usize> = FxHashMap::default();
        for (index, member) in members.iter().enumerate().rev() {
            self.charge_alias_walk(1);
            // (The first member writes over none: `{ ...a, x: 1 }`.)
            if index == 0 {
                break;
            }
            let names = if member.kind(ast) == SyntaxKind::SpreadAssignment {
                let Some(source) = self.spread_source(member.expression(ast)) else {
                    continue;
                };
                if last_spread.contains_key(&source) {
                    continue;
                }
                last_spread.insert(source, index);
                self.names_spread_over(source)
            } else {
                self.declared_name(member.name(ast)).into_iter().collect()
            };
            for name in names {
                last.entry(name).or_insert(index);
                last_named.get_or_insert(index);
            }
        }
        // (Of each type spread, the member before which it is overridden.)
        let mut before: FxHashMap<TypeId, usize> = FxHashMap::default();
        let mut parts = Vec::new();
        for (index, member) in members.into_iter().enumerate() {
            let overridden = member.kind(ast) != SyntaxKind::SpreadAssignment
                && self
                    .declared_name(member.name(ast))
                    .is_some_and(|name| last.get(&name).is_some_and(|last| *last > index));
            // (An accessor's other half is no other member of its name.)
            if overridden
                && !matches!(
                    member.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                )
            {
                continue;
            }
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
                    let source = self.spread_source(spread);
                    // (A written source spread again later: each member of
                    // it is overridden, or a part there.)
                    if let Some(source @ SpreadSource::Written(_)) = source
                        && last_spread.get(&source).is_some_and(|last| *last > index)
                    {
                        continue;
                    }
                    // (None is overridden past the last member that
                    // declares a name.)
                    let kept = last_named
                        .is_some_and(|last_named| last_named > index)
                        .then(|| self.members_not_overridden(spread, index, &last))
                        .flatten();
                    match kept {
                        Some(kept) => parts.extend(kept),
                        None if self.overridden_before(spread, &last, &mut before) > index => {}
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

    /// The name a member of an object literal of the name `name` declares:
    /// written literally, or a computed key's whose type is one string or
    /// number literal (`[key]` of a `const key = "j"`, TypeScript's late
    /// bound name).
    fn declared_name(&mut self, name: Node) -> Option<String> {
        let ast = self.ast;
        if let Some(name) = literal_name(ast, name) {
            return Some(name);
        }
        let name = present(name)?;
        if name.kind(ast) != SyntaxKind::ComputedPropertyName {
            return None;
        }
        let key = self.expression_facts(name.expression(ast))?.ty;
        self.checker
            .ty(key)
            .flags
            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
            .then(|| self.checker.get_property_name_from_type_exported(key))
    }

    /// What the members the spread of `spread` copies are found in: the
    /// node that writes them ([`Self::source_members`]), else its type.
    fn spread_source(&mut self, spread: Node) -> Option<SpreadSource> {
        let source = self.written_source(spread);
        if let Some(Written::Named(_)) = self.source_members(source).as_deref() {
            return Some(SpreadSource::Written(source));
        }
        self.expression_facts(spread)
            .map(|facts| SpreadSource::Typed(facts.ty))
    }

    /// The names a spread of `source` surely writes over those of the
    /// members before it: its members, where they are written, but an
    /// optional one, whose value may be the earlier member's; elsewhere the
    /// properties of its type ([`Self::properties_spread_over`]). Each
    /// charged.
    fn names_spread_over(&mut self, source: SpreadSource) -> Vec<String> {
        let ast = self.ast;
        let source = match source {
            SpreadSource::Written(source) => source,
            SpreadSource::Typed(ty) => return self.properties_spread_over(ty),
        };
        let members = self.source_members(source);
        let Some(Written::Named(named)) = members.as_deref() else {
            return Vec::new();
        };
        self.charge_alias_walk(named.len());
        named
            .iter()
            .filter(|(_, value)| {
                value.is_some_and(|value| {
                    let member = value.parent(ast);
                    member.kind(ast) != SyntaxKind::PropertySignature
                        || member.question_token(ast).is_nil()
                })
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The names of the properties the checker's type `ty` of a spread
    /// source surely has and a spread copies, where it is an object type
    /// (a class's instance, an application's): none optional, private or
    /// protected, and no method or accessor, whose place on the instance
    /// or its class this does not ask. Each charged.
    fn properties_spread_over(&mut self, ty: TypeId) -> Vec<String> {
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            || self.checker.is_generic_mapped_type(ty)
        {
            return Vec::new();
        }
        let properties = self.checker.get_properties_of_type(ty).to_vec();
        self.charge_alias_walk(properties.len());
        let mut names = Vec::new();
        for property in properties {
            let flags = self.checker.sym(property).flags;
            let hidden = self
                .checker
                .get_declaration_modifier_flags_from_symbol(property)
                .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED);
            if flags.intersects(SymbolFlags::PROPERTY)
                && !flags.intersects(SymbolFlags::OPTIONAL)
                && !hidden
            {
                let name = self.ast.names.text(&self.checker.sym(property).name);
                names.push(crate::sources::literal_text(name));
            }
        }
        names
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

    /// The index in the literal of the member before which later ones write
    /// over every property of the spread source `spread` (`last`: the last
    /// member declaring each name), by the checker's type of it: an object
    /// type of properties alone, or a union of them; 0 where none does.
    /// Found once per type (`found`), each property charged.
    fn overridden_before(
        &mut self,
        spread: Node,
        last: &FxHashMap<String, usize>,
        found: &mut FxHashMap<TypeId, usize>,
    ) -> usize {
        let Some(ty) = self.expression_facts(spread).map(|facts| facts.ty) else {
            return 0;
        };
        if let Some(before) = found.get(&ty) {
            return *before;
        }
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        let mut before = usize::MAX;
        for member in members {
            if !self.checker.ty(member).flags.intersects(TypeFlags::OBJECT)
                || !self.checker.get_index_infos_of_type(member).is_empty()
            {
                before = 0;
                break;
            }
            // (One of more properties than the names later members declare
            // keeps one of them.)
            let properties = self.checker.get_properties_of_type(member);
            if properties.len() > last.len() {
                before = 0;
                break;
            }
            let properties = properties.to_vec();
            self.charge_alias_walk(properties.len());
            for property in properties {
                let name = self.ast.names.text(&self.checker.sym(property).name);
                let over = last.get(crate::sources::literal_text(name).as_str());
                before = before.min(over.copied().unwrap_or(0));
            }
        }
        found.insert(ty, before);
        before
    }

    /// The parts of the read `node` of a name: where its declaration
    /// writes its type.
    fn read_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        // (The name a `for…of` assigns: of the values iterated.)
        let parent = node.parent(ast);
        if parent.kind(ast) == SyntaxKind::ForOfStatement
            && parent.initializer(ast) == node
            && let Some(values) = self.assigned_to_target(node)
        {
            return Parts::Made(values);
        }
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return self.declared_parts(symbol, Some(node));
        }
        // (A declaration's name, refused for the declaration's type: a
        // `for…of` head's variable.)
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
    /// element or a name read through an index signature, of the receiver.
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
            // (Through an index signature: of the receiver.)
            return Parts::Made(vec![receiver]);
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
    pub(super) fn is_declared_of_type_variables(&mut self, declaration: Node) -> bool {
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
                    // (the assignment's narrowing, `getAssignmentReducedType`),
                    // but one an `any` takes whole.
                    let declared = self.checker.get_type_of_symbol(symbol);
                    if let Some(read) = read
                        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                        && is_union_type_node(ast, annotation)
                        && !self.checker.ty(declared).flags.intersects(TypeFlags::ANY)
                        && let Some(values) = self.flow_values(declaration, read)
                    {
                        return Parts::Made(values);
                    }
                    return Parts::Made(vec![annotation]);
                }
                // (A field of no written type is of its initializer's.)
                if declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                    && declaration.initializer(ast).is_some()
                {
                    return Parts::Made(vec![declaration]);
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
            // (An accessor's: of the type its getter writes.)
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                let written = self
                    .checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .copied()
                    .filter(|declaration| declaration.kind(ast) == SyntaxKind::GetAccessor)
                    .find_map(|getter| present(getter.type_(ast)));
                written.map_or(Parts::Own, |written| Parts::Made(vec![written]))
            }
            _ => Parts::Own,
        }
    }

    /// The parts of the binding element `element`'s member of its
    /// declaration's initializer (its initial type, which narrows a union
    /// its annotation declares it of), and the defaults on the way; `None`
    /// where its outermost holder is no variable of an initializer.
    pub(super) fn initializer_element(&mut self, element: Node) -> Option<Vec<Node>> {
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
        let mut source = ElementSource::of(initializer);
        for at in chain.into_iter().rev() {
            source = self.element_of(source, at);
        }
        Some(source.into_parts())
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
            Some(source) => Parts::Made(source.into_parts()),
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
            return Some(ElementSource::of(declaration.type_(ast)));
        }
        if let Some(values) = self.decided_values(declaration) {
            return Some(ElementSource {
                parts: values,
                selected: None,
            });
        }
        let initializer = declaration.initializer(ast);
        initializer
            .is_some()
            .then(|| ElementSource::of(initializer))
    }

    /// The source of the binding element `at` of a pattern of the source
    /// `source`: its member at `at`'s key, and `at`'s default.
    fn element_of(&mut self, source: ElementSource, at: Node) -> ElementSource {
        let key = self.element_key(at);
        self.step_source(source, key.as_ref(), present(at.initializer(self.ast)))
    }

    /// The source of a pattern's element of the source `source`: its member
    /// at `key` (the source whole where there is no key, or it writes no
    /// such member), and the element's `default`.
    pub(super) fn step_source(
        &mut self,
        source: ElementSource,
        key: Option<&Key>,
        default: Option<Node>,
    ) -> ElementSource {
        let ElementSource {
            mut parts,
            selected,
        } = source;
        self.charge_alias_walk(parts.len());
        let member = match (selected, key) {
            (Some(written), Some(key)) => self.select(written, key),
            _ => None,
        };
        if member.is_none() {
            parts.extend(selected);
        }
        parts.extend(default);
        ElementSource {
            parts,
            selected: member,
        }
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
                    named.insert(self.declared_name(property.name(ast))?, Some(value));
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
        if node.kind(ast) == SyntaxKind::NewExpression
            && let Some(parts) = self.new_of_root_parts(node)
        {
            return parts;
        }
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
        let mut bounds = Vec::new();
        if instance && node.type_arguments(ast).len() == 0 {
            match self.inferred_from_arguments(declaration, node) {
                Some(found) => bounds = found,
                None => return Parts::Own,
            }
        } else if instance {
            // (A type parameter past the written type arguments is of its
            // default.)
            let written = node.type_arguments(ast).len();
            let parameters = declaration.type_parameters(ast);
            self.charge_alias_walk(parameters.len());
            bounds = parameters
                .iter()
                .enumerate()
                .skip(written)
                .filter_map(|(index, parameter)| {
                    present(parameter.default_type(ast)).map(|default| (index, default))
                })
                .collect();
        }
        let returned = declaration.type_(ast);
        if returned.is_some() {
            // (An `any` the script writes there is reported there: the
            // root of the result's refusal, as a refused alias is.)
            if writes_any_whole(ast, returned)
                && crate::ast::get_source_file_of_node(ast, returned)
                    == crate::ast::get_source_file_of_node(ast, node)
            {
                return Parts::Alias;
            }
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
            // (And the bounds inference may fall back to.)
            for (index, bound) in bounds {
                if reach
                    .as_ref()
                    .is_none_or(|reach| reach.named.get(index).copied().unwrap_or(true))
                {
                    parts.push(bound);
                }
            }
            // (A tagged template's first parameter is its strings.)
            let offset = usize::from(node.kind(ast) == SyntaxKind::TaggedTemplateExpression);
            // (Written type arguments are inferred from no argument.)
            let inferring = node.type_arguments(ast).len() == 0;
            for (index, argument) in arguments.into_iter().filter(|_| inferring).enumerate() {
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

    /// The parts of the `new` `node` of a class of the script that is a
    /// root ([`Self::is_root_declaration`]), as a reference to it: the
    /// alias's, and of its written type arguments, or of the arguments that
    /// infer them (a generic one's, `Self::is_generic_root`, I-551). `None`
    /// of any other. Each argument read charged.
    fn new_of_root_parts(&mut self, node: Node) -> Option<Parts> {
        let ast = self.ast;
        let (class, written) = self.constructed_name(node);
        if self.is_root_declaration(class) {
            return Some(Parts::Alias);
        }
        if !self.is_refused_through_alias(class) {
            return None;
        }
        if !written.is_empty() {
            return Some(Parts::Root(written));
        }
        let declaration = self.checker.sym(class).value_declaration;
        let symbols: Vec<SymbolId> = declaration
            .type_parameters(ast)
            .iter()
            .map(|parameter| self.checker.get_symbol_of_declaration(parameter))
            .collect();
        let parameters: Vec<Node> = declaration
            .members(ast)
            .iter()
            .find(|member| member.kind(ast) == SyntaxKind::Constructor)
            .map(|constructor| constructor.parameters(ast).iter().collect())
            .unwrap_or_default();
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        self.charge_alias_walk(
            declaration
                .members(ast)
                .len()
                .saturating_add(arguments.len()),
        );
        let mut inferring = Vec::new();
        for (index, argument) in arguments.into_iter().enumerate() {
            let annotation = parameters
                .get(index)
                .and_then(|parameter| present(parameter.type_(ast)));
            // (An argument of no such parameter, a spread's or a rest's, or
            // a base's constructor's: taken to infer one, fail-safe.)
            let infers = annotation.is_none_or(|annotation| {
                self.type_parameters_named(&symbols, annotation)
                    .is_none_or(|named| named.contains(&true))
            });
            if infers {
                inferring.push(argument);
            }
        }
        Some(Parts::Root(inferring))
    }

    /// The name the `new` `node` constructs, out of parentheses and at the
    /// type arguments written, there or on the callee (`new
    /// (G<number>)(3)`): the nil symbol where the callee is no name.
    pub(super) fn constructed_name(&mut self, node: Node) -> (SymbolId, Vec<Node>) {
        let ast = self.ast;
        let mut written: Vec<Node> = node.type_arguments(ast).iter().collect();
        let mut callee = super::expressions::skip_parentheses(ast, node.expression(ast));
        // (Down the source, bounded by its size.)
        while callee.kind(ast) == SyntaxKind::ExpressionWithTypeArguments {
            if written.is_empty() {
                written = callee.type_arguments(ast).iter().collect();
            }
            callee = super::expressions::skip_parentheses(ast, callee.expression(ast));
        }
        let symbol = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)
            .unwrap_or_default();
        (symbol, written)
    }

    /// Where every type parameter `declaration` declares is one its call
    /// `call` infers from an argument it is given (written in a parameter's
    /// annotation that an argument is passed to, or a rest parameter's),
    /// the constraints and defaults inference may fall back to, each with
    /// the index of its type parameter: of one no such annotation is alone
    /// (a parameter `x: T` infers `T` from its argument whatever its
    /// bounds are; one that does not fit them is the pin's error). `None`
    /// where one is inferred from no argument. Each node read charged.
    fn inferred_from_arguments(
        &mut self,
        declaration: Node,
        call: Node,
    ) -> Option<Vec<(usize, Node)>> {
        let ast = self.ast;
        let own: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        let given = if call.kind(ast) == SyntaxKind::TaggedTemplateExpression {
            usize::MAX
        } else {
            call.arguments(ast).len()
        };
        let symbols: Vec<SymbolId> = own
            .iter()
            .map(|parameter| self.checker.get_symbol_of_declaration(*parameter))
            .collect();
        // (Of each type parameter: inferred, and inferred alone.)
        let mut inferred = vec![(false, false); own.len()];
        for (index, parameter) in declaration.parameters(ast).iter().enumerate() {
            let rest = parameter.dot_dot_dot_token(ast).is_some();
            let passed = index < given || rest;
            let annotation = parameter.type_(ast);
            if !passed || annotation.is_nil() {
                continue;
            }
            let whole = super::alias_operators::skip_parenthesized_types(ast, annotation);
            let mut pending = vec![annotation];
            while let Some(at) = pending.pop() {
                self.charge_alias_walk(1);
                if self.is_alias_walk_spent() {
                    return None;
                }
                if at.kind(ast) == SyntaxKind::TypeReference {
                    let symbol = self.symbol_at(at.type_name(ast));
                    if let Some(position) = symbols.iter().position(|own| *own == symbol)
                        && let Some(flags) = inferred.get_mut(position)
                    {
                        flags.0 = true;
                        flags.1 |= at == whole && !rest;
                    }
                }
                at.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        if !inferred.iter().all(|(found, _)| *found) {
            return None;
        }
        let mut bounds = Vec::new();
        for (index, (parameter, (_, alone))) in own.into_iter().zip(inferred).enumerate() {
            if !alone {
                let written = [parameter.constraint(ast), parameter.default_type(ast)];
                bounds.extend(
                    written
                        .into_iter()
                        .filter(|bound| bound.is_some())
                        .map(|bound| (index, bound)),
                );
            }
        }
        Some(bounds)
    }

    /// Which parameters of the generic signature `declaration` (and
    /// whether the receiver, which instantiates the type around it) its
    /// written result is made of: a parameter whose written type names a
    /// type parameter the result names; a parameter of no written type
    /// reaches. A result of no written type is read by the checker's
    /// inferred one (I-549). `None` where that does not tell
    /// ([`Self::type_parameters_held`]): every argument reaches. Each node
    /// read charged; kept per declaration.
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
        let returned = present(declaration.type_(ast));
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
        // (No bound is read: a call's own are its parts, `call_parts`, and
        // where the type arguments are written, or the receiver's, no
        // argument infers them.)
        let named = match returned {
            Some(returned) => self.type_parameters_named(&symbols, returned)?,
            None => {
                let signature = self.checker.get_signature_from_declaration(declaration);
                let inferred = self.checker.get_return_type_of_signature(signature);
                self.type_parameters_held(&symbols, inferred)?
            }
        };
        let mut parameters = Vec::new();
        let mut rest = false;
        for parameter in declaration.parameters(ast).iter() {
            // (No argument is passed to a `this` parameter.)
            if crate::ast::is_this_parameter(ast, parameter) {
                continue;
            }
            rest = parameter.dot_dot_dot_token(ast).is_some();
            // (One of no annotation is of its default's type, which the
            // checker gives it, `y = x`, I-549.)
            let names = match present(parameter.type_(ast)) {
                Some(annotation) => self.type_parameters_named(&symbols, annotation),
                None => {
                    let symbol = self.checker.get_symbol_of_declaration(parameter);
                    let ty = self.checker.get_type_of_symbol(symbol);
                    self.type_parameters_held(&symbols, ty)
                }
            };
            let reaches = names.is_none_or(|names| names.iter().zip(&named).any(|(a, b)| *a && *b));
            parameters.push(reaches);
        }
        // (A method of a type literal or an object literal: the type
        // parameters around it are not read, so its receiver reaches,
        // fail-safe.)
        let receiver = named.iter().skip(own.len()).any(|flag| *flag)
            || returned.is_none_or(|returned| self.names_this_type(returned))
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
            named: named.into_iter().take(own.len()).collect(),
        })
    }

    /// Which of the type parameters `symbols` the type node `node` names by
    /// a reference, or through a value's type it writes (`typeof x`, by the
    /// checker's type of it); `None` where that does not tell, or past the
    /// walks' budget. Each node read charged.
    fn type_parameters_named(&mut self, symbols: &[SymbolId], node: Node) -> Option<Vec<bool>> {
        let ast = self.ast;
        let mut named = vec![false; symbols.len()];
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            if at.kind(ast) == SyntaxKind::TypeQuery {
                let queried = self.checker.get_type_from_type_node(at);
                let held = self.type_parameters_held(symbols, queried)?;
                for (flag, held) in named.iter_mut().zip(held) {
                    *flag |= held;
                }
                continue;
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

    /// Which of the type parameters `symbols` the checker's type `ty`
    /// holds: as itself, in a union's or an intersection's members, a
    /// reference's type arguments (an array's, a tuple's, an interface's),
    /// or an anonymous object type's properties and call signatures. `None`
    /// where a part that may hold one is of another form, or past the
    /// walks' budget. Each part charged.
    fn type_parameters_held(&mut self, symbols: &[SymbolId], ty: TypeId) -> Option<Vec<bool>> {
        let mut held = vec![false; symbols.len()];
        let mut seen = rustc_hash::FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) || !self.checker.could_contain_type_variables(ty) {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            let data = self.checker.ty(ty);
            let (flags, object_flags) = (data.flags, data.object_flags);
            if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let symbol = data.symbol;
                let index = symbols.iter().position(|own| *own == symbol)?;
                if let Some(flag) = held.get_mut(index) {
                    *flag = true;
                }
            } else if let Some(composite) = data.data.as_union_or_intersection_type() {
                pending.extend(composite.types.iter().copied());
            } else if object_flags.intersects(ObjectFlags::REFERENCE) {
                pending.extend(self.checker.get_type_arguments(ty).iter().copied());
            } else if object_flags.intersects(ObjectFlags::ANONYMOUS)
                && self
                    .checker
                    .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
                    .is_empty()
                && self.checker.get_index_infos_of_type(ty).is_empty()
            {
                let mut members: Vec<SymbolId> = self
                    .checker
                    .get_properties_of_type(ty)
                    .iter()
                    .copied()
                    .collect();
                let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
                for signature in signatures.iter() {
                    members.extend(self.checker.sig(*signature).parameters.iter().copied());
                    pending.push(self.checker.get_return_type_of_signature(*signature));
                }
                self.charge_alias_walk(members.len());
                for member in members {
                    pending.push(self.checker.get_type_of_symbol(member));
                }
            } else {
                return None;
            }
        }
        Some(held)
    }

    /// Whether the type node `node` writes the `this` type, each node read
    /// charged.
    pub(super) fn names_this_type(&mut self, node: Node) -> bool {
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
        self.interface_declaration(symbol)
            .filter(|declaration| declaration.type_parameters(ast).is_empty())
    }

    /// The declaration of `symbol` where it names an interface of the
    /// script, generic or not.
    pub(super) fn interface_declaration(&self, symbol: SymbolId) -> Option<Node> {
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
        (declaration.kind(ast) == SyntaxKind::InterfaceDeclaration).then_some(declaration)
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

/// The text of the property name `name` where it is written literally: an
/// identifier, a string or a numeric literal, or one of these literals in
/// brackets (`["b"]`); else `None`.
pub(super) fn literal_name(ast: &crate::ast::Ast, name: Node) -> Option<String> {
    let name = present(name)?;
    let literal = if name.kind(ast) == SyntaxKind::ComputedPropertyName {
        let key = name.expression(ast);
        if key.kind(ast) == SyntaxKind::Identifier {
            return None;
        }
        key
    } else {
        name
    };
    matches!(
        literal.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
    .then(|| literal.text(ast).to_string())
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

/// Whether the type node `node` writes `any`, or a union of it (which is
/// `any`).
fn writes_any_whole(ast: &crate::ast::Ast, node: Node) -> bool {
    let is_any = |node| {
        super::alias_operators::skip_parenthesized_types(ast, node).kind(ast)
            == SyntaxKind::AnyKeyword
    };
    let node = super::alias_operators::skip_parenthesized_types(ast, node);
    is_any(node)
        || (node.kind(ast) == SyntaxKind::UnionType
            && node.types(ast).nodes(ast).iter().any(is_any))
}
