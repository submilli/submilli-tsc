//! Where a value comes from, by what the program writes: the objects that an
//! expression's value is, each of a type with a setter alone of some names
//! (row `setter-only-read`, O-120, I-1734), though the expression's own type
//! reads them.
//!
//! A signature tells little of what a function returns (`setters`): `both(a,
//! b): A & B` may give a copy of the two or the target of both, `part(x, p):
//! Readonly<T>` either argument, `held(o, k): { value: T[K] }` a value it
//! read or one it holds. The body tells, where the program holds it. So an
//! expression is followed through parentheses, casts, conditions, variables
//! nothing assigns, members and elements of the literals they are read
//! straight off, patterns and the results of the functions it calls, with
//! their parameters as the arguments given.
//!
//! It is told only where **each** value it may be is such an object, or a
//! read of such a property: one that is not followed (another literal, a
//! member of an object that a name holds, which may be written through it,
//! `readonly` or not) may have the property, and TypeScript's typing stays.
//! A type tells its values where it is a class's that no class below
//! declares the property in. So no program that JavaScript runs as its types
//! say is an error, but in a branch that never runs.
//!
//! What it does not follow: a method that a subclass overrides, a generator
//! or an `async` function (a feature the product has off), a function that
//! comes back to itself, a call with a spread argument before the parameter,
//! and anything past [`DEPTH`] steps in one another, [`STEPS`] for one
//! question or [`OWNERS`] types.

use super::{Rules, setters::Names};
use crate::ast::{
    Ast, for_each_return_statement, is_async_function, is_class_like, is_const_assertion,
    is_function_like, is_static,
};
use crate::prelude::{
    FxHashMap, FxHashSet, MapperId, Node, ObjectFlags, SignatureId, SymbolFlags, SymbolId,
    SyntaxKind, TypeFlags, TypeId, skip_parentheses, try_get_property_name_text,
};
use crate::sources::{port_text, text_of};
use crate::type_parts::{recorded_type, union_members};
use std::rc::Rc;

/// Most steps, one in another, that a value is followed through.
const DEPTH: usize = 32;

/// Most types whose objects a value may be: a union of more is not told.
const OWNERS: usize = 64;

/// Most steps one question takes: a function called twice in each of many
/// that call each other would take a number past any bound.
const STEPS: usize = 256;

/// A step from a value to one it holds, the last to be taken first.
#[derive(Clone, PartialEq, Eq)]
enum Step {
    /// The property of this name.
    Property(String),
    /// Any element, as a `for…of` takes each.
    Element,
}

/// An expression whose value is asked, in the call whose parameters it reads,
/// if any (`frames`), and what is read off it.
#[derive(Clone)]
struct Place {
    node: Node,
    frame: Option<usize>,
    steps: Vec<Step>,
}

impl Place {
    /// What `steps` read off the value here.
    fn with(self, mut steps: Vec<Step>) -> Self {
        steps.extend(self.steps);
        Self { steps, ..self }
    }
}

/// A call of a function whose body is followed.
struct Frame {
    function: Node,
    /// The argument of each parameter that nothing assigns.
    parameters: FxHashMap<SymbolId, Place>,
    /// The object a method is called on.
    this: Option<Place>,
    /// What types the function's own types as the call gives them, the
    /// declared signature's first.
    mappers: Vec<MapperId>,
    /// The call's own frame.
    around: Option<usize>,
    /// The frame of the function that this one is written in, whose
    /// parameters its body reads too.
    outer: Option<usize>,
}

impl Search {
    /// `frame` and those of the functions around its own, inside out.
    fn written_in(&self, frame: Option<usize>) -> impl Iterator<Item = &Frame> {
        std::iter::successors(frame.and_then(|frame| self.frames.get(frame)), |frame| {
            self.frames.get(frame.outer?)
        })
    }

    /// The argument that the call of `frame`, or of a function around its
    /// own, gives the parameter `symbol`.
    fn given(&self, frame: Option<usize>, symbol: SymbolId) -> Option<&Place> {
        self.written_in(frame)
            .find_map(|frame| frame.parameters.get(&symbol))
    }
}

/// What a value is, where each it may be is told.
#[derive(Clone, Default)]
pub(super) struct Origins {
    /// The type of each object it may be, with the names that type has a
    /// setter alone of.
    pub(super) owners: Vec<(TypeId, Names)>,
    /// The name of a setter alone that it is a read of, if it may be one.
    read: Option<String>,
    /// Whether it may be `null` or `undefined` besides.
    is_nullish: bool,
    /// The expressions it was followed through.
    pub(super) through: Vec<Node>,
}

