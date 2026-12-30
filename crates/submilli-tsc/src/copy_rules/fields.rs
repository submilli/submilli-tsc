//! What a program writes of its values' members, and what runs with no call to
//! show for it (I-2547, I-2549):
//!
//! - the fields that hold what a constructor was given, and nothing else ever:
//!   a `this.v` that one statement of its class's constructor writes, `this.v =
//!   v;`, before anything may read it, or that is a parameter's property, and
//!   that no other write of the program may be of. A test of such a field holds
//!   at a later read, whatever is called between; and its value is the
//!   constructor's argument, so the tests before `new Box(u)` tell of it;
//! - the functions in which nothing runs that the flow does not show, so that a
//!   test of a path (`o.v`) tells of it at a later read: no accessor, no
//!   iterator, no `toString`, no write in a form that is no node of the flow.
//!
//! A write is of the field where its object may be an instance of the class: by
//! `this` in the class or one that extends it, and by any other object where it
//! names the field, or a key that may be its name.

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

use super::guards::ReadParameter;
use crate::ast::{
    Ast, get_class_extends_heritage_element, get_containing_function, get_this_container,
    is_access_expression, is_class_like, is_function_like, is_static, skip_parentheses,
};
use crate::prelude::{
    AssignmentKind, Checker, ModifierFlags, Name, Node, ObjectFlags, SymbolId, SyntaxKind,
    TypeFlags, TypeId, get_assignment_target_kind, is_narrowable_reference, is_string_literal_like,
};
use crate::type_parts::{recorded_type, union_members};

/// The class that a statement of a member writes a field of, by `this`, and the
/// constructor's parameter that it gives it, where it is one of its body.
#[derive(Clone, Copy)]
struct OwnWrite {
    class: Node,
    /// The parameter, and the statement of the constructor's body.
    parameter: Option<(ReadParameter, Node)>,
}

/// The classes that others extend, by a member that one of these has.
#[derive(Default)]
struct Extended {
    classes: FxHashSet<SymbolId>,
    /// Whether one extends what is no class that its type tells.
    any: bool,
}

/// The writes of a program's members.
#[derive(Default)]
struct Writes {
    /// Whether one may be of any name.
    any: bool,
    /// By the name of a member, those by `this` in a class.
    own: FxHashMap<Name, Vec<OwnWrite>>,
    /// Whether an element of an array may be written, moved or taken away.
    elements: bool,
    /// The names of the accessors that a class or an object declares: a value of
    /// it may be held at a type that has a member of the name.
    accessors: FxHashSet<Name>,
    /// Whether a function runs that no text names: an accessor or an iterator by
    /// a computed name, or what makes a primitive of a value.
    hidden: bool,
    /// The names that others write.
    others: FxHashSet<Name>,
    /// By the name of a member, the classes extended by one that declares it or
    /// writes it by `this`.
    extended: FxHashMap<Name, Extended>,
}

/// The fields of a program's classes.
#[derive(Default)]
pub(super) struct Fields {
    writes: Option<Writes>,
    known: FxHashMap<SymbolId, Option<ReadParameter>>,
    /// By function, or file, whether nothing runs or writes in it that is no
    /// node of the flow.
    shown: FxHashMap<Node, bool>,
}

impl Fields {
    /// What the program, of the sources `roots`, writes.
    fn writes(&mut self, checker: &mut Checker<'_>, (ast, roots): (&Ast, &[Node])) -> &mut Writes {
        self.writes
            .get_or_insert_with(|| Writes::of(checker, ast, roots))
    }

    /// The constructor's parameter whose value the field that `read` reads has
    /// always, in the sources `roots`.
    pub(super) fn parameter_of(
        &mut self,
        checker: &mut Checker<'_>,
        (ast, roots): (&Ast, &[Node]),
        read: Node,
    ) -> Option<ReadParameter> {
        let member = field_of_this(checker, ast, read)?;
        // (A constructor may read it before it writes it.)
        let container = get_this_container(ast, read.expression(ast), false, false);
        if container.is_nil()
            || !matches!(
                container.kind(ast),
                SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
            )
        {
            return None;
        }
        if let Some(&known) = self.known.get(&member) {
            return known;
        }
        let found = self
            .writes(checker, (ast, roots))
            .parameter_of(checker, ast, member);
        self.known.insert(member, found);
        found
    }

