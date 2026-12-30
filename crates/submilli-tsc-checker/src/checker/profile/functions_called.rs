//! Which functions of the program a call runs, told by the program's text
//! (D-1647): that of a name, those that the callers give a parameter, and those
//! that are a member of the name that is called.
//!
//! `record_uses` follows a value into the parameters of each. A function that
//! is not known, as one that the host may call or that a value of the library
//! has, makes the answer `None`: anything may be read there. No type is asked
//! for that may be the one being inferred.
//!
//! A member is known by its name alone: an instance may be of a class below the
//! one that is written, and an object of any that has the member, so a call
//! `o.show(v)` runs one of the functions that are a member `show` of a class or
//! a literal of the program. That holds where the member is `o`'s by its type,
//! no assignment writes one of the name, and nothing makes a function a member
//! of a name that the text does not tell: a computed name, an assignment by a
//! key, `Object.fromEntries` and its like.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::inferred_from::{NamesOfProgram, holder_of_this};
use super::written_records::Steps;
use crate::prelude::*;

/// The functions of the program that are a member of one name.
#[derive(Debug, Clone)]
pub(super) struct MembersNamed {
    functions: Rc<[Node]>,
    /// Whether the library declares a member of the name too, which a value of
    /// an interface may have.
    is_of_the_library: bool,
}

/// What a declaration gives a member of its name.
enum MemberFunction {
    /// This function.
    Known(Node),
    /// Nothing that a call runs.
    None,
    /// What is not told.
    Unknown,
}

