//! What the type that TypeScript infers for a declaration may be inferred
//! from, told by the program's text (D-1525): a field with no type written,
//! by its initializer, and a function with no return type written, by what it
//! returns.
//!
//! The type of a read by a key of an `Object.assign`'s value has those of the
//! members that the key may name (row `object-assign-record-source`, O-596),
//! which TypeScript does not ask for there. A member's type that is inferred
//! from the read itself would make a cycle that TypeScript has not, or, of a
//! function that returns what is read, a type that names itself
//! ([`super::object_assign`]). To ask the checker would be to meet the cycle,
//! so this module follows the names: from a declaration to each that its
//! text mentions, a property's name to every member so named, and a variable
//! to each test that may narrow it. A read by an index, `x[i]`, adds nothing
//! to them: the members it may read are those of the type of `x`, all of
//! which the walk reads where it reads `x`, but a module's. It asks for no
//! type. What it says is not
//! reached is not; what it says may be reached may as well not be, and the
//! member's type is left out, as TypeScript has it.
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

use super::held_reads::skip_outer_expressions;
use crate::prelude::*;

/// Most nodes that the walks of one program read, and most names and texts
/// that they follow, each time one does. Past it anything may be reached: the read's type is TypeScript's.
const STEPS: usize = 1 << 24;

/// The members that a syntax calls with no name written: an iteration's, an
/// `await`'s and an `instanceof`'s.
const CALLED_UNNAMED: [&str; 6] = [
    "iterator",
    "asyncIterator",
    "next",
    "return",
    "then",
    "hasInstance",
];

/// What the program's text says of its names, and what the walks found.
#[derive(Debug, Default)]
pub(crate) struct InferredFrom {
    names: Option<Rc<NamesOfProgram>>,
    /// By a node that a walk reads whole, what it mentions.
    texts: FxHashMap<Node, Rc<Mentions>>,
    /// By a declaration, what its type may be inferred from.
    reached: FxHashMap<Node, Rc<Reached>>,
    /// The steps of [`STEPS`] taken.
    steps: usize,
}

impl InferredFrom {
    /// Takes a step; none is left past [`STEPS`].
    fn step(&mut self) -> bool {
        self.takes(1)
    }

    /// Takes `count` steps; none is left past [`STEPS`].
    fn takes(&mut self, count: usize) -> bool {
        self.steps = self.steps.saturating_add(count);
        self.steps <= STEPS
    }
}

/// The declarations and the tests of a program's sources, by name.
#[derive(Debug, Default)]
pub(super) struct NamesOfProgram {
    /// Each declaration that a property's name or an import's may name.
    pub(super) declarations: FxHashMap<Name, Vec<Node>>,
    /// The members that an assignment writes by their names, and each element
    /// access of another key that one writes.
    pub(super) written: FxHashSet<Name>,
    pub(super) written_by_key: Vec<Node>,
    /// The element accesses of a variable by the name of a key ([`by_two_names`]).
    pub(super) by_two_names: Vec<Node>,
    /// Whether a function of the library that gives an object a member of any
    /// name is named ([`MAKES_MEMBERS`]).
    pub(super) makes_members: bool,
    /// Each expression whose outcome may narrow a variable it names, an
    /// assignment to one and a call that may assert it: the outermost, in the
    /// order of their places in each source.
    tests: FxHashMap<(Node, Name), Vec<Node>>,
    /// Each more that may narrow a variable or `this` that it names, but that
    /// no type is asked for by: the value of a constant, with the constant's
    /// name, which a test of the constant is a test of (`const same = u === 1;
    /// if (same)`), and what a loop assigns.
    others: FxHashMap<(Node, Name), Vec<(Node, Option<Name>)>>,
    /// By a variable, what narrows it by its type and does not name it: what a loop
    /// goes over whose target names the variable (`for (v of xs)`), and each `case` of
    /// a `switch` whose value does.
    given: FxHashMap<(Node, Name), Vec<Node>>,
    /// The constants of `others` that a test names, or the value of another
    /// such constant (`const b = !a; if (b)`).
    tested: FxHashSet<(Node, Name)>,
}