    /// Whether the program, of the sources `roots`, may write the member or the
    /// element that `read` reads, of an object that a literal makes: that is no
    /// `this` of a class.
    pub(super) fn may_write(
        &mut self,
        checker: &mut Checker<'_>,
        (ast, roots): (&Ast, &[Node]),
        read: Node,
    ) -> bool {
        let writes = self.writes(checker, (ast, roots));
        if writes.any {
            return true;
        }
        match name_accessed(ast, read) {
            Some(name) => writes.others.contains(&name),
            None => writes.elements || !is_of_elements(checker, ast, read.expression(ast)),
        }
    }

    /// Whether all that runs and writes in the function around `read` is a node
    /// of the flow, so that what is between a test of a path there and a read of
    /// it tells whether the path has another value.
    pub(super) fn shows_all(
        &mut self,
        checker: &mut Checker<'_>,
        (ast, roots): (&Ast, &[Node]),
        read: Node,
    ) -> bool {
        let function = get_containing_function(ast, read);
        // (Outside of any, a file's own statements.)
        let around = if function.is_some() {
            function
        } else {
            let mut around = read;
            while around.parent(ast).is_some() {
                around = around.parent(ast);
            }
            around
        };
        if let Some(&known) = self.shown.get(&around) {
            return known;
        }
        let writes = self.writes(checker, (ast, roots));
        let shows_all = !writes.hidden && writes.shows_all(checker, ast, around);
        self.shown.insert(around, shows_all);
        shows_all
    }
}

