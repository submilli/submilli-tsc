//! What a guard's body may write a member by, past its test of it
//! (D-1012): the member proof (`members`) holds a test where the body
//! returns only if nothing the body runs writes a property. So the search
//! follows every call that is written: to a function or a class of the
//! program by the declaration its name always holds, to the prelude's own
//! by what is called (a global function, a method of a global object, of a
//! primitive, of an array, or of a `Set`, `Map` or `RegExp` made where the
//! name is declared). A call it cannot follow so (a method of a value that
//! the program may implement, as an `Iterator`'s `next`; a function held by
//! a parameter) may write.
//!
//! What it does not own: what runs with no call written (a getter, an
//! iterator, a `toString`), which TypeScript's own narrowing asks nothing
//! of either (row `implicit-calls`).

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

use std::collections::hash_map::Entry;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::Rules;
use crate::ast::{
    get_class_extends_heritage_element, get_this_container, is_assignment_expression,
    is_class_like, is_static, is_var_const, skip_parentheses,
};
use crate::prelude::{Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags};

/// The prelude's methods that write the object they are called on, or the
/// one they are given.
const WRITERS: [&str; 11] = [
    "assign",
    "copyWithin",
    "defineProperty",
    "fill",
    "pop",
    "push",
    "reverse",
    "shift",
    "sort",
    "splice",
    "unshift",
];

/// The functions and classes of the program whose search has an answer.
#[derive(Default)]
pub(super) struct Writers {
    /// Those that write no property, nor run one that may.
    quiet: FxHashSet<Node>,
    /// Those that write one, or run one that may.
    writing: FxHashSet<Node>,
    /// What each that writes none itself runs, with the call: its body is
    /// read once.
    runs: FxHashMap<Node, Rc<[(Node, Node)]>>,
}