impl NamesOfProgram {
    /// Finds `tested`, once `tests` and `others` are read.
    fn find_tested(&mut self) {
        // By a constant, the names that its value has.
        let mut named: FxHashMap<(Node, Name), Vec<Name>> = FxHashMap::default();
        for (&(file, name), others) in &self.others {
            for constant in others.iter().filter_map(|&(_, constant)| constant) {
                named.entry((file, constant)).or_default().push(name);
            }
        }
        let tests = &self.tests;
        let mut pending: Vec<(Node, Name)> = named
            .keys()
            .copied()
            .filter(|constant| tests.contains_key(constant))
            .collect();
        while let Some(constant) = pending.pop() {
            if !self.tested.insert(constant) {
                continue;
            }
            for &name in named.get(&constant).into_iter().flatten() {
                if named.contains_key(&(constant.0, name)) {
                    pending.push((constant.0, name));
                }
            }
        }
    }
}

/// What a text mentions.
#[derive(Debug, Default)]
struct Mentions {
    /// The members that it names.
    members: FxHashSet<Name>,
    /// The declarations of the variables, functions and types that it names.
    declarations: FxHashSet<Node>,
    /// What it reads whole: a test that may narrow a variable it names, what
    /// gives a declaration its place's type.
    texts: Vec<Node>,
    /// Whether it reads a member by a key that is no literal.
    has_key: bool,
    /// Whether it names a module's members all.
    has_module: bool,
    /// Whether it may be anything's.
    anything: bool,
}

impl Mentions {
    /// The members that a syntax calls with no name.
    fn call_unnamed(&mut self, ast: &Ast) {
        self.members
            .extend(CALLED_UNNAMED.map(|name| ast.names.intern(name)));
    }
}

/// What the type of a declaration may be inferred from.
#[derive(Debug, Default)]
struct Reached {
    /// The declarations asked for their types.
    declarations: FxHashSet<Node>,
    /// The nodes that are read whole.
    texts: FxHashSet<Node>,
    /// Whether it may be anything.
    anything: bool,
}

impl Reached {
    /// Whether the type may be inferred from the check of `node`, an
    /// expression.
    fn checks(&self, ast: &Ast, node: Node) -> bool {
        if self.anything {
            return true;
        }
        let mut around = node;
        while around.is_some() {
            if self.texts.contains(&around) {
                return true;
            }
            around = around.parent(ast);
        }
        false
    }
}

/// Whether `node` is a test, whose outcome tells of what it names: the
/// condition of a statement or of a `?:`, the left side of `&&`, `||` and
/// `??`, a `switch`'s value or a `case`'s, an assignment, or a statement that is
/// a call.
fn is_test(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    if parent.is_nil() {
        return false;
    }
    match parent.kind(ast) {
        SyntaxKind::IfStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::SwitchStatement
        | SyntaxKind::CaseClause
        | SyntaxKind::ExpressionStatement => parent.expression(ast) == node,
        SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
            parent.condition(ast) == node
        }
        SyntaxKind::BinaryExpression => {
            is_logical_or_coalescing_binary_operator(parent.operator_token(ast).kind(ast))
        }
        _ => {
            node.kind(ast) == SyntaxKind::BinaryExpression
                && is_assignment_operator(node.operator_token(ast).kind(ast))
        }
    }
}

/// What `node` is of [`NamesOfProgram::others`]: `None` where it is none.
fn other_test(ast: &Ast, node: Node) -> Option<Option<Name>> {
    let parent = node.parent(ast);
    if parent.is_nil() {
        return None;
    }
    match parent.kind(ast) {
        SyntaxKind::VariableDeclaration if parent.initializer(ast) == node => {
            let name = parent.name(ast);
            (name.kind(ast) == SyntaxKind::Identifier && parent.type_(ast).is_nil())
                .then(|| Some(name.text_name(ast)))
        }
        SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => (parent.initializer(ast)
            == node
            && node.kind(ast) != SyntaxKind::VariableDeclarationList)
            .then_some(None),
        _ => None,
    }
}