impl Writes {
    /// Those of the sources `roots`.
    fn of(checker: &mut Checker<'_>, ast: &Ast, roots: &[Node]) -> Self {
        let mut found = Self::default();
        for &root in roots {
            // An explicit stack: a source nests as deep as the parser allows.
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                found.record(checker, ast, node);
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
            }
        }
        found
    }

    /// Records what `node` itself writes or declares.
    fn record(&mut self, checker: &mut Checker<'_>, ast: &Ast, node: Node) {
        self.record_member(checker, ast, node);
        if is_class_like(ast, node) {
            if get_class_extends_heritage_element(ast, node).is_some() {
                self.record_bases(checker, ast, node, names_declared(ast, node));
            }
        } else if node.kind(ast) == SyntaxKind::CallExpression {
            let callee = skip_parentheses(ast, node.expression(ast));
            self.elements |= is_access_expression(ast, callee)
                && name_accessed(ast, callee)
                    .is_none_or(|name| moves_elements(ast.names.text(&name)));
            self.record_assign(checker, ast, node);
        } else if node.kind(ast) == SyntaxKind::BindingElement {
            // (`const { assign } = Object;`)
            let name = if node.property_name(ast).is_some() {
                node.property_name(ast)
            } else {
                node.name(ast)
            };
            self.any |=
                is_plain_name(ast, name) && writes_any(ast.names.text(&name.text_name(ast)));
        } else if is_access_expression(ast, node) {
            // (`Object.assign` as a value writes what its caller gives it.)
            let named = name_accessed(ast, node);
            let named = named.as_ref().map(|name| ast.names.text(name));
            self.any |= named.is_some_and(|name| {
                writes_any(name) && (name != "assign" || !is_called(ast, node))
            });
            if get_assignment_target_kind(ast, node) != AssignmentKind::NONE
                || is_deleted(ast, node)
            {
                self.record_write(checker, ast, node);
            }
        }
    }

    /// Records the accessor, or what runs with no name of it in the text, that
    /// the member `node` of a class or an object is.
    fn record_member(&mut self, checker: &mut Checker<'_>, ast: &Ast, node: Node) {
        let is_accessor = is_accessor(ast, node);
        let is_member = is_accessor
            || matches!(
                node.kind(ast),
                SyntaxKind::MethodDeclaration
                    | SyntaxKind::PropertyDeclaration
                    | SyntaxKind::PropertyAssignment
                    | SyntaxKind::ShorthandPropertyAssignment
            );
        if !is_member {
            return;
        }
        let name = node.name(ast);
        if is_plain_name(ast, name) {
            let name = name.text_name(ast);
            self.hidden |= makes_primitive(ast.names.text(&name));
            if is_accessor {
                self.accessors.insert(name);
            }
        } else if name.kind(ast) == SyntaxKind::ComputedPropertyName {
            let is_data = node.kind(ast) == SyntaxKind::PropertyAssignment
                && is_primitive(checker, node.initializer(ast));
            self.hidden |= !is_data;
        } else {
            // (`get 0()`, which a read names in many forms.)
            self.hidden |= is_accessor;
        }
    }

    /// Records that the class `class`, which extends another, has members of the
    /// names `names`.
    fn record_bases(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        class: Node,
        names: Vec<Name>,
    ) {
        if get_class_extends_heritage_element(ast, class).is_nil() {
            return;
        }
        let symbol = checker.get_symbol_of_declaration(class);
        for name in names {
            let extended = self.extended.entry(name).or_default();
            if symbol.is_nil() {
                extended.any = true;
                continue;
            }
            let mut pending = vec![checker.get_declared_type_of_symbol(symbol)];
            while let Some(class) = pending.pop() {
                for base in checker.get_base_types(class) {
                    let base = checker.get_target_type(base);
                    let data = checker.ty(base);
                    if !data.object_flags.intersects(ObjectFlags::CLASS) {
                        extended.any = true;
                    } else if extended.classes.insert(data.symbol) {
                        // (Of one that is there its own are there too.)
                        pending.push(base);
                    }
                }
            }
        }
    }

    /// Records the write of the access `target`.
    fn record_write(&mut self, checker: &mut Checker<'_>, ast: &Ast, target: Node) {
        let Some(name) = name_accessed(ast, target) else {
            let object = target.expression(ast);
            // (An element of an array is no field; a value of members by their
            // names may be one that has the field.)
            self.elements = true;
            self.any |= !is_array(checker, object) && !is_given_primitive(checker, ast, target);
            return;
        };
        self.hidden |= makes_primitive(ast.names.text(&name));
        let Some(class) = class_of_this(ast, target.expression(ast)) else {
            self.others.insert(name);
            return;
        };
        let parameter = parameter_written(checker, ast, target);
        self.record_bases(checker, ast, class, vec![name.clone()]);
        self.own.entry(name).or_default().push(OwnWrite {
            class,
            parameter: parameter.filter(|(parameter, statement)| {
                let constructor = parameter.function;
                constructor.kind(ast) == SyntaxKind::Constructor
                    && statement.is_some()
                    && statement.parent(ast) == constructor.body(ast)
            }),
        });
    }

    /// Records what the call `call` of `Object.assign` writes onto its target,
    /// where it is one and the target is no new object.
    fn record_assign(&mut self, checker: &mut Checker<'_>, ast: &Ast, call: Node) {
        let facts = checker.typed_facts().expression(call);
        let signature = facts.and_then(|facts| facts.signature);
        if !signature.is_some_and(|signature| checker.is_object_assign(signature)) {
            return;
        }
        let mut arguments = call.arguments(ast).iter();
        let is_new = arguments.next().is_some_and(|target| {
            skip_parentheses(ast, target).kind(ast) == SyntaxKind::ObjectLiteralExpression
        });
        if is_new {
            return;
        }
        for source in arguments {
            let source = skip_parentheses(ast, source);
            if source.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                self.any = true;
                return;
            }
            for property in source.properties(ast).iter() {
                let name = property.name(ast);
                if is_plain_name(ast, name) {
                    self.others.insert(name.text_name(ast));
                } else {
                    self.any = true;
                }
            }
        }
        // (`Object.assign(...values)`: the target is one of them.)
        self.any |= call
            .arguments(ast)
            .iter()
            .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement);
    }

    /// [`Fields::parameter_of`] of the member `member`.
    fn parameter_of(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        member: SymbolId,
    ) -> Option<ReadParameter> {
        let &[declaration] = &checker.sym(member).declarations[..] else {
            return None;
        };
        let name = declaration.name(ast);
        if self.any || is_static(ast, declaration) || !is_plain_name(ast, name) {
            return None;
        }
        let text = name.text_name(ast);
        let (class, held) = match declaration.kind(ast) {
            // (A parameter's property, `constructor(readonly v: T)`.)
            SyntaxKind::Parameter => {
                let held = parameter_of(checker, ast, declaration)?;
                (declaration.parent(ast).parent(ast), Some((held, Node::NIL)))
            }
            SyntaxKind::PropertyDeclaration if declaration.initializer(ast).is_nil() => {
                (declaration.parent(ast), None)
            }
            _ => return None,
        };
        if !is_class_like(ast, class) || self.others.contains(&text) {
            return None;
        }
        let symbol = checker.get_symbol_of_declaration(class);
        let is_extended = self
            .extended
            .get(&text)
            .is_some_and(|extended| extended.any || extended.classes.contains(&symbol));
        if is_extended {
            return None;
        }
        let mut writes = self.own.get(&text).into_iter().flatten();
        let mut written = writes.by_ref().filter(|write| write.class == class);
        let (parameter, statement) = match (held, written.next()) {
            (Some(held), None) => held,
            (None, Some(write)) => write.parameter?,
            _ => return None,
        };
        if written.next().is_some() || !self.is_written_first(ast, class, parameter, statement) {
            return None;
        }
        Some(parameter)
    }

    /// Whether the constructor of the class `class` that has the parameter
    /// `parameter` runs nothing that may read a field of the instance before its
    /// statement `statement`, or, where that is no node, before its body.
    fn is_written_first(
        &self,
        ast: &Ast,
        class: Node,
        parameter: ReadParameter,
        statement: Node,
    ) -> bool {
        let constructor = parameter.function;
        let fields = class.members(ast).iter().filter(|member| {
            member.kind(ast) == SyntaxKind::PropertyDeclaration && !is_static(ast, *member)
        });
        let parameters = constructor.parameters(ast).iter();
        let has_this = fields.chain(parameters).any(|declaration| {
            let value = declaration.initializer(ast);
            value.is_some() && runs_this(ast, value)
        });
        // (`super()` runs what the other class does.)
        if has_this || get_class_extends_heritage_element(ast, class).is_some() {
            return false;
        }
        statement.is_nil()
            || constructor
                .body(ast)
                .statements(ast)
                .iter()
                .take_while(|&before| before != statement)
                .all(|before| !runs_this(ast, self.past_the_field(ast, before)))
    }

    /// The value that the statement `statement` gives, where it is `this.w = w;`
    /// of a field `w`; itself where it is none.
    fn past_the_field(&self, ast: &Ast, statement: Node) -> Node {
        if statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return statement;
        }
        let write = statement.expression(ast);
        if write.kind(ast) != SyntaxKind::BinaryExpression
            || write.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
        {
            return statement;
        }
        let target = write.left(ast);
        let is_field = target.kind(ast) == SyntaxKind::PropertyAccessExpression
            && target.expression(ast).kind(ast) == SyntaxKind::ThisKeyword
            && !self.accessors.contains(&target.name(ast).text_name(ast));
        if is_field {
            write.right(ast)
        } else {
            statement
        }
    }

    /// [`Fields::shows_all`] of `function`, or of a file.
    fn shows_all(&self, checker: &mut Checker<'_>, ast: &Ast, function: Node) -> bool {
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![function];
        while let Some(node) = stack.pop() {
            // (What a function within does, a call of it does.)
            if node != function && is_function_like(ast, node) {
                continue;
            }
            if self.is_unshown(checker, ast, node) {
                return false;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        true
    }

    /// Whether `node` itself may run something, or write a place, in a form that
    /// is no node of the flow, or waits, while others may write.
    fn is_unshown(&self, checker: &mut Checker<'_>, ast: &Ast, node: Node) -> bool {
        let is_got = |name: Node| {
            if is_plain_name(ast, name) {
                self.accessors.contains(&name.text_name(ast))
            } else {
                name.is_some()
                    && name.kind(ast) == SyntaxKind::ComputedPropertyName
                    && !self.accessors.is_empty()
            }
        };
        match node.kind(ast) {
            SyntaxKind::DeleteExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::YieldExpression
            // (A pattern of an array asks its value's iterator.)
            | SyntaxKind::ArrayBindingPattern => true,
            SyntaxKind::ArrayLiteralExpression => {
                get_assignment_target_kind(ast, node) != AssignmentKind::NONE
            }
            SyntaxKind::ForOfStatement => {
                node.await_modifier(ast).is_some() || !is_array(checker, node.expression(ast))
            }
            SyntaxKind::SpreadElement => !is_array(checker, node.expression(ast)),
            SyntaxKind::SpreadAssignment => !self.accessors.is_empty(),
            SyntaxKind::BindingElement => {
                let name = node.property_name(ast);
                let is_rest = node.dot_dot_dot_token(ast).is_some();
                is_rest && !self.accessors.is_empty()
                    || is_got(if name.is_some() { name } else { node.name(ast) })
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                is_got(node.name(ast))
            }
            _ if is_class_like(ast, node) => true,
            _ if is_access_expression(ast, node) => {
                let is_got = match name_accessed(ast, node) {
                    Some(name) => self.accessors.contains(&name),
                    None => {
                        !self.accessors.is_empty()
                            && !is_of_elements(checker, ast, node.expression(ast))
                    }
                };
                is_got
                    || get_assignment_target_kind(ast, node) != AssignmentKind::NONE
                        && !is_narrowable_reference(ast, node)
            }
            _ => false,
        }
    }
}

/// The member that `read` reads or writes, where it is one of `this`, as its
/// class declares it.
pub(super) fn field_of_this(checker: &mut Checker<'_>, ast: &Ast, read: Node) -> Option<SymbolId> {
    if read.kind(ast) != SyntaxKind::PropertyAccessExpression
        || skip_parentheses(ast, read.expression(ast)).kind(ast) != SyntaxKind::ThisKeyword
    {
        return None;
    }
    let facts = checker.typed_facts().expression(read);
    let member = facts.and_then(|facts| facts.symbol)?;
    Some(checker.get_target_symbol_exported(member))
}

/// Whether `node` declares an accessor: a `get`, a `set` or an `accessor` field.
fn is_accessor(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => true,
        SyntaxKind::PropertyDeclaration => {
            node.modifier_flags(ast).intersects(ModifierFlags::ACCESSOR)
        }
        _ => false,
    }
}