impl Origins {
    fn nullish() -> Self {
        Self {
            is_nullish: true,
            ..Self::default()
        }
    }

    /// What is one of `self` or of `other`.
    fn joined(mut self, other: Self) -> Self {
        for owner in other.owners {
            if !self.owners.iter().any(|(known, _)| *known == owner.0) {
                self.owners.push(owner);
            }
        }
        self.read = self.read.or(other.read);
        self.is_nullish |= other.is_nullish;
        self.through.extend(other.through);
        self
    }

    /// The name of the setter alone that the value is a read of, whatever ran.
    pub(super) fn is_read_of(&self) -> Option<&str> {
        if self.owners.is_empty() && !self.is_nullish {
            self.read.as_deref()
        } else {
            None
        }
    }

    /// The type that hides that `name` has a setter alone, the first where
    /// each object the value may be is of one.
    pub(super) fn hides(&self, name: &str) -> Option<TypeId> {
        let is_hidden =
            self.read.is_none() && self.owners.iter().all(|(_, names)| names.contains(name));
        if is_hidden {
            self.owners.first().map(|(owner, _)| *owner)
        } else {
            None
        }
    }
}

/// The classes of a program that extend another.
#[derive(Default)]
pub(super) struct Extending {
    /// By the name of each member they declare.
    by_member: FxHashMap<String, Vec<Node>>,
    /// Those with a member whose name is computed.
    open: Vec<Node>,
}

/// The names of the setters that a program's files declare with no getter
/// beside them.
#[derive(Default)]
pub(super) struct SetterNames {
    names: FxHashSet<String>,
    /// Whether one's name is computed.
    is_open: bool,
}

impl SetterNames {
    /// Those `files` declare.
    pub(super) fn of(ast: &Ast, files: &[Node]) -> Self {
        let mut found = Self::default();
        // By the class, the interface or the literal that declares each.
        let mut setters = FxHashSet::default();
        let mut getters = FxHashSet::default();
        for &root in files {
            super::for_each_node(ast, root, |node| {
                let declared = match node.kind(ast) {
                    SyntaxKind::SetAccessor => &mut setters,
                    SyntaxKind::GetAccessor => &mut getters,
                    _ => return,
                };
                match try_get_property_name_text(ast, node.name(ast)) {
                    Some(name) => {
                        let is_static = is_static(ast, node);
                        declared.insert((node.parent(ast), is_static, text_of(&name)));
                    }
                    None => found.is_open |= node.kind(ast) == SyntaxKind::SetAccessor,
                }
            });
        }
        found.names = setters
            .into_iter()
            .filter(|setter| !getters.contains(setter))
            .map(|(_, _, name)| name)
            .collect();
        found
    }

    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.is_open
    }

    pub(super) fn may_name(&self, name: &str) -> bool {
        self.is_open || self.names.contains(name)
    }
}

/// One question.
#[derive(Default)]
struct Search {
    frames: Vec<Frame>,
    steps: usize,
}