/// The name that [`Checker::tests_that_name`] has the root of a reference by,
/// `node`: an identifier, `this` or `super`.
pub(super) fn root_name(ast: &Ast, node: Node) -> Option<Name> {
    match node.kind(ast) {
        SyntaxKind::Identifier => Some(node.text_name(ast)),
        SyntaxKind::ThisKeyword => Some(ast.names.intern("this")),
        SyntaxKind::SuperKeyword => Some(ast.names.intern("super")),
        _ => None,
    }
}

/// The name that `key`, a literal, is.
pub(super) fn literal_name(ast: &Ast, key: Node) -> Option<Name> {
    (key.is_some()
        && matches!(
            key.kind(ast),
            SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
        ))
    .then(|| key.text_name(ast))
}

/// The name of a declaration's `name`, where the text says it: of a computed
/// one a literal's, or the last of `[Symbol.iterator]`.
pub(super) fn name_written(ast: &Ast, name: Node) -> Option<Name> {
    if name.is_nil() {
        return None;
    }
    match name.kind(ast) {
        SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => Some(name.text_name(ast)),
        SyntaxKind::ComputedPropertyName => {
            let key = skip_parentheses(ast, name.expression(ast));
            if key.kind(ast) == SyntaxKind::PropertyAccessExpression {
                Some(key.name(ast).text_name(ast))
            } else {
                literal_name(ast, key)
            }
        }
        _ => literal_name(ast, name),
    }
}

/// Reads the names of the source `file` into `names`.
fn read_names(ast: &Ast, file: Node, names: &mut NamesOfProgram) {
    // An explicit stack: a source nests as deep as the parser allows.
    let mut pending = vec![(file, Node::NIL, None)];
    while let Some((node, around, other)) = pending.pop() {
        let (mut test, mut other) = (around, other);
        if is_function_like(ast, node) || is_class_like(ast, node) {
            (test, other) = (Node::NIL, None);
        } else if test.is_nil() && is_test(ast, node) {
            test = node;
        }
        // (What a function that a constant names tests is no test of the constant.)
        if other.is_none() && !is_function_like(ast, node) {
            other = other_test(ast, node).map(|constant| (node, constant));
        }
        if let Some(root) = root_name(ast, node) {
            let is_test_of_this = test.is_some() && node.kind(ast) != SyntaxKind::Identifier;
            let found = other.or(is_test_of_this.then_some((test, None)));
            if let Some(found) = found {
                let others = names.others.entry((file, root)).or_default();
                if others.last() != Some(&found) {
                    others.push(found);
                }
            }
        }
        if node.kind(ast) == SyntaxKind::Identifier && test.is_some() {
            let tests = names.tests.entry((file, node.text_name(ast)));
            let tests = tests.or_default();
            if tests.last() != Some(&test) {
                tests.push(test);
            }
        }
        let given = given_by_type(ast, node);
        if !given.is_empty() {
            for name in names_in(ast, node) {
                let known = names.given.entry((file, name)).or_default();
                known.extend(&given);
            }
        }
        read_member_written(ast, node, names);
        if by_two_names(ast, node).is_some() {
            names.by_two_names.push(node);
        }
        names.makes_members |= names_a_maker_of_members(ast, node);
        let is_default = matches!(node.kind(ast), SyntaxKind::ExportAssignment)
            || has_syntactic_modifier(ast, node, ModifierFlags::DEFAULT);
        if is_default {
            let name = ast.names.intern("default");
            names.declarations.entry(name).or_default().push(node);
        }
        if is_declaration(ast, node) {
            let name = name_written(ast, node.name(ast));
            // (One of a computed name may be any member that is read.)
            let is_computed = node.name(ast).is_some()
                && node.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName;
            let name = name.or_else(|| is_computed.then(Name::default));
            if let Some(name) = name {
                names.declarations.entry(name).or_default().push(node);
            }
        }
        node.for_each_child(ast, |child| {
            pending.push((child, test, other));
            false
        });
    }
}