impl Checker<'_> {
    /// The functions that a call of the expression `callee` runs, where each is
    /// known.
    pub(super) fn functions_called(
        &mut self,
        callee: Node,
        steps: &mut Steps,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = vec![callee];
        while let Some(value) = pending.pop() {
            if !steps.step() {
                return None;
            }
            let value = skip_parentheses(ast, value);
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => found.push(value),
                SyntaxKind::ConditionalExpression => {
                    pending.extend([value.when_true(ast), value.when_false(ast)]);
                }
                SyntaxKind::PropertyAccessExpression => {
                    found.extend(self.functions_of_a_member(value)?.iter());
                }
                SyntaxKind::Identifier => {
                    let symbol = self.get_resolved_symbol(value);
                    if let Some(function) = self.function_of_a_name(symbol) {
                        found.push(function);
                    } else if seen.insert(symbol) {
                        pending.extend(self.values_given_to_parameter(symbol, steps)?);
                    }
                }
                _ => return None,
            }
        }
        Some(found)
    }

    /// The function that each call of the name `symbol` runs: a declaration's
    /// with a body and no overload, or the one that a constant is initialized
    /// with; not exported.
    pub(super) fn function_of_a_name(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let found = self.sym(symbol);
        let (declaration, count) = (found.value_declaration, found.declarations.len());
        if declaration.is_nil() || count != 1 {
            return None;
        }
        if declaration.kind(ast) == SyntaxKind::FunctionDeclaration {
            let is_own = declaration.body(ast).is_some()
                && !has_syntactic_modifier(ast, declaration, ModifierFlags::EXPORT);
            return is_own.then_some(declaration);
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || !self.is_constant_variable(symbol)
            || !is_of_an_own_statement(ast, declaration)
        {
            return None;
        }
        function_of_value(ast, declaration.initializer(ast))
    }

    /// The arguments that the parameter `symbol` of a function known by its name
    /// is given, by every call of the program, where nothing else assigns it.
    fn values_given_to_parameter(
        &mut self,
        symbol: SymbolId,
        steps: &mut Steps,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let parameter = self.sym(symbol).value_declaration;
        if parameter.is_nil()
            || parameter.kind(ast) != SyntaxKind::Parameter
            || parameter.name(ast).kind(ast) != SyntaxKind::Identifier
            || parameter.initializer(ast).is_some()
            || has_dot_dot_dot_token(ast, parameter)
        {
            return None;
        }
        let function = parameter.parent(ast);
        let is_assigned = uses_of_a_name(ast, parameter, steps)?
            .into_iter()
            .any(|node| is_assignment_target(ast, node));
        let name = declaration_naming(ast, function)?;
        let function_name = self.get_symbol_of_declaration(name);
        // (The host calls `main`, and its own body a function expression that has
        // a name.)
        if is_assigned
            || function.kind(ast) == SyntaxKind::FunctionExpression && function.name(ast).is_some()
            || name.name(ast).text(ast) == "main"
            || self.function_of_a_name(function_name) != Some(function)
        {
            return None;
        }
        let parameters = parameters_given(ast, function);
        let at = parameters.iter().position(|&each| each == parameter)?;
        let mut given = Vec::new();
        for node in self.uses_of(function_name, name, steps)? {
            let call = node.parent(ast);
            if call.kind(ast) != SyntaxKind::CallExpression || call.expression(ast) != node {
                return None;
            }
            for (position, argument) in call.arguments(ast).iter().enumerate() {
                if argument.kind(ast) == SyntaxKind::SpreadElement {
                    return None;
                }
                if position == at {
                    given.push(argument);
                }
            }
        }
        Some(given)
    }

    /// The identifiers that name `symbol`, which `declaration` declares: those
    /// of [`uses_of_a_name`] but another variable's, a member's and a
    /// declaration's name.
    pub(super) fn uses_of(
        &mut self,
        symbol: SymbolId,
        declaration: Node,
        steps: &mut Steps,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut uses = uses_of_a_name(ast, declaration, steps)?;
        uses.retain(|&node| {
            !is_name_alone(ast, node)
                && (!is_expression_node(ast, node) || self.get_resolved_symbol(node) == symbol)
        });
        Some(uses)
    }

    /// The function that a call of `callee` runs by its own signature: that of a
    /// name, or the method of the receiver's type where no other member of the
    /// program has its name.
    pub(super) fn function_of_a_callee(&mut self, callee: Node) -> Option<Node> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, callee);
        match callee.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some(callee),
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(callee);
                let function = self.function_of_a_name(symbol)?;
                // (A type that is written for the name is what it is called by.)
                let name = self.sym(symbol).value_declaration;
                (name == function || name.type_(ast).is_nil()).then_some(function)
            }
            SyntaxKind::PropertyAccessExpression => {
                let functions = self.functions_of_a_member(callee)?;
                let &[function] = functions.as_ref() else {
                    return None;
                };
                let object = skip_parentheses(ast, callee.expression(ast));
                let object = self.type_of_receiver(object)?;
                let name = callee.name(ast).text_name(ast);
                let member = self.get_property_of_type(object, &name);
                (self.sym(member).declarations.as_ref() == [function].as_slice())
                    .then_some(function)
            }
            _ => None,
        }
    }

    /// The functions that the member that `access` names may be, of any value of
    /// the program that has it.
    fn functions_of_a_member(&mut self, access: Node) -> Option<Rc<[Node]>> {
        let ast = self.ast;
        let name = access.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let name = name.text_name(ast);
        let object = skip_parentheses(ast, access.expression(ast));
        let object_type = self.type_of_receiver(object)?;
        let member = self.get_property_of_type(object_type, &name);
        if member.is_nil() || !self.is_declared_by_the_program(member) {
            return None;
        }
        let named = self.members_named(name)?;
        if named.is_of_the_library && !self.is_made_by_the_program(object) {
            return None;
        }
        Some(named.functions)
    }

    /// The type of `object`, `this`, a name or a `new C()`, where it is known.
    fn type_of_receiver(&mut self, object: Node) -> Option<TypeId> {
        let ast = self.ast;
        let class = match object.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(object);
                if !self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
                    return None;
                }
                if !self.may_be_asked_by_a_text(symbol) {
                    self.note_not_asked();
                    return None;
                }
                return Some(self.get_type_of_symbol(symbol));
            }
            SyntaxKind::ThisKeyword => {
                let class = holder_of_this(ast, object).filter(|&held| is_class_like(ast, held))?;
                self.get_symbol_of_declaration(class)
            }
            SyntaxKind::NewExpression => self.class_made(object)?,
            _ => return None,
        };
        class
            .is_some()
            .then(|| self.get_declared_type_of_symbol(class))
    }

    /// The class of the program whose instance `node`, a `new C()`, is.
    fn class_made(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let class = skip_parentheses(ast, node.expression(ast));
        if class.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let class = self.get_resolved_symbol(class);
        let declaration = self.sym(class).value_declaration;
        (declaration.is_some() && declaration.kind(ast) == SyntaxKind::ClassDeclaration)
            .then_some(class)
    }

    /// Whether `object` is an instance or a literal that the program makes there
    /// or for the constant that it names, or the `this` of a class, so that its
    /// members are the program's.
    fn is_made_by_the_program(&mut self, object: Node) -> bool {
        let ast = self.ast;
        let mut value = object;
        if object.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.get_resolved_symbol(object);
            let declaration = self.sym(symbol).value_declaration;
            if !self.is_constant_variable(symbol)
                || declaration.is_nil()
                || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                || declaration.initializer(ast).is_nil()
            {
                return false;
            }
            value = skip_parentheses(ast, declaration.initializer(ast));
        }
        match value.kind(ast) {
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ThisKeyword => true,
            SyntaxKind::NewExpression => self.class_made(value).is_some(),
            _ => false,
        }
    }

    /// Whether each declaration of `member` is in a source of the program.
    fn is_declared_by_the_program(&mut self, member: SymbolId) -> bool {
        let ast = self.ast;
        let declarations = &self.sym(member).declarations;
        !declarations.is_empty()
            && declarations.iter().all(|&declaration| {
                let file = get_source_file_of_node(ast, declaration);
                !with_source_file_info(ast, file, |info| info.is_declaration_file)
            })
    }

    /// The functions that are a member `name` of a value of the program, found
    /// once for each name: none where one may be a member that no declaration
    /// tells.
    fn members_named(&mut self, name: Name) -> Option<MembersNamed> {
        if let Some(known) = self.typed_facts.object_assign.members_named.get(&name) {
            return known.clone();
        }
        let names = self.names_of_program();
        // (What cannot be asked for now may be known for a later call.)
        let by_key = self.may_be_written_by_key(name, &names)?;
        let found = if by_key {
            None
        } else {
            self.find_members_named(name, &names)
        };
        let known = &mut self.typed_facts.object_assign.members_named;
        known.insert(name, found.clone());
        found
    }

    /// [`Self::members_named`], which is not kept, where no key writes one.
    fn find_members_named(&mut self, name: Name, names: &NamesOfProgram) -> Option<MembersNamed> {
        // (`{ [key]: f }` is a member of any name.)
        let is_computed = |node: &Node| is_member_of_a_value(self.ast, *node);
        let computed = names.declarations.get(&Name::default());
        if names.written.contains(&name)
            || names.makes_members
            || computed.is_some_and(|all| all.iter().any(is_computed))
        {
            return None;
        }
        let mut functions = Vec::new();
        for &declaration in names.declarations.get(&name).into_iter().flatten() {
            match self.member_function(declaration) {
                MemberFunction::Known(function) => functions.push(function),
                MemberFunction::None => {}
                MemberFunction::Unknown => return None,
            }
        }
        Some(MembersNamed {
            functions: functions.into(),
            is_of_the_library: self.library_members().contains(&name),
        })
    }

    /// Whether an assignment by a key, `o[k] = f`, may write a function as a
    /// member `name`, of `o` or of what is made of it (`{ ...o }`); none where the
    /// type of an `o` may not be asked for.
    fn may_be_written_by_key(&mut self, name: Name, names: &NamesOfProgram) -> Option<bool> {
        let ast = self.ast;
        for access in &names.written_by_key {
            let object = skip_parentheses(ast, access.expression(ast));
            let object = self.type_of_receiver(object)?;
            if self.is_generic_object_type(object)
                || self.get_property_of_type(object, &name).is_some()
            {
                return Some(true);
            }
            for info in self.get_index_infos_of_type(object) {
                let info = self.index_info(info);
                let (key, value) = (info.key_type, info.value_type);
                // (No number is a member's name that a call has.)
                let is_number = self.ty(key).flags.intersects(TypeFlags::NUMBER_LIKE);
                if !is_number && !self.is_no_function(value) {
                    return Some(true);
                }
            }
        }
        Some(false)
    }

    /// Whether no value of the type `t` is a function: each is a primitive or an
    /// array.
    fn is_no_function(&mut self, t: TypeId) -> bool {
        self.members_of(t).into_iter().all(|part| {
            self.ty(part).flags.intersects(TypeFlags::PRIMITIVE)
                || self.is_array_or_tuple_type(part)
        })
    }

    /// What the declaration `declaration` gives the member of its name.
    fn member_function(&mut self, declaration: Node) -> MemberFunction {
        let ast = self.ast;
        let value = match declaration.kind(ast) {
            SyntaxKind::MethodDeclaration => {
                return if declaration.body(ast).is_some() {
                    MemberFunction::Known(declaration)
                } else {
                    MemberFunction::None
                };
            }
            SyntaxKind::PropertyDeclaration | SyntaxKind::PropertyAssignment => {
                declaration.initializer(ast)
            }
            SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::GetAccessor
            | SyntaxKind::ExportSpecifier => return MemberFunction::Unknown,
            // (What a namespace's object has.)
            SyntaxKind::VariableDeclaration
            | SyntaxKind::BindingElement
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::Parameter => {
                let root = get_root_declaration(ast, declaration);
                let is_member = if root.kind(ast) == SyntaxKind::Parameter {
                    is_parameter_property_declaration(ast, root, root.parent(ast))
                } else {
                    !is_of_an_own_statement(ast, root)
                };
                return if is_member {
                    MemberFunction::Unknown
                } else {
                    MemberFunction::None
                };
            }
            _ => return MemberFunction::None,
        };
        // (A field of no value is written by its name, if at all.)
        if value.is_nil() {
            return MemberFunction::None;
        }
        if let Some(function) = function_of_value(ast, value) {
            return MemberFunction::Known(function);
        }
        let value = skip_parentheses(ast, value);
        match value.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(value);
                let function = self.function_of_a_name(symbol);
                function.map_or(MemberFunction::Unknown, MemberFunction::Known)
            }
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::NumericLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword => MemberFunction::None,
            _ => MemberFunction::Unknown,
        }
    }

    /// The names of the members that the library and the packages declare, read
    /// once.
    fn library_members(&mut self) -> Rc<FxHashSet<Name>> {
        if let Some(known) = &self.typed_facts.object_assign.library_members {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut names = FxHashSet::default();
        for file in self.files.clone() {
            if !with_source_file_info(ast, file, |info| info.is_declaration_file) {
                continue;
            }
            // An explicit stack: a declaration nests as deep as the parser allows.
            let mut pending = vec![file];
            while let Some(node) = pending.pop() {
                if matches!(
                    node.kind(ast),
                    SyntaxKind::MethodSignature
                        | SyntaxKind::PropertySignature
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::PropertyDeclaration
                        | SyntaxKind::GetAccessor
                ) {
                    names.extend(super::inferred_from::name_written(ast, node.name(ast)));
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        let names = Rc::new(names);
        self.typed_facts.object_assign.library_members = Some(Rc::clone(&names));
        names
    }
}

/// The function that the expression `value` is.
fn function_of_value(ast: &Ast, value: Node) -> Option<Node> {
    if value.is_nil() {
        return None;
    }
    let value = skip_parentheses(ast, value);
    matches!(
        value.kind(ast),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
    )
    .then_some(value)
}

/// Whether the declaration `node` declares a member of a value.
fn is_member_of_a_value(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::MethodDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::GetAccessor
    )
}

/// Whether the declaration `node`, a variable's, a function's or a class's, is
/// of a statement of its own that exports nothing.
pub(super) fn is_of_an_own_statement(ast: &Ast, node: Node) -> bool {
    let statement = if node.kind(ast) == SyntaxKind::VariableDeclaration {
        let statement = node.parent(ast).parent(ast);
        if statement.kind(ast) != SyntaxKind::VariableStatement {
            return false;
        }
        statement
    } else {
        node
    };
    !has_syntactic_modifier(ast, statement, ModifierFlags::EXPORT)
}

/// The declaration of the name by which the function `function` is known: its
/// own, or the variable's that it initializes.
pub(super) fn declaration_naming(ast: &Ast, function: Node) -> Option<Node> {
    let declaration = if function.kind(ast) == SyntaxKind::FunctionDeclaration {
        function
    } else {
        walk_up_parenthesized_expressions(ast, function.parent(ast))
    };
    (matches!(
        declaration.kind(ast),
        SyntaxKind::FunctionDeclaration | SyntaxKind::VariableDeclaration
    ) && declaration.name(ast).is_some()
        && declaration.name(ast).kind(ast) == SyntaxKind::Identifier)
        .then_some(declaration)
}

/// The parameters of `function` that a call's arguments are given to: not its
/// `this`.
pub(super) fn parameters_given(ast: &Ast, function: Node) -> Vec<Node> {
    let parameters = function.parameters(ast).iter();
    parameters
        .filter(|parameter| {
            let name = parameter.name(ast);
            name.kind(ast) != SyntaxKind::Identifier || name.text(ast) != "this"
        })
        .collect()
}

/// Whether the identifier `node` is a declaration's or a member's name, and
/// reads no variable.
pub(super) fn is_name_alone(ast: &Ast, node: Node) -> bool {
    let around = node.parent(ast);
    match around.kind(ast) {
        SyntaxKind::PropertyAccessExpression => around.name(ast) == node,
        SyntaxKind::ShorthandPropertyAssignment | SyntaxKind::ExportSpecifier => false,
        SyntaxKind::BindingElement => around.name(ast) == node || around.property_name(ast) == node,
        _ => is_declaration_name(ast, node),
    }
}

/// The identifiers of the name of `declaration`, a variable's, a parameter's or
/// a function's, in the block that declares it, but its own; none where a
/// function reads its parameters by `arguments`, or too much was read.
pub(super) fn uses_of_a_name(ast: &Ast, declaration: Node, steps: &mut Steps) -> Option<Vec<Node>> {
    let name = declaration.name(ast);
    let text = name.text_name(ast);
    let root = get_root_declaration(ast, declaration);
    let is_parameter = root.kind(ast) == SyntaxKind::Parameter;
    // (Of a `case`, every clause: a function of another may read it.)
    let scope = if is_parameter {
        root.parent(ast)
    } else {
        get_enclosing_block_scope_container(ast, root)
    };
    if scope.is_nil() {
        return None;
    }
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut pending = vec![scope];
    while let Some(node) = pending.pop() {
        if !steps.step() {
            return None;
        }
        if node.kind(ast) == SyntaxKind::Identifier && node != name {
            if is_parameter && node.text(ast) == "arguments" {
                return None;
            }
            if node.text_name(ast) == text {
                found.push(node);
            }
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    Some(found)
}