impl Rules<'_, '_, '_> {
    /// What in the body of `function` writes a property, may, or runs a
    /// function that may: none where it and each function and class it
    /// reaches write no property. (Each function asked costs the program's
    /// allowance one; past it, the one asked last.)
    pub(super) fn writer_in(&mut self, function: Node) -> Option<Node> {
        // Each function met, with the function that calls it and the call.
        let mut met: FxHashMap<Node, Option<(Node, Node)>> = FxHashMap::default();
        met.insert(function, None);
        let mut functions = vec![function];
        while let Some(at) = functions.pop() {
            if self.writers.quiet.contains(&at) {
                continue;
            }
            if !self.pay(1) {
                return Some(at);
            }
            let mut called: Rc<[(Node, Node)]> = Rc::from([]);
            let mut writer = None;
            if at != function && self.writers.writing.contains(&at) {
                writer = Some(at);
            } else if let Some(known) = self.writers.runs.get(&at) {
                called = Rc::clone(known);
            } else {
                let mut runs = Vec::new();
                writer = self.writes_itself(at, &mut runs);
                if writer.is_none() {
                    called = Rc::from(runs);
                    self.writers.runs.insert(at, Rc::clone(&called));
                }
            }
            if let Some(writes) = writer.as_mut() {
                // (Every function on the way to it writes too; the asked
                // function's own call of the first is what it is told.)
                let mut function = at;
                self.writers.writing.insert(function);
                while let Some(Some((caller, call))) = met.get(&function) {
                    *writes = *call;
                    function = *caller;
                    self.writers.writing.insert(function);
                }
                return writer;
            }
            for &(function, call) in called.iter() {
                if let Entry::Vacant(entry) = met.entry(function) {
                    entry.insert(Some((at, call)));
                    functions.push(function);
                }
            }
        }
        // (Each function met reaches only functions met.)
        self.writers.quiet.extend(met.into_keys());
        None
    }

    /// What `run`, a function or a class that is constructed, itself writes
    /// a property by, or may: otherwise the functions and classes it runs,
    /// each with its call, are added to `called`.
    fn writes_itself(&mut self, run: Node, called: &mut Vec<(Node, Node)>) -> Option<Node> {
        let ast = self.ast;
        let class = is_class_like(ast, run).then_some(run);
        let mut stack = Vec::new();
        if class.is_some() {
            let base = get_class_extends_heritage_element(ast, run);
            if base.is_some() {
                let Some(class) = self.class_named(base.expression(ast)) else {
                    return Some(base);
                };
                called.extend(class.map(|class| (class, base)));
            }
            for member in run.members(ast).iter() {
                if member.kind(ast) == SyntaxKind::Constructor {
                    stack.push(member.body(ast));
                    stack.extend(member.parameters(ast).iter());
                } else if member.kind(ast) == SyntaxKind::PropertyDeclaration
                    && !is_static(ast, member)
                {
                    stack.push(member.initializer(ast));
                }
            }
        } else {
            stack.push(run.body(ast));
            stack.extend(run.parameters(ast).iter());
        }
        while let Some(node) = stack.pop() {
            if node.is_nil() {
                continue;
            }
            let written = match node.kind(ast) {
                SyntaxKind::BinaryExpression if is_assignment_expression(ast, node, false) => {
                    Some(node.left(ast))
                }
                SyntaxKind::PostfixUnaryExpression => Some(node.operand(ast)),
                SyntaxKind::PrefixUnaryExpression
                    if matches!(
                        node.operator(ast),
                        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
                    ) =>
                {
                    Some(node.operand(ast))
                }
                SyntaxKind::DeleteExpression
                | SyntaxKind::AwaitExpression
                | SyntaxKind::YieldExpression
                | SyntaxKind::TaggedTemplateExpression
                | SyntaxKind::ForOfStatement
                | SyntaxKind::ForInStatement
                | SyntaxKind::ClassExpression
                | SyntaxKind::ClassDeclaration
                    if !self.declares_its_values(node) =>
                {
                    return Some(node);
                }
                // (A constructor that returns an object makes another
                // `this` of a class that extends it.)
                SyntaxKind::ReturnStatement
                    if class.is_some() && node.expression(ast).is_some() =>
                {
                    return Some(node);
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    let Some(run) = self.called(node) else {
                        return Some(node);
                    };
                    called.extend(run.into_iter().map(|function| (function, node)));
                    None
                }
                _ => None,
            };
            if written.is_some_and(|written| {
                let written = skip_parentheses(ast, written);
                written.kind(ast) != SyntaxKind::Identifier
                    && !class.is_some_and(|class| self.is_own_member(written, class))
            }) {
                return Some(node);
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        None
    }

    /// Whether `written` is a member of the object that a constructor or a
    /// field's initializer of `class` makes (`this.code`), which is no value
    /// made before it.
    fn is_own_member(&self, written: Node, class: Node) -> bool {
        let ast = self.ast;
        if written.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let this = skip_parentheses(ast, written.expression(ast));
        this.kind(ast) == SyntaxKind::ThisKeyword
            && get_this_container(ast, this, false, false).parent(ast) == class
    }

    /// Whether `node` is a loop over values that declares the variable each
    /// is held by, and so writes no member.
    fn declares_its_values(&self, node: Node) -> bool {
        let ast = self.ast;
        matches!(
            node.kind(ast),
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
        ) && node.initializer(ast).kind(ast) == SyntaxKind::VariableDeclarationList
            && node.await_modifier(ast).is_nil()
    }

    /// The functions and classes of the program that the call (or `new`)
    /// `call` runs, the one it calls and those it is given by name; `None`
    /// where it may run another than it names, or one that may write a
    /// property.
    fn called(&mut self, call: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let mut run = Vec::new();
        if call.kind(ast) == SyntaxKind::NewExpression {
            run.extend(self.class_named(callee)?);
        } else if callee.kind(ast) != SyntaxKind::SuperKeyword && !self.is_builtin_call(callee) {
            // (`super(...)` runs the base, which the class has added.)
            run.push(self.function_named(callee)?);
        }
        if call.kind(ast) == SyntaxKind::NewExpression && call.argument_list(ast).is_nil() {
            return Some(run);
        }
        // (A function given to the call is run by it: one written there is
        // within the function that is walked.)
        for argument in call.arguments(ast).iter() {
            let argument = skip_parentheses(ast, argument);
            if matches!(
                argument.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            ) {
                continue;
            }
            let ty = self
                .checker
                .typed_facts()
                .expression(argument)
                .map(|facts| facts.ty)?;
            // (A global function of the prelude's, `map(String)`, writes
            // none, as where it is called.)
            if !self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .is_empty()
                && !self.is_global(argument)
            {
                run.push(self.function_named(argument)?);
            }
        }
        Some(run)
    }

    /// Whether `callee` is a function of the prelude's own that writes no
    /// object: a global one, or a method of a global object or of a value
    /// that is surely the prelude's.
    fn is_builtin_call(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        if callee.kind(ast) == SyntaxKind::Identifier {
            return self.is_global(callee);
        }
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || WRITERS.contains(&callee.name(ast).text(ast))
        {
            return false;
        }
        let of = skip_parentheses(ast, callee.expression(ast));
        self.is_global(of)
            || self.is_builtin_value(callee.expression(ast)) && self.is_builtin_member(callee)
            || self.is_made(of)
    }

    /// Whether the prelude alone declares the member that `callee` names: not
    /// one that the program adds to an array by an intersection.
    fn is_builtin_member(&mut self, callee: Node) -> bool {
        let member = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol);
        member.is_some_and(|member| self.is_prelude_symbol(member))
    }

    /// Whether `name` is a name the prelude declares.
    fn is_global(&mut self, name: Node) -> bool {
        if name.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        self.is_prelude_symbol(symbol)
    }

    fn is_prelude_symbol(&mut self, symbol: SymbolId) -> bool {
        let declarations = self.checker.sym(symbol).declarations.clone();
        !declarations.is_empty()
            && declarations
                .iter()
                .all(|&declaration| self.checker.is_prelude_declaration(declaration))
    }

    /// Whether every value of the expression `node` is a primitive or an
    /// array, whose methods no program implements (it has no class that
    /// extends `Array`).
    fn is_builtin_value(&mut self, node: Node) -> bool {
        const PRIMITIVE: TypeFlags = TypeFlags::STRING_LIKE
            .union(TypeFlags::NUMBER_LIKE)
            .union(TypeFlags::BIG_INT_LIKE)
            .union(TypeFlags::BOOLEAN_LIKE)
            .union(TypeFlags::NULLABLE);
        let Some(facts) = self.checker.typed_facts().expression(node) else {
            return false;
        };
        let mut ty = facts.ty;
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            ty = self.checker.get_base_constraint_of_type(ty);
            if ty.is_nil() {
                return false;
            }
        }
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.parts_of(part, TypeFlags::INTERSECTION)
                .into_iter()
                .any(|member| {
                    self.checker.ty(member).flags.intersects(PRIMITIVE)
                        || self.checker.is_array_or_tuple_type(member)
                })
        })
    }

    /// Whether `node` is an object made by a class of the prelude's (`new
    /// Set([...])`) or a regular expression, or a `const` of one: not one of
    /// a class of the program's that extends it.
    fn is_made(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut made = node;
        if node.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.held_symbol(node);
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            made = value;
        }
        while matches!(
            made.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::SatisfiesExpression
        ) {
            made = skip_parentheses(ast, made.expression(ast));
        }
        made.kind(ast) == SyntaxKind::RegularExpressionLiteral
            || made.kind(ast) == SyntaxKind::NewExpression
                && self.is_global(skip_parentheses(ast, made.expression(ast)))
    }

    /// The symbol the name `name` holds: an imported one's own (its
    /// module's, which no other writes).
    fn held_symbol(&mut self, name: Node) -> SymbolId {
        let symbol = self.checker.get_resolved_symbol(name);
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            return self.checker.resolve_alias(symbol);
        }
        symbol
    }

    /// The value the `const` of `symbol` is given, if it is one.
    fn value_of_const(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || !is_var_const(ast, declaration)
        {
            return None;
        }
        let value = declaration.initializer(ast);
        value.is_some().then(|| skip_parentheses(ast, value))
    }

    /// The class that `callee` always names: of the program, or none for
    /// one of the prelude's.
    #[expect(
        clippy::option_option,
        reason = "no class to follow is not a name that may hold any"
    )]
    fn class_named(&mut self, callee: Node) -> Option<Option<Node>> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, callee);
        if callee.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.held_symbol(callee);
        if self.is_prelude_symbol(symbol) {
            return Some(None);
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        (declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::ClassDeclaration
            && !self.checker.is_symbol_assigned(symbol))
        .then_some(Some(declaration))
    }

    /// The function of the program that the name `callee` always holds: a
    /// function declaration's, or the one a `const` is given.
    fn function_named(&mut self, callee: Node) -> Option<Node> {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.held_symbol(callee);
        let function = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                    && declaration.body(ast).is_some()
            });
        if let Some(function) = function {
            return (!self.checker.is_symbol_assigned(symbol)).then_some(function);
        }
        let value = self.value_of_const(symbol)?;
        matches!(
            value.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        )
        .then_some(value)
    }
}