/// What narrows by its type what `node` names: what the loop goes over whose target
/// `node` is, or the cases of the `switch` whose value it is.
fn given_by_type(ast: &Ast, node: Node) -> Vec<Node> {
    let parent = node.parent(ast);
    if parent.is_nil() {
        return Vec::new();
    }
    if parent.kind(ast) == SyntaxKind::SwitchStatement && parent.expression(ast) == node {
        let clauses = parent.case_block(ast).clauses(ast).nodes(ast);
        return clauses
            .iter()
            .filter(|clause| clause.kind(ast) == SyntaxKind::CaseClause)
            .map(|clause| clause.expression(ast))
            .collect();
    }
    // (A constant's value is no more than a test of the constant.)
    let is_of_a_loop = other_test(ast, node) == Some(None);
    is_of_a_loop
        .then(|| parent.expression(ast))
        .into_iter()
        .collect()
}

/// The names that `target` has.
fn names_in(ast: &Ast, target: Node) -> FxHashSet<Name> {
    let mut found = FxHashSet::default();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::Identifier {
            found.insert(node.text_name(ast));
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    found
}

/// The functions of `Object` that give an object a member whose name is a value,
/// and `Reflect`, which has more.
const MAKES_MEMBERS: [&str; 4] = [
    "fromEntries",
    "defineProperty",
    "defineProperties",
    "Reflect",
];

/// Whether `node` names one of [`MAKES_MEMBERS`].
fn names_a_maker_of_members(ast: &Ast, node: Node) -> bool {
    let is_name = matches!(
        node.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
    );
    is_name && MAKES_MEMBERS.contains(&node.text(ast))
}

/// Reads the member that `node` is into `names`, where an assignment writes it.
fn read_member_written(ast: &Ast, node: Node, names: &mut NamesOfProgram) {
    let is_access = matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    );
    if !is_access || !is_assignment_target(ast, node) {
        return;
    }
    let name = if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
        Some(node.name(ast).text_name(ast))
    } else {
        literal_name(ast, skip_parentheses(ast, node.argument_expression(ast)))
    };
    match name {
        Some(name) => {
            names.written.insert(name);
        }
        None => names.written_by_key.push(node),
    }
}

/// The names of the variable and of the key of `node`, where it is an access such
/// as `r[k]`.
pub(super) fn by_two_names(ast: &Ast, node: Node) -> Option<[Node; 2]> {
    if node.kind(ast) != SyntaxKind::ElementAccessExpression {
        return None;
    }
    let parts = [node.expression(ast), node.argument_expression(ast)];
    let parts = parts.map(|part| skip_outer_expressions(ast, part));
    let are_names = parts
        .iter()
        .all(|part| part.is_some() && part.kind(ast) == SyntaxKind::Identifier);
    are_names.then_some(parts)
}

/// Whether the type of the declaration `node` is written, and not inferred.
pub(super) fn is_written(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature => node.type_(ast).is_some(),
        SyntaxKind::Constructor | SyntaxKind::SetAccessor => true,
        _ => is_function_like(ast, node) && node.type_(ast).is_some(),
    }
}