/// The name of the member that the access `access` reads or writes; none of a key
/// that is no string's text.
pub(super) fn name_accessed(ast: &Ast, access: Node) -> Option<Name> {
    if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
        return Some(access.name(ast).text_name(ast));
    }
    let key = access.argument_expression(ast);
    is_string_literal_like(ast, key).then(|| key.text_name(ast))
}

/// Whether the method of an array `name` gives it other elements, or in another
/// order.
fn moves_elements(name: &str) -> bool {
    matches!(
        name,
        "copyWithin"
            | "fill"
            | "pop"
            | "push"
            | "reverse"
            | "shift"
            | "sort"
            | "splice"
            | "unshift"
    )
}

/// Whether a function of the prelude of the name `name` writes any member.
fn writes_any(name: &str) -> bool {
    matches!(name, "assign" | "defineProperties" | "defineProperty")
}

/// Whether a member of the name `name` runs where a value is made a primitive.
fn makes_primitive(name: &str) -> bool {
    matches!(name, "toJSON" | "toLocaleString" | "toString" | "valueOf")
}

/// What is around `node`, past parentheses.
fn around(ast: &Ast, node: Node) -> Node {
    let mut around = node.parent(ast);
    while around.is_some() && around.kind(ast) == SyntaxKind::ParenthesizedExpression {
        around = around.parent(ast);
    }
    around
}

