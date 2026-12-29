//! The values an expression may give (PRF-052): the operands of its `??`,
//! `||`, `&&`, conditionals, commas and assignments, each as the object or
//! array literal it is or by the type the check recorded for it, and the
//! values a member or an element of one gives, which a pattern takes apart.
//!
//! TypeScript joins the operands' types into one and may fold one into
//! another: these are the types before it does. The left operand of `&&`
//! gives its value only where that is falsy, a primitive, and is none.
//!
//! The walks are by explicit stacks, and read each node of an expression
//! once.

use rustc_hash::FxHashSet;
use std::rc::Rc;

use crate::ast::{Ast, try_get_property_name_text};
use crate::prelude::{
    Checker, IterationUse, Node, SyntaxKind, TypeFlags, TypeId, skip_parentheses,
};
use crate::sources::text_of;
use crate::type_parts::{recorded_type, union_members};

/// A value an expression may give.
#[derive(Clone, Copy)]
pub(super) enum Operand {
    /// That of an object or array literal the expression makes.
    Literal {
        node: Node,
        /// Whether a cast around it states another type of it.
        stated: bool,
    },
    /// One of a type, no union, `null` or `undefined`: the type itself, and
    /// for a type parameter its bound's (`None` where that is any value).
    Typed { ty: TypeId, read: Option<TypeId> },
}

/// What is read of a value.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// The property of the name.
    Property(String),
    /// The element at the place, of an array or a tuple.
    Element(usize),
    /// Any of the values a `for…of` or a spread gives.
    Iterated,
}

/// The steps still to take from a value, the next one first.
#[derive(Clone)]
struct Path {
    next: Option<Rc<(Step, Path)>>,
    /// Whether a cast around the value states its type.
    stated: bool,
}

impl Path {
    const END: Path = Path::end(false);

    const fn end(stated: bool) -> Path {
        Path { next: None, stated }
    }

    fn then(step: Step, rest: Path) -> Path {
        let stated = rest.stated;
        Path {
            next: Some(Rc::new((step, rest))),
            stated,
        }
    }

    /// This path of a value a cast states the type of.
    fn of_stated(self) -> Path {
        Path {
            stated: true,
            ..self
        }
    }

    /// The next step and the path after it.
    fn split(&self) -> Option<(Step, Path)> {
        let (step, rest) = &**self.next.as_ref()?;
        let rest = Path {
            next: rest.next.clone(),
            stated: self.stated || rest.stated,
        };
        Some((step.clone(), rest))
    }
}

/// The values `expression` may give.
pub(super) fn of_expression(
    checker: &mut Checker<'_>,
    ast: &Ast,
    expression: Node,
) -> Vec<Operand> {
    let mut walk = Walk::new(checker, ast);
    walk.pending.push((expression, Path::END));
    walk.run()
}

/// The values that `steps` each read of `values`, and those of the `default`
/// that stands for `undefined`.
pub(super) fn read_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    values: &[Operand],
    steps: &[Step],
    default: Option<Node>,
) -> Vec<Operand> {
    let mut walk = Walk::new(checker, ast);
    let names: Vec<&str> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Property(name) => Some(name.as_str()),
            Step::Element(_) | Step::Iterated => None,
        })
        .collect();
    // (A literal's properties are read once for all the names.)
    let by_names = names.len() == steps.len();
    if by_names {
        for value in values {
            if let Operand::Literal { node, stated } = *value
                && node.kind(ast) == SyntaxKind::ObjectLiteralExpression
            {
                walk.read_properties(node, names.clone(), &Path::end(stated));
            }
        }
    }
    for step in steps {
        for value in values {
            match *value {
                Operand::Literal { node, .. }
                    if by_names && node.kind(ast) == SyntaxKind::ObjectLiteralExpression => {}
                Operand::Literal { node, stated } => {
                    walk.read_literal(node, step.clone(), Path::end(stated));
                }
                Operand::Typed { ty, read } => {
                    walk.follow(read.unwrap_or(ty), &Path::then(step.clone(), Path::END));
                }
            }
        }
    }
    if let Some(default) = default {
        walk.pending.push((default, Path::END));
    }
    walk.run()
}

struct Walk<'w, 'c, 'a> {
    checker: &'w mut Checker<'c>,
    ast: &'a Ast,
    pending: Vec<(Node, Path)>,
    found: Vec<Operand>,
    /// The types found, each once.
    types: FxHashSet<TypeId>,
}

impl<'w, 'c, 'a> Walk<'w, 'c, 'a> {
    fn new(checker: &'w mut Checker<'c>, ast: &'a Ast) -> Self {
        Self {
            checker,
            ast,
            pending: Vec::new(),
            found: Vec::new(),
            types: FxHashSet::default(),
        }
    }

    fn run(mut self) -> Vec<Operand> {
        while let Some((node, path)) = self.pending.pop() {
            self.value(node, path);
        }
        self.found
    }