impl Checker<'_> {
    /// Whether the type of `symbol`, a member with none written, may be asked
    /// for here though another is being inferred: none that is may be
    /// inferred from it.
    pub(super) fn is_inferred_apart(&mut self, symbol: SymbolId) -> bool {
        let of_a_type = CheckFlags::MAPPED
            | CheckFlags::REVERSE_MAPPED
            | CheckFlags::DEFERRED_TYPE
            | CheckFlags::SYNTHETIC;
        let data = self.sym(symbol);
        if data.check_flags.intersects(of_a_type) || data.declarations.is_empty() {
            return false;
        }
        let declarations = data.declarations.to_vec();
        self.are_inferred_apart(&declarations)
    }

    /// Whether the expression `node` may be checked here though a type is being
    /// inferred: none that is may be inferred from it.
    pub(super) fn is_checked_apart(&mut self, node: Node) -> bool {
        self.type_resolutions.is_empty() || self.are_inferred_apart(&[node])
    }

    /// Whether none of the types that are being inferred may be inferred from
    /// that of one of `asked`, declarations or expressions.
    fn are_inferred_apart(&mut self, asked: &[Node]) -> bool {
        let mut resolving = Vec::with_capacity(self.type_resolutions.len());
        for at in 0..self.type_resolutions.len() {
            let Some(target) = self.type_resolutions.get(at).map(|asked| asked.target) else {
                return false;
            };
            let found = match target {
                TypeSystemEntity::Node(node) => vec![node],
                TypeSystemEntity::Symbol(symbol) => self.sym(symbol).declarations.to_vec(),
                TypeSystemEntity::Signature(signature) => vec![self.sig(signature).declaration],
                TypeSystemEntity::Type(ty) => {
                    let symbol = self.ty(ty).symbol;
                    if symbol.is_nil() {
                        return false;
                    }
                    self.sym(symbol).declarations.to_vec()
                }
            };
            // (What no declaration makes is not told apart.)
            if found.is_empty() || found.iter().any(|node| node.is_nil()) {
                return false;
            }
            resolving.extend(found);
        }
        let ast = self.ast;
        asked.iter().all(|&asked| {
            let reached = self.reached_from(asked);
            !resolving
                .iter()
                .any(|&node| reached.declarations.contains(&node) || reached.checks(ast, node))
        })
    }

    /// Whether what the function `declaration` returns, where its return type
    /// is inferred, may be inferred from the check of the expression `read`.
    pub(super) fn may_return_what_is_read(&mut self, declaration: Node, read: Node) -> bool {
        let ast = self.ast;
        !is_written(ast, declaration) && self.reached_from(declaration).checks(ast, read)
    }

    /// What the type of `declaration` may be inferred from, found once.
    fn reached_from(&mut self, declaration: Node) -> Rc<Reached> {
        if let Some(known) = self
            .typed_facts
            .object_assign
            .inferred
            .reached
            .get(&declaration)
        {
            return Rc::clone(known);
        }
        let reached = Rc::new(self.walk_inferred(declaration));
        self.typed_facts
            .object_assign
            .inferred
            .reached
            .insert(declaration, Rc::clone(&reached));
        reached
    }

    /// The names of the program's sources, read once. (A declaration file
    /// writes each type.)
    pub(super) fn names_of_program(&mut self) -> Rc<NamesOfProgram> {
        if let Some(known) = &self.typed_facts.object_assign.inferred.names {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut names = NamesOfProgram::default();
        for file in self.files.clone() {
            if !with_source_file_info(ast, file, |info| info.is_declaration_file) {
                read_names(ast, file, &mut names);
            }
        }
        for tests in names.tests.values_mut().chain(names.given.values_mut()) {
            tests.sort_by_key(|test| test.pos(ast));
        }
        names.find_tested();
        let names = Rc::new(names);
        self.typed_facts.object_assign.inferred.names = Some(Rc::clone(&names));
        names
    }

    /// The tests and the assignments of its source that hold the root of a
    /// reference `root` ([`root_name`]), each the outermost.
    pub(super) fn tests_that_name(&mut self, root: Node) -> Vec<Node> {
        let ast = self.ast;
        let Some(name) = root_name(ast, root) else {
            return Vec::new();
        };
        let names = self.names_of_program();
        let file = get_source_file_of_node(ast, root);
        let tests = names.tests.get(&(file, name));
        let mut tests = tests.cloned().unwrap_or_default();
        let others = names.others.get(&(file, name)).into_iter().flatten();
        tests.extend(others.filter_map(|&(test, constant)| {
            // (A constant that no test names narrows nothing.)
            constant
                .is_none_or(|constant| names.tested.contains(&(file, constant)))
                .then_some(test)
        }));
        tests
    }

    /// Whether what the function `declaration` returns, where its return type
    /// is inferred, may be inferred from the type of the declaration `other`.
    pub(super) fn may_return_a_type_of(&mut self, declaration: Node, other: Node) -> bool {
        let ast = self.ast;
        !is_written(ast, declaration) && {
            let reached = self.reached_from(declaration);
            reached.declarations.contains(&other) || reached.checks(ast, other)
        }
    }

    /// [`Self::reached_from`], which is not kept.
    fn walk_inferred(&mut self, declaration: Node) -> Reached {
        let ast = self.ast;
        let names = self.names_of_program();
        let mut found = Reached::default();
        let mut members: FxHashSet<Name> = FxHashSet::default();
        let mut asked = vec![declaration];
        let mut texts = Vec::new();
        found.declarations.insert(declaration);
        let (mut has_key, mut has_module) = (false, false);
        loop {
            let mentions = if let Some(text) = texts.pop() {
                self.mentions_of(&names, text)
            } else if let Some(declaration) = asked.pop() {
                let file = get_source_file_of_node(ast, declaration);
                if with_source_file_info(ast, file, |info| info.is_declaration_file) {
                    continue;
                }
                Rc::new(self.asked_of(&names, declaration))
            } else {
                return found;
            };
            let read = mentions
                .members
                .len()
                .saturating_add(mentions.declarations.len())
                .saturating_add(mentions.texts.len());
            if !self.typed_facts.object_assign.inferred.takes(read) {
                found.anything = true;
                return found;
            }
            let any = (!mentions.members.is_empty()).then(Name::default);
            let named = mentions.members.iter().chain(&any);
            let named = named.filter(|&&name| members.insert(name));
            let named = named.flat_map(|name| names.declarations.get(name).into_iter().flatten());
            for &declaration in named.chain(&mentions.declarations) {
                if !self.typed_facts.object_assign.inferred.step() {
                    found.anything = true;
                    return found;
                }
                if found.declarations.insert(declaration) {
                    asked.push(declaration);
                }
            }
            for &text in &mentions.texts {
                if found.texts.insert(text) {
                    texts.push(text);
                }
            }
            // (A key reads a member of a value, whose type's members are all
            // read where the value is: but for a module's, read by name.)
            has_key |= mentions.has_key;
            has_module |= mentions.has_module;
            if mentions.anything || has_key && has_module {
                found.anything = true;
                return found;
            }
        }
    }

    /// What the type of the declaration `node` is inferred from.
    fn asked_of(&mut self, names: &NamesOfProgram, node: Node) -> Mentions {
        let ast = self.ast;
        let mut asked = Mentions::default();
        if is_written(ast, node) {
            asked.texts.extend(some(node.type_(ast)));
            if is_function_like(ast, node) {
                asked.declarations.extend(node.parameters(ast).iter());
                asked.texts.extend(node.type_parameters(ast).iter());
            }
            return asked;
        }
        match node.kind(ast) {
            _ if is_class_like(ast, node) => {
                asked.texts.extend(node.type_parameters(ast).iter());
                asked
                    .texts
                    .extend(node.heritage_clauses(ast).nodes(ast).iter());
                asked.declarations.extend(node.members(ast).iter());
            }
            // (A default import: what a module exports so.)
            SyntaxKind::ImportClause => {
                asked.members.insert(ast.names.intern("default"));
            }
            // (Its members are read by their names.)
            SyntaxKind::NamespaceImport => asked.has_module = true,
            SyntaxKind::BindingElement => {
                // (Its value is a part of what the whole pattern takes apart.)
                let mut around = node.parent(ast);
                while around.is_some()
                    && matches!(
                        around.kind(ast),
                        SyntaxKind::BindingElement
                            | SyntaxKind::ObjectBindingPattern
                            | SyntaxKind::ArrayBindingPattern
                    )
                {
                    around = around.parent(ast);
                }
                asked.declarations.extend(some(around));
            }
            _ => {
                asked.texts.push(node);
                self.read_place(&mut asked, node);
            }
        }
        // A variable or a field with no value is of what is assigned to it.
        if node.initializer(ast).is_nil() {
            match node.kind(ast) {
                SyntaxKind::VariableDeclaration => {
                    let statement = node.parent(ast).parent(ast);
                    if matches!(
                        statement.kind(ast),
                        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
                    ) {
                        asked.texts.extend(some(statement.expression(ast)));
                        asked.call_unnamed(ast);
                    }
                    self.read_tests(&mut asked, names, node.name(ast), node);
                }
                SyntaxKind::PropertyDeclaration => {
                    let members = node.parent(ast).members(ast);
                    asked.texts.extend(
                        members
                            .iter()
                            .filter(|member| member.kind(ast) == SyntaxKind::Constructor),
                    );
                }
                _ => {}
            }
        }
        asked
    }

    /// Reads what gives the expression that is or holds the declaration
    /// `node`, or whose parameter it is, its contextual type: a call it is an
    /// argument of, the type written for the variable it initializes, or for
    /// what a function around it returns.
    fn read_place(&mut self, asked: &mut Mentions, node: Node) {
        let ast = self.ast;
        let mut child = if node.kind(ast) == SyntaxKind::Parameter {
            node.parent(ast)
        } else {
            node
        };
        loop {
            let parent = child.parent(ast);
            if parent.is_nil() {
                return;
            }
            child = parent;
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::SpreadAssignment
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::AwaitExpression => {}
                SyntaxKind::BinaryExpression => asked.texts.push(parent.left(ast)),
                SyntaxKind::SatisfiesExpression => asked.texts.push(parent.type_(ast)),
                SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression => asked.texts.push(parent),
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration => {
                    asked.texts.extend(some(parent.type_(ast)));
                    return;
                }
                SyntaxKind::BindingElement => {
                    asked.declarations.insert(parent);
                    return;
                }
                SyntaxKind::ReturnStatement
                | SyntaxKind::YieldExpression
                | SyntaxKind::ArrowFunction => {
                    if parent.kind(ast) != SyntaxKind::ArrowFunction {
                        child = get_containing_function(ast, parent);
                    }
                    if child.is_nil() {
                        return;
                    }
                    let written = child.type_(ast);
                    if written.is_some() {
                        asked.texts.push(written);
                        return;
                    }
                }
                _ => return,
            }
        }
    }

    /// What `text` and what is within it mention, read once.
    fn mentions_of(&mut self, names: &NamesOfProgram, text: Node) -> Rc<Mentions> {
        if let Some(known) = self.typed_facts.object_assign.inferred.texts.get(&text) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found = Mentions::default();
        let mut narrowed = FxHashSet::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = vec![text];
        while let Some(node) = pending.pop() {
            if !self.typed_facts.object_assign.inferred.step() {
                found.anything = true;
            }
            if found.anything {
                break;
            }
            if let Some(variable) = self.read_node(&mut found, node) {
                for declaration in self.declarations_named(&mut found, variable) {
                    if narrowed.insert(declaration) {
                        self.read_tests(&mut found, names, variable, declaration);
                    }
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        let found = Rc::new(found);
        self.typed_facts
            .object_assign
            .inferred
            .texts
            .insert(text, Rc::clone(&found));
        found
    }

    /// Reads the members that `node` itself mentions into `found`; the node,
    /// where it is the name of a variable, a function or a type.
    fn read_node(&self, found: &mut Mentions, node: Node) -> Option<Node> {
        let ast = self.ast;
        let parent = node.parent(ast);
        match node.kind(ast) {
            SyntaxKind::PrivateIdentifier => {
                found.members.insert(node.text_name(ast));
            }
            SyntaxKind::Identifier => {
                let kind = parent.kind(ast);
                let is_shorthand = kind == SyntaxKind::ShorthandPropertyAssignment;
                if is_member_name(ast, node, parent) {
                    found.members.insert(node.text_name(ast));
                    return is_shorthand.then_some(node);
                }
                return (is_shorthand || !is_declaration_name(ast, node)).then_some(node);
            }
            SyntaxKind::ElementAccessExpression => {
                let key = skip_parentheses(ast, node.argument_expression(ast));
                match literal_name(ast, key) {
                    Some(name) => {
                        found.members.insert(name);
                    }
                    None => found.has_key = true,
                }
            }
            SyntaxKind::StringLiteral if parent.kind(ast) == SyntaxKind::LiteralType => {
                found.members.insert(node.text_name(ast));
            }
            // (The members of what `this` is, where it is no member's receiver.)
            SyntaxKind::ThisKeyword | SyntaxKind::ThisType | SyntaxKind::SuperKeyword => {
                let is_named = parent.kind(ast) == SyntaxKind::PropertyAccessExpression
                    || parent.kind(ast) == SyntaxKind::ElementAccessExpression
                        && parent.expression(ast) == node
                        && literal_name(
                            ast,
                            skip_parentheses(ast, parent.argument_expression(ast)),
                        )
                        .is_some();
                if !is_named {
                    found.declarations.extend(holder_of_this(ast, node));
                }
            }
            SyntaxKind::ImportType => found.anything = true,
            SyntaxKind::ForOfStatement
            | SyntaxKind::SpreadElement
            | SyntaxKind::ArrayBindingPattern
            | SyntaxKind::YieldExpression
            | SyntaxKind::AwaitExpression => found.call_unnamed(ast),
            SyntaxKind::ArrayLiteralExpression if is_assignment_target(ast, node) => {
                found.call_unnamed(ast);
            }
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword =>
            {
                found.call_unnamed(ast);
            }
            _ if is_function_like(ast, node)
                && has_syntactic_modifier(ast, node, ModifierFlags::ASYNC) =>
            {
                found.call_unnamed(ast);
            }
            _ => {}
        }
        None
    }

    /// Reads the declarations of what the identifier `node` names, a variable,
    /// a function or a type, by TypeScript's own lookup, into `found`; those of
    /// a variable, which a test may narrow.
    fn declarations_named(&mut self, found: &mut Mentions, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let meaning = SymbolFlags::VALUE
            | SymbolFlags::EXPORT_VALUE
            | SymbolFlags::TYPE
            | SymbolFlags::NAMESPACE;
        let named = self.ask_written(|checker, written| checker.name_of(node, meaning, written));
        if let Some(alias) = named.alias {
            // (An import names what a module exports, by its own text.)
            found
                .declarations
                .extend(self.sym(alias).declarations.iter().copied());
        }
        let Some(symbol) = named.symbol else {
            return Vec::new();
        };
        let symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        let declarations = self.sym(symbol).declarations.to_vec();
        found.declarations.extend(declarations.iter().copied());
        let mut variables = declarations;
        variables.retain(|declaration| {
            matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::Parameter
                    | SyntaxKind::BindingElement
            )
        });
        variables
    }

    /// Reads the tests that may narrow the variable named `name`, of the
    /// declaration `declaration`: those in the function around it, or in its
    /// source.
    fn read_tests(
        &mut self,
        found: &mut Mentions,
        names: &NamesOfProgram,
        name: Node,
        declaration: Node,
    ) {
        let ast = self.ast;
        if name.kind(ast) != SyntaxKind::Identifier {
            return;
        }
        let function = get_containing_function(ast, declaration);
        let around = if function.is_some() {
            function
        } else {
            get_source_file_of_node(ast, declaration)
        };
        let file = get_source_file_of_node(ast, declaration);
        let name = (file, name.text_name(ast));
        for known in [&names.tests, &names.given] {
            let tests = known.get(&name).map_or(&[][..], Vec::as_slice);
            let first = tests.partition_point(|test| test.pos(ast) < around.pos(ast));
            for &test in tests.iter().skip(first) {
                if !self.typed_facts.object_assign.inferred.step() {
                    found.anything = true;
                    return;
                }
                if test.pos(ast) > around.end(ast) {
                    break;
                }
                if around.contains(ast, test) {
                    found.texts.push(test);
                    // (A loop calls what an iterable has.)
                    if test.parent(ast).kind(ast) == SyntaxKind::ForOfStatement {
                        found.call_unnamed(ast);
                    }
                }
            }
        }
    }
}

/// `node`, where there is one.
fn some(node: Node) -> Option<Node> {
    node.is_some().then_some(node)
}

/// The class or the object literal whose value `this` is at `node`.
pub(super) fn holder_of_this(ast: &Ast, node: Node) -> Option<Node> {
    let mut around = node.parent(ast);
    while around.is_some() {
        if is_class_like(ast, around) || around.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            return Some(around);
        }
        around = around.parent(ast);
    }
    None
}

/// Whether the identifier `node`, in `parent`, is the name of a member that is
/// read, or of what a module exports.
fn is_member_name(ast: &Ast, node: Node, parent: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::PropertyAccessExpression => parent.name(ast) == node,
        SyntaxKind::QualifiedName => parent.right(ast) == node,
        SyntaxKind::BindingElement => {
            // (`{ a }` and `{ a: b }` read `a`; both declare.)
            let property = parent.property_name(ast);
            property == node
                || property.is_nil()
                    && parent.name(ast) == node
                    && parent.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
        }
        SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
            parent.name(ast) == node && is_assignment_target(ast, parent.parent(ast))
        }
        SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier => true,
        _ => false,
    }
}