impl Rules<'_, '_, '_> {
    /// What the value of `node` is, asked once; `None` where one it may be is
    /// not told.
    pub(super) fn origins_of(&mut self, node: Node) -> Option<Rc<Origins>> {
        if let Some(known) = self.origins.get(&node) {
            return known.clone();
        }
        self.checker.begin_query();
        let mut search = Search::default();
        let place = Place {
            node,
            frame: None,
            steps: Vec::new(),
        };
        let found = self.follow(&mut search, place, 0).map(Rc::new);
        self.origins.insert(node, found.clone());
        found
    }

    /// The origins of the value at `place`, `depth` steps in.
    fn follow(&mut self, search: &mut Search, place: Place, depth: usize) -> Option<Origins> {
        search.steps = search.steps.saturating_add(1);
        if search.steps > STEPS || depth > DEPTH {
            return None;
        }
        let ast = self.ast;
        let place = Place {
            node: skip_parentheses(ast, place.node),
            ..place
        };
        let written = recorded_type(self.checker, place.node);
        let ty = written.map(|ty| self.instantiated(search, ty, place.frame));
        if place.steps.is_empty()
            && let (Some(written), Some(ty)) = (written, ty)
            && self.is_as_typed(search, &place, written)
            && let Some(told) = self.told_by_type(ty)
        {
            return self.told_of_each_below(place.node, told);
        }
        let is_whole = place.steps.is_empty();
        let node = place.node;
        let mut found = self.follow_form(search, place, depth.saturating_add(1))?;
        // (A test, or a cast, may have told it to be of a class below, whose
        // own property reads.)
        if is_whole
            && let Some(ty) = ty
            && self.is_told_below(ty, &found.owners)
        {
            return None;
        }
        found.through.push(node);
        Some(found)
    }

    /// Whether each value at `place` is one of its type `ty`, and not of one
    /// that TypeScript left out of it: it types `c ? view : x` as the `T` of
    /// `x` alone where `view` is a `Readonly<T>`, and so a `const`, a
    /// function's result that states no type and a type parameter given one.
    /// (Where no type parameter is in it, a read off the `const` itself has
    /// the error.) Nor is one told that the call of its own function leaves
    /// open.
    fn is_as_typed(&mut self, search: &Search, place: &Place, ty: TypeId) -> bool {
        let ast = self.ast;
        let node = place.node;
        let mut closed = ty;
        for frame in search.written_in(place.frame) {
            for &mapper in &frame.mappers {
                closed = self.checker.instantiate_type(closed, mapper);
            }
        }
        if place.frame.is_some() && self.checker.could_contain_type_variables(closed) {
            return false;
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::ConditionalExpression | SyntaxKind::BinaryExpression
        ) {
            return false;
        }
        if !self.checker.could_contain_type_variables(ty) {
            return true;
        }
        // (With one in it, a stated type alone: of a variable, or of a field
        // of such a value. A parameter is what the call gives it.)
        let mut at = skip_parentheses(ast, node);
        while at.kind(ast) == SyntaxKind::PropertyAccessExpression {
            let name = text_of(at.name(ast).text(ast));
            at = skip_parentheses(ast, at.expression(ast));
            let Some(of) = recorded_type(self.checker, at) else {
                return false;
            };
            let property = self
                .checker
                .get_property_of_type_exported(of, &port_text(&name));
            if !self.states_its_type(property) {
                return false;
            }
        }
        match at.kind(ast) {
            SyntaxKind::ThisKeyword => true,
            SyntaxKind::Identifier => {
                let symbol = self.checker.get_resolved_symbol(at);
                search.given(place.frame, symbol).is_none() && self.states_its_type(symbol)
            }
            _ => false,
        }
    }

    /// Whether the declaration of `symbol` writes its type.
    fn states_its_type(&self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some() && declaration.type_(self.ast).is_some()
    }

    /// The origins of a value of the type `ty`, where the type alone tells
    /// them: that of an object with a setter alone, or of no object.
    pub(super) fn told_by_type(&mut self, ty: TypeId) -> Option<Origins> {
        let mut found = Origins::default();
        for member in union_members(self.checker, ty) {
            if self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::NULLABLE)
            {
                found.is_nullish = true;
            }
        }
        let members = self.object_members(ty);
        if members.len() > OWNERS {
            return None;
        }
        for member in members {
            let names = self.setters_alone(member);
            if names.is_empty() {
                return None;
            }
            found.owners.push((member, names));
        }
        (found.is_nullish || !found.owners.is_empty()).then_some(found)
    }

    /// `told` of the value of `node` by its type, with the names alone that no
    /// object of a type below has otherwise: a `W` may be of a class that
    /// extends it and declares the getter. `None` where no name is left of
    /// one. (What `new W()` makes is of the class itself.)
    fn told_of_each_below(&mut self, node: Node, told: Origins) -> Option<Origins> {
        if self.makes_its_own_type(node) {
            return Some(told);
        }
        let mut owners = Vec::with_capacity(told.owners.len());
        for (owner, names) in told.owners {
            let names = self.names_of_each_below(owner, &names);
            if names.is_empty() {
                return None;
            }
            owners.push((owner, names));
        }
        Some(Origins { owners, ..told })
    }

    /// Whether `node` is `new C()` of a class `C` by its name, or an object
    /// literal: what makes an object of the very type it has.
    fn makes_its_own_type(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            return true;
        }
        if node.kind(ast) != SyntaxKind::NewExpression {
            return false;
        }
        let class = skip_parentheses(ast, node.expression(ast));
        if class.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(class);
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
    }

    /// Those of `names` that `owner`, a class's type, has a setter alone of in
    /// each of its objects; none of an interface or an object literal's type,
    /// which an object of any class may be of. Asked once.
    fn names_of_each_below(&mut self, owner: TypeId, names: &Names) -> Names {
        if let Some(known) = self.kept_below.get(&owner) {
            return Rc::clone(known);
        }
        let kept = self.names_no_class_below_declares(owner, names);
        self.kept_below.insert(owner, Rc::clone(&kept));
        kept
    }

    /// [`Self::names_of_each_below`], read.
    fn names_no_class_below_declares(&mut self, owner: TypeId, names: &Names) -> Names {
        let ast = self.ast;
        let symbol = self.checker.ty(owner).symbol;
        if symbol.is_nil() {
            return Names::default();
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return Names::default();
        }
        if !is_class_like(ast, declaration) {
            return Names::default();
        }
        let of_each = names
            .iter()
            .filter(|name| !self.is_a_class_below(declaration, name))
            .cloned()
            .collect();
        Rc::new(of_each)
    }

    /// Whether a part of `ty` is a type that derives from one of `owners`, and
    /// is not that one itself.
    fn is_told_below(&mut self, ty: TypeId, owners: &[(TypeId, Names)]) -> bool {
        let members = self.object_members(ty);
        if owners.is_empty() || members.len() > OWNERS {
            return !owners.is_empty();
        }
        members.into_iter().any(|member| {
            let data = self.checker.ty(member);
            let parts = if data.flags.intersects(TypeFlags::INTERSECTION) {
                data.types().to_vec()
            } else {
                vec![member]
            };
            parts.into_iter().any(|part| {
                self.is_of_a_declaration(part)
                    && owners.iter().any(|&(owner, _)| {
                        part != owner && self.checker.is_type_derived_from(part, owner)
                    })
            })
        })
    }

    /// Whether `part` is a class's or an interface's type.
    fn is_of_a_declaration(&self, part: TypeId) -> bool {
        self.checker
            .ty(part)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
    }

    /// `ty`, of the function of `frame`, as each call around gives it.
    fn instantiated(&mut self, search: &Search, ty: TypeId, frame: Option<usize>) -> TypeId {
        let mut ty = ty;
        let mut at = frame;
        while let Some(frame) = at.and_then(|at| search.frames.get(at)) {
            for &mapper in &frame.mappers {
                ty = self.checker.instantiate_type(ty, mapper);
            }
            at = frame.outer.or(frame.around);
        }
        ty
    }

    /// [`Self::follow`] by the form of the expression.
    fn follow_form(&mut self, search: &mut Search, place: Place, depth: usize) -> Option<Origins> {
        let ast = self.ast;
        let node = place.node;
        let at = |node: Node| Place {
            node,
            ..place.clone()
        };
        match node.kind(ast) {
            SyntaxKind::NonNullExpression | SyntaxKind::SatisfiesExpression => {
                self.follow(search, at(node.expression(ast)), depth)
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                let value = node.expression(ast);
                if !is_const_assertion(ast, node) {
                    // (Of an `unknown` the back end tests the value.)
                    let from = recorded_type(self.checker, value)?;
                    if self
                        .checker
                        .ty(from)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN)
                    {
                        return None;
                    }
                }
                self.follow(search, at(value), depth)
            }
            SyntaxKind::ConditionalExpression => {
                let when_true = self.follow(search, at(node.when_true(ast)), depth)?;
                let when_false = self.follow(search, at(node.when_false(ast)), depth)?;
                Some(when_true.joined(when_false))
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                    let left = self.follow(search, at(node.left(ast)), depth)?;
                    let right = self.follow(search, at(node.right(ast)), depth)?;
                    // (A read of a setter is an `undefined`, which goes on.)
                    let left = Origins {
                        read: None,
                        is_nullish: false,
                        ..left
                    };
                    Some(left.joined(right))
                }
                SyntaxKind::AmpersandAmpersandToken => {
                    let right = self.follow(search, at(node.right(ast)), depth)?;
                    Some(right.joined(Origins::nullish()))
                }
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => {
                    self.follow(search, at(node.right(ast)), depth)
                }
                _ => None,
            },
            SyntaxKind::Identifier => self.follow_name(search, place, depth),
            SyntaxKind::ThisKeyword => {
                let method = search
                    .written_in(place.frame)
                    .find(|frame| frame.function.kind(ast) != SyntaxKind::ArrowFunction)?;
                // (That of a function within the method is another's.)
                if !is_this_of(ast, node, method.function) {
                    return None;
                }
                let receiver = method.this.clone()?;
                self.follow(search, receiver.with(place.steps), depth)
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.follow_access(search, place, depth)
            }
            SyntaxKind::ObjectLiteralExpression => self.follow_member(search, place, depth),
            SyntaxKind::ArrayLiteralExpression => {
                let mut place = place;
                if place.steps.pop()? != Step::Element {
                    return None;
                }
                let mut found: Option<Origins> = None;
                for element in node.elements(ast).iter() {
                    let element = Place {
                        node: element,
                        ..place.clone()
                    };
                    let next = self.follow(search, element, depth)?;
                    found = Some(match found {
                        Some(found) => found.joined(next),
                        None => next,
                    });
                }
                found
            }
            SyntaxKind::CallExpression => self.follow_call(search, place, depth),
            _ => None,
        }
    }

    /// The origins of a variable's or a parameter's value.
    fn follow_name(&mut self, search: &mut Search, place: Place, depth: usize) -> Option<Origins> {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(place.node);
        if symbol.is_nil() || !self.is_never_assigned(symbol) {
            return None;
        }
        // (What a name's object holds may be written through it, or another
        // name of the object: `readonly` says nothing of `Object.assign`, a
        // cast, or a type without the word.)
        if !place.steps.is_empty() {
            return None;
        }
        if let Some(argument) = search.given(place.frame, symbol).cloned() {
            return self.follow(search, argument, depth);
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        let (value, steps) = self.first_value(declaration)?;
        let value = Place {
            node: value,
            frame: place.frame,
            steps,
        };
        self.follow(search, value, depth)
    }

    /// Whether nothing assigns the variable or the parameter `symbol` past its
    /// declaration.
    fn is_never_assigned(&mut self, symbol: SymbolId) -> bool {
        self.checker.is_constant_variable(symbol)
            || self.checker.is_parameter_or_mutable_local_variable(symbol)
                && !self.checker.is_symbol_assigned(symbol)
    }

    /// The expression that gives the variable of `declaration` its value, and
    /// what it takes of that: of a declaration, a `for…of` and an object
    /// pattern with no default. (A pattern's rest copies no setter, nor what
    /// a class's instance has it by: the copy has none of the names either.)
    fn first_value(&self, declaration: Node) -> Option<(Node, Vec<Step>)> {
        let ast = self.ast;
        let mut at = Some(declaration).filter(|node| node.is_some())?;
        // From the innermost element to the outermost: the steps are taken
        // from the last.
        let mut steps = Vec::new();
        while at.kind(ast) == SyntaxKind::BindingElement {
            let pattern = at.parent(ast);
            if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern
                || at.initializer(ast).is_some()
            {
                return None;
            }
            if at.dot_dot_dot_token(ast).is_nil() {
                let name = try_get_property_name_text(ast, at.property_name_or_name(ast))?;
                steps.push(Step::Property(text_of(&name)));
            }
            at = pattern.parent(ast);
        }
        if at.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let value = at.initializer(ast);
        if value.is_some() {
            return Some((value, steps));
        }
        let of = super::iterated_by(ast, at)?;
        steps.push(Step::Element);
        Some((of, steps))
    }

    /// The origins of what an access reads: `undefined`, of a property with a
    /// setter alone; else a member of the object it is read off.
    fn follow_access(
        &mut self,
        search: &mut Search,
        place: Place,
        depth: usize,
    ) -> Option<Origins> {
        let ast = self.ast;
        let node = place.node;
        let object = Place {
            node: node.expression(ast),
            frame: place.frame,
            steps: Vec::new(),
        };
        let names = if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
            let name = node.name(ast);
            if name.kind(ast) != SyntaxKind::Identifier {
                return None;
            }
            vec![text_of(name.text(ast))]
        } else {
            self.key_names(search, node.argument_expression(ast), place.frame)
        };
        let (first, others) = names.split_first()?;
        if place.steps.is_empty()
            && names.iter().any(|name| self.setter_names.may_name(name))
            && let Some(of) = self.follow(search, object.clone(), depth)
            && names.iter().all(|name| of.hides(name).is_some())
        {
            return Some(Origins {
                read: Some(first.clone()),
                through: of.through,
                ..Origins::default()
            });
        }
        if !others.is_empty() {
            return None;
        }
        let mut object = object;
        object.steps = place.steps;
        object.steps.push(Step::Property(first.clone()));
        self.follow(search, object, depth)
    }

    /// The names the key `key` of an access may give: of a parameter, those of
    /// its argument.
    fn key_names(&mut self, search: &Search, key: Node, frame: Option<usize>) -> Vec<String> {
        let mut key = skip_parentheses(self.ast, key);
        let mut frame = frame;
        for _ in 0..DEPTH {
            if key.kind(self.ast) != SyntaxKind::Identifier {
                break;
            }
            let symbol = self.checker.get_resolved_symbol(key);
            let Some(argument) = search.given(frame, symbol) else {
                break;
            };
            if !argument.steps.is_empty() {
                return Vec::new();
            }
            key = skip_parentheses(self.ast, argument.node);
            frame = argument.frame;
        }
        let Some(ty) = recorded_type(self.checker, key) else {
            return Vec::new();
        };
        let ty = self.instantiated(search, ty, frame);
        // (Every name it may be, or none is told: `keyof T` names each.)
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        if union_members(self.checker, ty)
            .into_iter()
            .all(|member| self.checker.ty(member).flags.intersects(literal))
        {
            self.literal_names(ty)
        } else {
            Vec::new()
        }
    }

    /// The origins of a member of the object literal at `place`, whose last
    /// step names it.
    fn follow_member(
        &mut self,
        search: &mut Search,
        place: Place,
        depth: usize,
    ) -> Option<Origins> {
        let ast = self.ast;
        let mut place = place;
        let Step::Property(name) = place.steps.pop()? else {
            return None;
        };
        let mut value = None;
        for property in place.node.properties(ast).iter() {
            let written = property.name(ast);
            // (A spread, or a computed name, may be the member too.)
            if written.is_nil() {
                return None;
            }
            if text_of(&try_get_property_name_text(ast, written)?) == name {
                value = Some(property);
            }
        }
        let value = value?;
        match value.kind(ast) {
            SyntaxKind::PropertyAssignment => {
                place.node = value.initializer(ast);
                self.follow(search, place, depth)
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                let symbol = self.checker.get_shorthand_assignment_value_symbol(value);
                if symbol.is_nil() || !place.steps.is_empty() || !self.is_never_assigned(symbol) {
                    return None;
                }
                let next = if let Some(argument) = search.given(place.frame, symbol).cloned() {
                    argument
                } else {
                    let declaration = self.checker.sym(symbol).value_declaration;
                    let (node, steps) = self.first_value(declaration)?;
                    Place {
                        node,
                        frame: place.frame,
                        steps,
                    }
                };
                self.follow(search, next, depth)
            }
            _ => None,
        }
    }

    /// The origins of a call's value: the target of the prelude's
    /// `Object.assign`; else what the function it calls returns, each.
    fn follow_call(&mut self, search: &mut Search, place: Place, depth: usize) -> Option<Origins> {
        let ast = self.ast;
        let call = place.node;
        // (To resolve one the check did not come to would record its types.)
        recorded_type(self.checker, call)?;
        let signature = self.checker.get_resolved_signature_exported(call);
        if signature.is_nil() {
            return None;
        }
        if self.checker.is_object_assign(signature) {
            let target = call.arguments(ast).iter().next()?;
            if !place.steps.is_empty() || target.kind(ast) == SyntaxKind::SpreadElement {
                return None;
            }
            return self.follow(
                search,
                Place {
                    node: target,
                    ..place
                },
                depth,
            );
        }
        let (function, written) = self.function_called(search, &place, signature)?;
        if is_async_function(ast, function)
            || function.kind(ast) != SyntaxKind::ArrowFunction
                && function.asterisk_token(ast).is_some()
            || self.is_within(search, place.frame, function)
        {
            return None;
        }
        let steps = place.steps;
        let outer = frame_around(ast, search, written, function);
        if outer.is_some() && outer != place.frame && !function.type_parameters(ast).is_empty() {
            // (Its own are of the types of the call, and the others of those
            // where it is written.)
            return None;
        }
        let mut frame = self.frame_of(search, (call, place.frame), function, signature);
        frame.outer = outer;
        let frame_id = search.frames.len();
        search.frames.push(frame);
        let mut returned = Vec::new();
        let body = function.body(ast);
        if body.kind(ast) == SyntaxKind::Block {
            for_each_return_statement(ast, body, |statement| {
                returned.push(statement.expression(ast));
                false
            });
        } else {
            returned.push(body);
        }
        let mut found: Option<Origins> = None;
        for value in returned {
            let next = if value.is_nil() {
                Origins::nullish()
            } else {
                let value = Place {
                    node: value,
                    frame: Some(frame_id),
                    steps: steps.clone(),
                };
                self.follow(search, value, depth)?
            };
            found = Some(match found {
                Some(found) => found.joined(next),
                None => next,
            });
        }
        found
    }

    /// Whether `frame`, or a call around it, is one of `function`.
    fn is_within(&self, search: &Search, frame: Option<usize>, function: Node) -> bool {
        let mut at = frame;
        while let Some(frame) = at.and_then(|at| search.frames.get(at)) {
            if frame.function == function {
                return true;
            }
            at = frame.around;
        }
        false
    }

    /// The function of a body that the call at `place`, resolved to
    /// `signature`, runs, with the frame it is written in or within: one
    /// declared, one that a `const` holds or an argument gives, or a method no
    /// class overrides.
    fn function_called(
        &mut self,
        search: &Search,
        place: &Place,
        signature: SignatureId,
    ) -> Option<(Node, Option<usize>)> {
        let ast = self.ast;
        let mut frame = place.frame;
        let mut callee = skip_parentheses(ast, place.node.expression(ast));
        for _ in 0..DEPTH {
            if callee.kind(ast) != SyntaxKind::Identifier {
                break;
            }
            let symbol = self.checker.get_resolved_symbol(callee);
            if symbol.is_nil() {
                return None;
            }
            if let Some(argument) = search.given(frame, symbol) {
                if !argument.steps.is_empty() {
                    return None;
                }
                frame = argument.frame;
                callee = skip_parentheses(ast, argument.node);
                continue;
            }
            let symbol = self.checker.sym(symbol);
            if symbol.flags.intersects(SymbolFlags::FUNCTION) {
                // (Of overloads, the implementation.)
                let function = symbol.declarations.iter().copied().find(|declaration| {
                    declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                        && declaration.body(ast).is_some()
                })?;
                return Some((function, frame));
            }
            let (_, value) = crate::copy_rules::const_value(self.checker, ast, callee)?;
            callee = skip_parentheses(ast, value);
        }
        match callee.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some((callee, frame)),
            SyntaxKind::PropertyAccessExpression => {
                let method = self.checker.sig(signature).declaration;
                let is_followed = method.is_some()
                    && method.kind(ast) == SyntaxKind::MethodDeclaration
                    && method.body(ast).is_some()
                    && is_class_like(ast, method.parent(ast))
                    && !self.is_declared_below(method, &text_of(callee.name(ast).text(ast)));
                is_followed.then_some((method, None))
            }
            _ => None,
        }
    }

    /// The frame of the call `call`, in the frame `around`, of `function`.
    fn frame_of(
        &mut self,
        search: &Search,
        (call, around): (Node, Option<usize>),
        function: Node,
        signature: SignatureId,
    ) -> Frame {
        let ast = self.ast;
        // The declared signature's own mapper first. One of another
        // declaration (a function type a `const` states, an overload) says
        // nothing of the function's own type parameters.
        let mut mappers = Vec::new();
        let mut at = signature;
        while at.is_some() {
            let signature = self.checker.sig(at);
            if signature.declaration != function {
                mappers.clear();
                break;
            }
            if signature.target.is_nil() {
                break;
            }
            mappers.push(signature.mapper);
            at = signature.target;
        }
        mappers.reverse();
        let own = search.frames.len();
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let told = arguments
            .iter()
            .position(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
            .unwrap_or(usize::MAX);
        let mut parameters = FxHashMap::default();
        let declared = function.parameters(ast).iter().filter(|parameter| {
            let name = parameter.name(ast);
            name.kind(ast) != SyntaxKind::Identifier || text_of(name.text(ast)) != "this"
        });
        for (at, parameter) in declared.enumerate() {
            let symbol = parameter.symbol(ast);
            if at >= told
                || parameter.dot_dot_dot_token(ast).is_some()
                || parameter.name(ast).kind(ast) != SyntaxKind::Identifier
                || symbol.is_nil()
                || !self.is_never_assigned(symbol)
            {
                continue;
            }
            let default = parameter.initializer(ast);
            let value = match arguments.get(at) {
                // (An `undefined` given takes the default.)
                Some(_) if default.is_some() => continue,
                Some(&argument) => (argument, around),
                None if default.is_some() => (default, Some(own)),
                None => continue,
            };
            parameters.insert(
                symbol,
                Place {
                    node: value.0,
                    frame: value.1,
                    steps: Vec::new(),
                },
            );
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let this = (function.kind(ast) == SyntaxKind::MethodDeclaration
            && callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && !is_static(ast, function))
        .then(|| Place {
            node: callee.expression(ast),
            frame: around,
            steps: Vec::new(),
        });
        Frame {
            function,
            parameters,
            this,
            mappers,
            around,
            outer: None,
        }
    }

    /// Whether a class of the program that extends the class of `member`
    /// declares one of its name, `name`, which a value of the class may have;
    /// asked once.
    fn is_declared_below(&mut self, member: Node, name: &str) -> bool {
        if let Some(&known) = self.declared_below.get(&member) {
            return known;
        }
        let is_declared = self.is_a_class_below(member.parent(self.ast), name);
        self.declared_below.insert(member, is_declared);
        is_declared
    }

    /// Whether a class that derives from `class` declares a member `name`.
    fn is_a_class_below(&mut self, class: Node, name: &str) -> bool {
        let ast = self.ast;
        let classes = match self.extending.take() {
            Some(classes) => classes,
            None => self.extending_classes(),
        };
        let mut below = classes.by_member.get(name).cloned().unwrap_or_default();
        below.extend(&classes.open);
        self.extending = Some(classes);
        let of = class.symbol(ast);
        if of.is_nil() {
            return true;
        }
        let of = self.checker.get_declared_type_of_symbol(of);
        below
            .into_iter()
            .filter(|&other| other != class)
            .any(|other| {
                let symbol = other.symbol(ast);
                symbol.is_nil() || {
                    let other = self.checker.get_declared_type_of_symbol(symbol);
                    self.checker.is_type_derived_from(other, of)
                }
            })
    }

    /// The classes of the program that extend another, by what they declare.
    fn extending_classes(&self) -> Extending {
        let ast = self.ast;
        let mut found = Extending::default();
        for &root in &self.sources {
            super::for_each_node(ast, root, |node| {
                if !is_class_like(ast, node) || node.heritage_clauses(ast).nodes(ast).is_empty() {
                    return;
                }
                let mut names = FxHashSet::default();
                let mut is_open = false;
                for member in node.members(ast).iter() {
                    // (A constructor's parameter with a modifier is a member.)
                    if member.kind(ast) == SyntaxKind::Constructor {
                        for parameter in member.parameters(ast).iter() {
                            let name = parameter.name(ast);
                            if name.kind(ast) == SyntaxKind::Identifier {
                                names.insert(text_of(name.text(ast)));
                            }
                        }
                    }
                    let name = member.name(ast);
                    if name.is_some() {
                        match try_get_property_name_text(ast, name) {
                            Some(name) => {
                                names.insert(text_of(&name));
                            }
                            None => is_open = true,
                        }
                    }
                }
                if is_open {
                    found.open.push(node);
                }
                for name in names {
                    found.by_member.entry(name).or_default().push(node);
                }
            });
        }
        found
    }
}

/// The frame of the function that `function` is written in, of `frame` and
/// those around it.
fn frame_around(ast: &Ast, search: &Search, frame: Option<usize>, function: Node) -> Option<usize> {
    let mut at = frame;
    while let Some(around) = at {
        let of = search.frames.get(around)?;
        let mut parent = function.parent(ast);
        while parent.is_some() && parent != of.function {
            parent = parent.parent(ast);
        }
        if parent.is_some() {
            return at;
        }
        at = of.outer;
    }
    None
}

/// Whether the `this` `node` is that of `method`: through arrow functions
/// alone.
fn is_this_of(ast: &Ast, node: Node, method: Node) -> bool {
    let mut at = node.parent(ast);
    while at.is_some() && at != method {
        if is_function_like(ast, at) && at.kind(ast) != SyntaxKind::ArrowFunction
            || is_class_like(ast, at)
        {
            return false;
        }
        at = at.parent(ast);
    }
    at.is_some()
}