/// Whether `node` is what a call calls.
fn is_called(ast: &Ast, node: Node) -> bool {
    let call = around(ast, node);
    call.is_some()
        && call.kind(ast) == SyntaxKind::CallExpression
        && skip_parentheses(ast, call.expression(ast)) == node
}

/// The class whose instance `object` is, a `this` in one of its members.
fn class_of_this(ast: &Ast, object: Node) -> Option<Node> {
    let object = skip_parentheses(ast, object);
    if object.kind(ast) != SyntaxKind::ThisKeyword {
        return None;
    }
    let container = get_this_container(ast, object, false, false);
    if container.is_nil() {
        return None;
    }
    let class = container.parent(ast);
    (class.is_some() && is_class_like(ast, class)).then_some(class)
}

/// The parameter whose value `target`, a field of `this`, is given, `this.v =
/// v;`, and the statement that gives it, no node where it is no statement.
fn parameter_written(
    checker: &mut Checker<'_>,
    ast: &Ast,
    target: Node,
) -> Option<(ReadParameter, Node)> {
    let write = around(ast, target);
    if write.is_nil()
        || write.kind(ast) != SyntaxKind::BinaryExpression
        || write.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
        || skip_parentheses(ast, write.left(ast)) != target
    {
        return None;
    }
    let value = skip_parentheses(ast, write.right(ast));
    if value.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let symbol = checker.get_resolved_symbol(value);
    if symbol.is_nil() {
        return None;
    }
    let declaration = checker.sym(symbol).value_declaration;
    let parameter = parameter_of(checker, ast, declaration)?;
    let statement = write.parent(ast);
    let is_statement =
        statement.is_some() && statement.kind(ast) == SyntaxKind::ExpressionStatement;
    Some((parameter, if is_statement { statement } else { Node::NIL }))
}