    /// Adds the values that `path` reads of the expression `node`, or the
    /// expressions that give them.
    fn value(&mut self, node: Node, path: Path) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => self.pending.push((node.expression(ast), path)),
            // (A cast states the type of a value, but not what a literal
            // it is of holds.)
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                let of = skip_parentheses(ast, node.expression(ast));
                if is_literal(ast, of) {
                    let is_const = crate::prelude::is_const_assertion(ast, node);
                    let path = if is_const { path } else { path.of_stated() };
                    self.pending.push((of, path));
                } else {
                    self.leaf(node, &path);
                }
            }
            SyntaxKind::ConditionalExpression => {
                self.pending.push((node.when_true(ast), path.clone()));
                self.pending.push((node.when_false(ast), path));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    self.pending.push((node.left(ast), path.clone()));
                    self.pending.push((node.right(ast), path));
                }
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken => {
                    self.pending.push((node.right(ast), path));
                }
                _ => self.leaf(node, &path),
            },
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                match self.step_of(node) {
                    Some(step) => self
                        .pending
                        .push((node.expression(ast), Path::then(step, path))),
                    None => self.leaf(node, &path),
                }
            }
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression => {
                match path.split() {
                    None => self.found.push(Operand::Literal {
                        node,
                        stated: path.stated,
                    }),
                    Some((step, rest)) => self.read_literal(node, step, rest),
                }
            }
            _ => self.leaf(node, &path),
        }
    }

    /// What the access `node` reads of the value it is of, where that is one
    /// an expression makes; of a variable's or a call's value the check
    /// recorded the read's own type, narrowed.
    fn step_of(&self, node: Node) -> Option<Step> {
        let ast = self.ast;
        let of = skip_parentheses(ast, node.expression(ast));
        if matches!(
            of.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::ThisKeyword
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
        ) || (is_access(ast, of) && self.starts_at_a_read(of))
        {
            return None;
        }
        step_read(ast, node)
    }

    /// Whether the chain of accesses that ends in `node` starts at a
    /// variable or a call.
    fn starts_at_a_read(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut at = node;
        while is_access(ast, at) {
            at = skip_parentheses(ast, at.expression(ast));
        }
        matches!(
            at.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::ThisKeyword
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
        )
    }

    /// Adds what `step`, and `rest` after it, reads of the literal
    /// `literal`.
    fn read_literal(&mut self, literal: Node, step: Step, rest: Path) {
        let ast = self.ast;
        if literal.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            match step {
                Step::Property(name) => self.read_properties(literal, vec![&name], &rest),
                Step::Element(place) => {
                    self.read_properties(literal, vec![&place.to_string()], &rest);
                }
                Step::Iterated => {}
            }
            return;
        }
        let place = match step {
            Step::Element(place) => Some(place),
            Step::Iterated => None,
            Step::Property(_) => return,
        };
        for (index, element) in literal.elements(ast).iter().enumerate() {
            match element.kind(ast) {
                // (Of an unknown count: any element may be past it.)
                SyntaxKind::SpreadElement => {
                    let of = Path::then(Step::Iterated, rest.clone());
                    self.pending.push((element.expression(ast), of));
                    self.rest_of_array(literal, index, &rest);
                    return;
                }
                SyntaxKind::OmittedExpression => {}
                _ if place.is_none_or(|place| place == index) => {
                    self.pending.push((element, rest.clone()));
                    if place.is_some() {
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    /// Adds what `rest` reads of each element of the array literal `literal`
    /// after the one at `spread`.
    fn rest_of_array(&mut self, literal: Node, spread: usize, rest: &Path) {
        let ast = self.ast;
        for element in literal.elements(ast).iter().skip(spread.saturating_add(1)) {
            match element.kind(ast) {
                SyntaxKind::SpreadElement => {
                    let of = Path::then(Step::Iterated, rest.clone());
                    self.pending.push((element.expression(ast), of));
                }
                SyntaxKind::OmittedExpression => {}
                _ => self.pending.push((element, rest.clone())),
            }
        }
    }

    /// Adds what `rest` reads of the properties `names` of the object literal
    /// `literal`: of each the last written, and those of the spreads after
    /// it.
    fn read_properties(&mut self, literal: Node, mut names: Vec<&str>, rest: &Path) {
        let ast = self.ast;
        let mut sought: FxHashSet<&str> = names.iter().copied().collect();
        // Whether the literal's type was read for each name still sought.
        let mut is_type_read = false;
        let properties: Vec<Node> = literal.properties(ast).iter().collect();
        for property in properties.into_iter().rev() {
            if sought.is_empty() {
                return;
            }
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                names.retain(|name| sought.contains(name));
                for name in &names {
                    let step = Step::Property((*name).to_owned());
                    self.pending
                        .push((property.expression(ast), Path::then(step, rest.clone())));
                }
                continue;
            }
            let Some(written) = try_get_property_name_text(ast, property.name(ast)) else {
                // (A computed name: the type says what the property holds.)
                if std::mem::replace(&mut is_type_read, true) {
                    continue;
                }
                names.retain(|name| sought.contains(name));
                for name in &names {
                    self.read_of_type(literal, name, rest);
                }
                continue;
            };
            let written = text_of(&written);
            if !sought.remove(written.as_str()) {
                continue;
            }
            match property.kind(ast) {
                SyntaxKind::PropertyAssignment => {
                    self.pending.push((property.initializer(ast), rest.clone()));
                }
                SyntaxKind::ShorthandPropertyAssignment => self.leaf(property.name(ast), rest),
                _ => self.read_of_type(literal, &written, rest),
            }
        }
    }

    /// Adds what `rest` reads of the property `name` by the type of the
    /// literal `literal`.
    fn read_of_type(&mut self, literal: Node, name: &str, rest: &Path) {
        if let Some(ty) = recorded_type(self.checker, literal) {
            let step = Step::Property(name.to_owned());
            self.follow(ty, &Path::then(step, rest.clone()));
        }
    }

    /// Adds what `path` reads of the value of `node`, by the type the check
    /// recorded for it.
    fn leaf(&mut self, node: Node, path: &Path) {
        if let Some(ty) = recorded_type(self.checker, node) {
            self.follow(ty, path);
        }
    }

    /// Adds the types of what `path` reads of a value of `ty`.
    fn follow(&mut self, ty: TypeId, path: &Path) {
        let mut types = vec![ty];
        let mut path = path;
        while let Some(next) = &path.next {
            let mut read = Vec::new();
            let mut seen = FxHashSet::default();
            for ty in types {
                for (member, bound) in self.members(ty) {
                    let member = bound.unwrap_or(member);
                    if let Some(ty) = self.step_type(member, &next.0)
                        && seen.insert(ty)
                    {
                        read.push(ty);
                    }
                }
            }
            types = read;
            path = &next.1;
        }
        for ty in types {
            for (ty, read) in self.members(ty) {
                if self.types.insert(read.unwrap_or(ty)) {
                    self.found.push(Operand::Typed { ty, read });
                }
            }
        }
    }

    /// The type `step` reads of a value of `ty`, no union, where it has one.
    fn step_type(&mut self, ty: TypeId, step: &Step) -> Option<TypeId> {
        self.checker.begin_query();
        let name = match step {
            Step::Property(name) => name.clone(),
            Step::Element(place) => place.to_string(),
            Step::Iterated => String::new(),
        };
        let read = if matches!(step, Step::Iterated) {
            let undefined = self.checker.undefined_type;
            self.checker.get_iterated_type_or_element_type(
                IterationUse::FOR_OF,
                ty,
                undefined,
                Node::NIL,
                false,
            )
        } else {
            let name = self.ast.names.intern(&name);
            self.checker
                .get_type_of_property_or_index_signature_of_type(ty, &name)
        };
        (!read.is_nil()).then_some(read)
    }

    /// The members of `ty` whose values may have members of their own: no
    /// `null`, `undefined` or primitive. A type parameter is given with its
    /// bound's members, or with none where it has no bound.
    fn members(&mut self, ty: TypeId) -> Vec<(TypeId, Option<TypeId>)> {
        let mut found = Vec::new();
        for member in union_members(self.checker, ty) {
            let flags = self.checker.ty(member).flags;
            if !flags.intersects(TypeFlags::INSTANTIABLE) {
                if self.has_members(member) {
                    found.push((member, Some(member)));
                }
                continue;
            }
            self.checker.begin_query();
            let bound = self.checker.get_base_constraint_of_type_exported(member);
            if bound.is_nil() || self.checker.ty(bound).flags.intersects(TypeFlags::UNKNOWN) {
                found.push((member, None));
                continue;
            }
            for part in union_members(self.checker, bound) {
                if self.has_members(part) {
                    found.push((member, Some(part)));
                }
            }
        }
        found
    }

    fn has_members(&self, ty: TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE | TypeFlags::INTERSECTION)
            && !self.checker.is_brand(ty)
    }
}

/// What the access `node` reads of the value it is of, where its key is
/// written.
pub(super) fn step_read(ast: &Ast, node: Node) -> Option<Step> {
    if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
        return Some(Step::Property(text_of(node.name(ast).text(ast))));
    }
    let key = skip_parentheses(ast, node.argument_expression(ast));
    Some(match key.kind(ast) {
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
            Step::Property(text_of(key.text(ast)))
        }
        SyntaxKind::NumericLiteral => {
            let text = text_of(key.text(ast));
            match text.parse() {
                Ok(place) => Step::Element(place),
                Err(_) => Step::Property(text),
            }
        }
        _ => return None,
    })
}

fn is_access(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    )
}

/// Whether `node` is an object or an array literal.
fn is_literal(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
    )
}