/// Whether running `node` may run what reads a field of `this`, or leave the
/// function around it. A function is no such value itself.
fn runs_this(ast: &Ast, node: Node) -> bool {
    if is_function_like(ast, node) {
        return false;
    }
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        match node.kind(ast) {
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword | SyntaxKind::ReturnStatement => {
                return true;
            }
            // (Each has a `this` of its own.)
            SyntaxKind::FunctionExpression | SyntaxKind::FunctionDeclaration => continue,
            _ => {}
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

/// The parameter that `declaration` declares, of no default, where nothing
/// assigns it.
fn parameter_of(checker: &mut Checker<'_>, ast: &Ast, declaration: Node) -> Option<ReadParameter> {
    let found = ReadParameter::declared(ast, declaration)?;
    let symbol = checker.get_symbol_of_declaration(declaration);
    // (A parameter's property has a symbol of its own beside the parameter's.)
    let local = checker.get_resolved_symbol_or_nil(declaration.name(ast));
    let is_assigned = [symbol, local]
        .into_iter()
        .any(|symbol| symbol.is_some() && checker.is_symbol_assigned(symbol));
    (!is_assigned).then_some(found)
}

/// The names of the members that the class `class` declares; a constructor's
/// parameters' properties too.
fn names_declared(ast: &Ast, class: Node) -> Vec<Name> {
    let mut found = Vec::new();
    for member in class.members(ast).iter() {
        if member.kind(ast) == SyntaxKind::Constructor {
            let parameters = member.parameters(ast).iter();
            found.extend(
                parameters
                    .map(|parameter| parameter.name(ast))
                    .filter(|&name| is_plain_name(ast, name))
                    .map(|name| name.text_name(ast)),
            );
        } else {
            let name = member.name(ast);
            if is_plain_name(ast, name) {
                found.push(name.text_name(ast));
            }
        }
    }
    found
}

/// Whether the text of the member's name `name` is the member's. A hole of an
/// array's pattern has none.
fn is_plain_name(ast: &Ast, name: Node) -> bool {
    name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier | SyntaxKind::StringLiteral
        )
}

/// Whether `node` is what a `delete` takes away.
fn is_deleted(ast: &Ast, node: Node) -> bool {
    let around = around(ast, node);
    around.is_some() && around.kind(ast) == SyntaxKind::DeleteExpression
}

/// Whether each value of `expression` is a primitive.
fn is_primitive(checker: &mut Checker<'_>, expression: Node) -> bool {
    is_each(checker, expression, |checker, member| {
        checker.ty(member).flags.intersects(TypeFlags::PRIMITIVE)
    })
}

/// Whether each value of `expression` is an array or a string, whose elements
/// no function of the program gives.
fn is_array(checker: &mut Checker<'_>, expression: Node) -> bool {
    is_each(checker, expression, |checker, member| {
        checker.is_array_or_tuple_type(member)
            || checker.ty(member).flags.intersects(TypeFlags::STRING_LIKE)
    })
}

/// Whether each member of the type of `expression` is as `is_so` says.
fn is_each(
    checker: &mut Checker<'_>,
    expression: Node,
    is_so: impl Fn(&Checker<'_>, TypeId) -> bool,
) -> bool {
    recorded_type(checker, expression).is_some_and(|ty| {
        union_members(checker, ty)
            .into_iter()
            .all(|member| is_so(checker, member))
    })
}

/// Whether the write of `target` gives it a primitive.
fn is_given_primitive(checker: &mut Checker<'_>, ast: &Ast, target: Node) -> bool {
    let write = around(ast, target);
    if write.is_nil() {
        return false;
    }
    match write.kind(ast) {
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => true,
        SyntaxKind::BinaryExpression => is_primitive(checker, write.right(ast)),
        _ => false,
    }
}

/// Whether a key that is no name reads `object` by an index signature or as an
/// array: its type has no member that is a class's field.
fn is_of_elements(checker: &mut Checker<'_>, ast: &Ast, object: Node) -> bool {
    let facts = checker
        .typed_facts()
        .expression(skip_parentheses(ast, object));
    let Some(ty) = facts.map(|facts| facts.ty) else {
        return false;
    };
    union_members(checker, ty).into_iter().all(|member| {
        checker.is_array_or_tuple_type(member)
            || !checker.is_generic_object_type(member)
                && !checker.get_index_infos_of_type(member).is_empty()
    })
}
