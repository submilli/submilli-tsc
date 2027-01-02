//! The functions that a value of the program surely is, holds or returns
//! (PRF-031, D-1006).
//!
//! A function's type tells its declaration, not that a value of the type is
//! that function: `let mk = () => ({ v: "a" }); mk = other;`. What a function
//! of the strict relation returns is told by its declaration where the value
//! surely is it, and for no other value: a function that the site's value is
//! or holds, by what is written there ([`Checker::sure_functions`]), in runs
//! of the relation of their own; and the method of a class, read on a value of
//! that class ([`Checker::class_member_function`]). A call is followed only
//! where the callee surely is the function ([`Checker::is_surely`]).
//!
//! What such a function returns, as a type that tells what the call makes, is
//! [`super::fresh_values`]'s.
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

use super::fresh_values::{DEPTH, STEPS};
use super::stability::is_written;
use super::written_types::WrittenNames;
use super::written_values::{
    given_members, gives_its_returns, holds_itself, is_made, is_plain_data, is_typed_by_its_place,
    is_value, member_name, past_transparent, read_of, returned_values, returns_as_written,
    values_of_returns, ways_out, ways_out_past_casts,
};
use crate::prelude::*;

/// Most types, but the primitives, that [`Checker::find_functions`] looks at;
/// past it a value may hold any function.
const PARTS: usize = 4096;

/// The functions that a value of a type is, holds or returns, as the type
/// names them.
#[derive(Clone, Debug)]
struct HeldFunctions {
    declarations: Rc<[Node]>,
    /// The type parameters around it that it may be or hold a value of,
    /// which any function may be.
    open: Rc<[TypeId]>,
}

/// What the questions of a program found of its functions.
#[derive(Default)]
pub(super) struct SureFunctions {
    /// By function: whether a call of it may give a value made there
    /// ([`Checker::gives_a_made_value`]).
    gives: FxHashMap<Node, bool>,
    /// By function: the values it returns ([`returned_values`]).
    returned: FxHashMap<Node, Rc<[Node]>>,
    /// By function: the values its calls give ([`Checker::values_given`]).
    given_back: FxHashMap<Node, Rc<[Node]>>,
    /// By function: whether a literal it returns is held by a member of its
    /// own ([`Checker::returns_a_holder`]).
    holders: FxHashMap<Node, bool>,
    /// Which of its parameters each function returns
    /// ([`Checker::parameters_returned`]).
    passed: FxHashMap<Node, Option<Rc<[usize]>>>,
    /// And which of those it does nothing else with
    /// ([`Checker::gives_back_alone`]).
    alone: FxHashMap<Node, Option<Rc<[usize]>>>,
    /// By type: the functions that a value of it holds
    /// ([`Checker::functions_of`]).
    functions: FxHashMap<(TypeId, Names), Option<HeldFunctions>>,
    /// By object literal a name holds: whether no part of it is or makes a
    /// function ([`is_plain_data`]).
    data: FxHashMap<Node, bool>,
    /// By object literal: the properties that give its members
    /// ([`given_members`]).
    given: FxHashMap<Node, FxHashMap<Name, Node>>,
    places: Option<Rc<Places>>,
    /// The names that the keys of [`Places::keys`] have, once asked for.
    key_names: Option<Rc<FxHashSet<Name>>>,
    /// Whether a member's write by a key that is no literal may store a
    /// function, once asked.
    keys_a_function: Option<bool>,
    /// Whether the program may write a function as an array's element, once
    /// asked ([`Checker::elements_a_function`]).
    elements_a_function: Option<bool>,
    /// The last site's values and the type of its place, with the functions
    /// those surely are or hold.
    site: Option<((Vec<Node>, TypeId), Option<Sure>)>,
    /// The sets of functions sites hold, by their functions in order: each
    /// set's number, from one.
    sets: FxHashMap<Vec<(Node, bool)>, u32>,
}

/// The functions that a site's values surely are or hold: wherever the type
/// of one is part of the values' types, the value there is that function.
#[derive(Clone, Debug)]
pub(super) struct Sure {
    /// Each with whether what it returns is known down its parts: else the
    /// value there is that function or another, each of which returns a
    /// literal written there.
    functions: Rc<FxHashMap<Node, bool>>,
    /// The set's number, which the keys of its runs' pairs hold.
    number: u32,
}

impl Sure {
    pub(super) const fn number(&self) -> u32 {
        self.number
    }
}

/// What of a type [`Checker::find_functions`] asks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Names {
    /// What a value of it is, holds or returns.
    Given,
    /// And what its functions take.
    Taken,
}

/// How a value stands in those of its site ([`Checker::sure_functions`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Stands {
    /// At a place of its own: its type is that place's.
    Alone,
    /// Beside others at one place, whose type may name but one of those
    /// that TypeScript takes for alike.
    Beside,
    /// What a function that stands so returns.
    Returned,
}

/// A value that a walk of [`Checker::sure_functions`] follows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Followed {
    value: Node,
    stands: Stands,
    /// Whether it is part of a value that a name holds, or an assignment's
    /// target: the program may then write its members and its elements by
    /// that name.
    kept: bool,
}

/// A walk of [`Checker::sure_functions`].
struct SureWalk<'n> {
    steps: usize,
    pending: Vec<Followed>,
    seen: FxHashSet<Followed>,
    functions: FxHashSet<Node>,
    /// Those of them that stand beside others.
    beside: FxHashSet<Node>,
    /// Whether one of these returns a value held elsewhere, so that the
    /// type of one tells no more of another's result than that it is a
    /// literal.
    apart: bool,
    /// Whether a value not known that stands beside another is or holds a
    /// function, for whose type the other's may stand.
    hidden: bool,
    /// The functions followed to what they return.
    followed: FxHashSet<(Node, Stands)>,
    /// The functions whose type is part of that of a value not known.
    elsewhere: FxHashSet<Node>,
    /// The type parameters that a value not known may be of, and those told
    /// yet.
    open: Vec<(TypeId, Stands)>,
    told: FxHashSet<(TypeId, Stands)>,
    /// By type parameter: the types that the calls followed give it, where
    /// they give another than itself.
    arguments: FxHashMap<TypeId, Vec<TypeId>>,
    /// Those of the functions followed as values, which the relation to the
    /// place's type gives.
    uncalled: FxHashSet<TypeId>,
    names: WrittenNames<'n>,
}

impl SureWalk<'_> {
    /// Notes what `functions` holds as that of a value not known, which
    /// stands as `stands` tells.
    fn leave(&mut self, functions: &HeldFunctions, stands: Stands) {
        self.open
            .extend(functions.open.iter().map(|&parameter| (parameter, stands)));
        self.elsewhere
            .extend(functions.declarations.iter().copied());
    }
}

/// Most sets of functions told apart: a key has 18 bits for their number.
pub(super) const SETS: u32 = 1 << 18;

/// What the program writes that lets another function stand where a type is
/// that of a function written there, all by name.
#[derive(Debug, Default)]
struct Places {
    /// The members the program writes, but as an object literal's own.
    written: FxHashSet<Name>,
    /// The members that a class with a base class declares.
    overridden: FxHashSet<Name>,
    /// The accesses by a key that is no literal, which it writes.
    keyed: Vec<Node>,
    /// The accesses by a literal number, which it writes.
    numbered: Vec<Node>,
    /// The calls of a method of an array's name that writes elements it is
    /// given ([`writes_elements`]).
    grown: Vec<Node>,
    /// The texts of the string literals, each of which may be a member's name in
    /// brackets.
    quoted: FxHashSet<Name>,
    /// The keys in brackets that are no literal, whose types may be of one.
    keys: Vec<Node>,
    /// Whether it may call one of those by another name.
    any_element: bool,
    /// Whether it may write a member of any name: `Object.assign` of an
    /// object that is no literal, a computed name of a class's member.
    any: bool,
    /// Whether a constructor returns a value, which `new` then gives in place
    /// of the class's own instance.
    constructs_another: bool,
}

/// What a method's receiver surely is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Receiver {
    /// A value of the very class or literal that declares or inherits it.
    Itself,
    /// That, or a value of a subclass.
    OrSubclass,
}

/// Whether a function of the default library's of this name writes members
/// of an object it is given.
fn writes_members(name: &str) -> bool {
    matches!(
        name,
        "assign" | "defineProperty" | "defineProperties" | "setPrototypeOf"
    )
}

/// Whether an array's method of this name writes elements it is given.
fn writes_elements(name: &str) -> bool {
    matches!(name, "push" | "unshift" | "splice" | "fill")
}

/// Whether the access `node` is what a call calls.
fn is_callee(ast: &Ast, node: Node) -> bool {
    let mut value = node;
    while value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        value = value.parent(ast);
    }
    let call = value.parent(ast);
    call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == value
}

/// How a part of a value that stands so does, beside `others` or not.
fn beside(stands: Stands, others: bool) -> Stands {
    if others && stands == Stands::Alone {
        Stands::Beside
    } else {
        stands
    }
}

impl Places {
    /// The places of the program's `files`: one walk of their nodes.
    fn of(ast: &Ast, files: &[Node]) -> Self {
        let mut places = Self::default();
        let mut pending = files.to_vec();
        while let Some(node) = pending.pop() {
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
            match node.kind(ast) {
                SyntaxKind::PropertyAccessExpression => {
                    let name = node.name(ast).text_name(ast);
                    // (Called by another name, it writes what its arguments
                    // say there.)
                    places.any |= writes_members(node.name(ast).text(ast)) && !is_callee(ast, node);
                    places.any_element |=
                        writes_elements(node.name(ast).text(ast)) && !is_callee(ast, node);
                    if is_written(ast, node) {
                        places.written.insert(name);
                    }
                }
                SyntaxKind::ElementAccessExpression => {
                    let key = node.argument_expression(ast);
                    let name =
                        is_string_or_numeric_literal_like(ast, key).then(|| key.text_name(ast));
                    places.any |= name.is_some() && writes_members(key.text(ast));
                    places.any_element |= name.is_some() && writes_elements(key.text(ast));
                    if name.is_none() {
                        places.keys.push(key);
                    }
                    if is_written(ast, node) {
                        if key.kind(ast) == SyntaxKind::NumericLiteral {
                            places.numbered.push(node);
                        }
                        match name {
                            Some(name) => {
                                places.written.insert(name);
                            }
                            None => places.keyed.push(node),
                        }
                    }
                }
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                    places.quoted.insert(node.text_name(ast));
                }
                SyntaxKind::ComputedPropertyName => places.keys.push(node.expression(ast)),
                SyntaxKind::CallExpression => places.assigns(ast, node),
                SyntaxKind::BindingElement => {
                    let property = if node.property_name(ast).is_some() {
                        node.property_name(ast)
                    } else {
                        node.name(ast)
                    };
                    // (An element that a pattern leaves out has no name: `[, x]`.)
                    places.any |= property.is_some()
                        && matches!(
                            property.kind(ast),
                            SyntaxKind::Identifier | SyntaxKind::StringLiteral
                        )
                        && writes_members(property.text(ast));
                }
                // (A subclass's member may stand where the base class's is
                // typed.)
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                    if is_class_like(ast, node.parent(ast)) =>
                {
                    let class = node.parent(ast);
                    match member_name(ast, node) {
                        Some(name) => {
                            if get_class_extends_heritage_element(ast, class).is_some() {
                                places.overridden.insert(name);
                            }
                        }
                        None => places.any = true,
                    }
                }
                SyntaxKind::ReturnStatement if node.expression(ast).is_some() => {
                    // (TypeScript's error where it is in none.)
                    let function = get_containing_function(ast, node);
                    places.constructs_another |=
                        function.is_some() && function.kind(ast) == SyntaxKind::Constructor;
                }
                SyntaxKind::Parameter
                    if is_parameter_property_declaration(ast, node, node.parent(ast))
                        && node.name(ast).kind(ast) == SyntaxKind::Identifier =>
                {
                    places.overridden.insert(node.name(ast).text_name(ast));
                }
                _ => {}
            }
        }
        places
    }

    /// Notes what the call `call` writes, where it is one of `Object.assign`
    /// or `Object.defineProperty`: the members its literals write, or any; or
    /// of an array's method that writes elements.
    fn assigns(&mut self, ast: &Ast, call: Node) {
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        match callee.name(ast).text(ast) {
            name if writes_elements(name) => self.grown.push(call),
            "assign" => {
                let Some((&target, sources)) = arguments.split_first() else {
                    return;
                };
                // (A new object: its type is the sources'.)
                if skip_parentheses(ast, target).kind(ast) == SyntaxKind::ObjectLiteralExpression {
                    return;
                }
                for &source in sources {
                    let source = skip_parentheses(ast, source);
                    if source.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                        self.any = true;
                        return;
                    }
                    for property in source.properties(ast).iter() {
                        match member_name(ast, property) {
                            Some(name) => {
                                self.written.insert(name);
                            }
                            None => self.any = true,
                        }
                    }
                }
            }
            name => self.any |= writes_members(name),
        }
    }
}

impl Checker<'_> {
    /// Whether what the function that the signature of the declaration
    /// `declaration` calls returns is surely what `declaration` does (the
    /// module documentation), and is held by its caller alone: a literal
    /// one of whose members reads it as `this` is held by that member at
    /// the type the literal has, unless the place the function is written at
    /// gives `this` its own. Where not `wholly`, the value may be another
    /// function too, each of which returns a literal written there.
    pub(super) fn returns_its_own(&mut self, declaration: Node, wholly: bool) -> bool {
        let ast = self.ast;
        let check = &self.strict_check;
        let known = check.known_function.is_some_and(|known| {
            let symbol = self.ty(known).symbol;
            symbol.is_some() && self.sym(symbol).value_declaration == declaration
        });
        if !known
            && !check
                .sure
                .as_ref()
                .and_then(|sure| sure.functions.get(&declaration))
                .is_some_and(|&known| known || !wholly)
        {
            return false;
        }
        is_typed_by_its_place(ast, declaration) || !self.returns_a_holder(declaration)
    }

    /// Whether a way out of the function `declaration` is an object literal
    /// that a function written in it holds by its `this`.
    fn returns_a_holder(&mut self, declaration: Node) -> bool {
        if let Some(&known) = self.strict_check.functions.holders.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let found = self.values_returned(declaration).iter().any(|&value| {
            let mut ways = Vec::new();
            ways_out_past_casts(ast, value, &mut ways);
            ways.into_iter().any(|way| {
                way.kind(ast) == SyntaxKind::ObjectLiteralExpression && holds_itself(ast, way)
            })
        });
        self.strict_check
            .functions
            .holders
            .insert(declaration, found);
        found
    }

    /// The values that the function `declaration` returns
    /// ([`returned_values`]), found once.
    pub(super) fn values_returned(&mut self, declaration: Node) -> Rc<[Node]> {
        let ast = self.ast;
        let returned = &mut self.strict_check.functions.returned;
        Rc::clone(
            returned
                .entry(declaration)
                .or_insert_with(|| Rc::from(returned_values(ast, declaration))),
        )
    }

    /// The values that a call of the function `declaration` gives, at
    /// whatever type it is written to return; none of a generator's or an
    /// `async` function's.
    pub(super) fn values_given(&mut self, declaration: Node) -> Rc<[Node]> {
        let ast = self.ast;
        let given = &mut self.strict_check.functions.given_back;
        Rc::clone(given.entry(declaration).or_insert_with(|| {
            if gives_its_returns(ast, declaration) {
                Rc::from(values_of_returns(ast, declaration))
            } else {
                Rc::from([])
            }
        }))
    }

    /// The type of the member `property` of a value of the class instance's
    /// type `source`, where it is the function that the class declares: a
    /// method, or a function that initializes a property of no written type,
    /// which the program writes no other value to and no subclass declares
    /// again. A value of the type is of the class, or a subclass's (O-30).
    pub(super) fn class_member_function(
        &mut self,
        source: TypeId,
        property: SymbolId,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let member = self.sym(property).value_declaration;
        if member.is_nil() || !is_class_like(ast, member.parent(ast)) {
            return None;
        }
        let declared = self.get_target_type(source);
        if !self.is_class_type(declared) {
            return None;
        }
        let function = match member.kind(ast) {
            SyntaxKind::MethodDeclaration => member,
            SyntaxKind::PropertyDeclaration if member.type_(ast).is_nil() => {
                past_transparent(ast, member.initializer(ast))
            }
            _ => return None,
        };
        if function.is_nil()
            || !is_function_like(ast, function)
            || !self.returns_a_made_value(function)
        {
            return None;
        }
        let name = member_name(ast, member)?;
        let places = self.places();
        if places.any || places.written.contains(&name) || places.overridden.contains(&name) {
            return None;
        }
        // (The types of the writes by a key are known once the files are
        // checked.)
        if !places.keyed.is_empty() && !self.strict_check.deciding {
            self.abandon_undecided();
            return None;
        }
        if self.keys_a_function() {
            return None;
        }
        let ty = self.get_type_of_symbol(property);
        let symbol = self.ty(ty).symbol;
        (symbol.is_some() && self.sym(symbol).value_declaration == function).then_some(ty)
    }

    /// Whether a write by a key that is no literal may store a function, by
    /// the types the check gave its places; not told before the files are
    /// checked.
    fn keys_a_function(&mut self) -> bool {
        let places = self.places();
        if places.keyed.is_empty() {
            return false;
        }
        if let Some(known) = self.strict_check.functions.keys_a_function {
            return known;
        }
        if !self.strict_check.deciding {
            return true;
        }
        let found = places.keyed.iter().any(|&access| {
            let object = self.type_of_value(access.expression(self.ast));
            // (An array's elements are no members a function is written at.)
            if self.is_array_type(object) || self.is_tuple_type(object) {
                return false;
            }
            let ty = self.type_of_value(access);
            self.may_hold_a_function(ty)
        });
        self.strict_check.functions.keys_a_function = Some(found);
        found
    }

    /// Whether the program may write a function as an array's element, or a
    /// value that holds one, by the types the check gave its places. Asked
    /// where the files are checked.
    fn elements_a_function(&mut self) -> bool {
        if let Some(known) = self.strict_check.functions.elements_a_function {
            return known;
        }
        let ast = self.ast;
        let places = self.places();
        let found = places.any_element
            || places.keyed.iter().chain(&places.numbered).any(|&access| {
                let object = self.type_of_value(access.expression(ast));
                (self.is_array_type(object) || self.is_tuple_type(object)) && {
                    let ty = self.type_of_value(access);
                    self.may_hold_a_function(ty)
                }
            })
            || places.grown.iter().any(|&call| {
                call.arguments(ast).iter().any(|argument| {
                    let argument = if is_spread_element(ast, argument) {
                        argument.expression(ast)
                    } else {
                        argument
                    };
                    let ty = self.type_of_value(argument);
                    self.may_hold_a_function(ty)
                })
            });
        self.strict_check.functions.elements_a_function = Some(found);
        found
    }

    /// Whether a value of the type `ty` may be a function of the program's,
    /// or hold one, as far as [`PARTS`] types tell.
    pub(super) fn may_hold_a_function(&mut self, ty: TypeId) -> bool {
        self.functions_of(ty, Names::Given).is_none_or(|functions| {
            !functions.open.is_empty() || !functions.declarations.is_empty()
        })
    }

    /// The functions of [`Checker::find_functions`], found once a type.
    fn functions_of(&mut self, ty: TypeId, names: Names) -> Option<HeldFunctions> {
        if let Some(known) = self.strict_check.functions.functions.get(&(ty, names)) {
            return known.clone();
        }
        let found = self.find_functions(ty, names);
        self.strict_check
            .functions
            .functions
            .insert((ty, names), found.clone());
        found
    }

    /// The declarations of the functions that a value of the type `ty` is,
    /// holds or returns, as its type names them, but the library's, and by
    /// `names` those that its functions take; none where that is not told. No type is instantiated for it: an instance
    /// of a generic type is asked as the declared type and its arguments
    /// ([`Checker::declared_parts`]), as its instances may have no end
    /// (`interface L<T> { next: L<T[]> }`) and grow at each.
    fn find_functions(&mut self, ty: TypeId, names: Names) -> Option<HeldFunctions> {
        let mut found: Vec<Node> = Vec::new();
        // (The type parameters whose arguments are asked too.)
        let mut bound = FxHashSet::default();
        let mut open = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            let flags = self.ty(ty).flags;
            // (A value of `any`, `unknown` or `object` is of no function's
            // type, and `never` has none.)
            if flags.intersects(
                TypeFlags::PRIMITIVE
                    | TypeFlags::NEVER
                    | TypeFlags::ANY_OR_UNKNOWN
                    | TypeFlags::NON_PRIMITIVE
                    | TypeFlags::INDEX
                    | TypeFlags::TEMPLATE_LITERAL
                    | TypeFlags::STRING_MAPPING,
            ) || !seen.insert(ty)
            {
                continue;
            }
            if seen.len() > PARTS {
                return None;
            }
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                pending.extend(self.ty(ty).types_list().iter().copied());
                continue;
            }
            if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let constraint = self.get_constraint_of_type(ty);
                if !bound.contains(&ty)
                    && !(constraint.is_some()
                        && self.ty(constraint).flags.intersects(TypeFlags::PRIMITIVE))
                {
                    open.push(ty);
                }
                pending.extend(Some(constraint).filter(|constraint| constraint.is_some()));
                continue;
            }
            match &self.ty(ty).data {
                // (A member's type is a part of the object's.)
                TypeData::IndexedAccess(access) => {
                    pending.push(access.object_type());
                    continue;
                }
                TypeData::Substitution(substitution) => {
                    pending.push(substitution.base_type());
                    continue;
                }
                _ => {}
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return None;
            }
            if let Some(parts) = self.declared_parts(ty, &mut bound)? {
                pending.extend(parts);
                continue;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                for signature in self.get_signatures_of_type(ty, kind).to_vec() {
                    let declaration = self.sig(signature).declaration;
                    found.extend(Some(declaration).filter(|declaration| declaration.is_some()));
                    bound.extend(self.sig(signature).type_parameters.iter().copied());
                    pending.push(self.get_return_type_of_signature(signature));
                    if names == Names::Taken {
                        for parameter in self.sig(signature).parameters.clone() {
                            pending.push(self.get_type_of_symbol(parameter));
                        }
                    }
                }
            }
            if self.is_of_the_library(ty) {
                continue;
            }
            for property in self.get_properties_of_type(ty) {
                pending.push(self.get_type_of_symbol(property));
            }
            for info in self.get_index_infos_of_type(ty).to_vec() {
                pending.push(self.index_info(info).value_type);
            }
        }
        found.sort_unstable();
        found.dedup();
        Some(HeldFunctions {
            declarations: Rc::from(found),
            open: Rc::from(open),
        })
    }

    /// Whether the object type `ty` is one that the library declares: a value
    /// of it holds functions of the library's, and what its type arguments
    /// do.
    fn is_of_the_library(&mut self, ty: TypeId) -> bool {
        if self.is_array_type(ty) || self.is_tuple_type(ty) {
            return true;
        }
        let symbol = self.ty(ty).symbol;
        let declaration = if symbol.is_some() {
            self.sym(symbol).declarations.first().copied()
        } else {
            None
        };
        declaration.is_some_and(|declaration| self.is_prelude_declaration(declaration))
    }

    /// The types whose parts are those of the object type `ty`, where it is
    /// an instance of a generic one (that one, as declared, and its type
    /// arguments) or a mapped type (what its members are made of); none
    /// where its own members are to be asked. Nothing where that is not told.
    /// The type parameters that the arguments are of are added to `bound`.
    #[expect(clippy::option_option, reason = "nothing told is not no parts")]
    fn declared_parts(
        &mut self,
        ty: TypeId,
        bound: &mut FxHashSet<TypeId>,
    ) -> Option<Option<Vec<TypeId>>> {
        let flags = self.ty(ty).object_flags;
        if flags
            .intersects(ObjectFlags::REVERSE_MAPPED | ObjectFlags::INSTANTIATION_EXPRESSION_TYPE)
        {
            return None;
        }
        if flags.intersects(ObjectFlags::REFERENCE) {
            let node = self.ty(ty).as_type_reference().node;
            if node.is_some() {
                // (An array or a tuple within an alias that names itself,
                // whose arguments each instance would make anew.)
                let declared = self.type_node_links.get(node).resolved_type;
                if declared.is_some() && declared != ty {
                    let mut parts = self.outer_arguments(ty, node, bound)?;
                    parts.push(declared);
                    return Some(Some(parts));
                }
                return Some(Some(self.get_type_arguments(ty).to_vec()));
            }
            let declared = self.get_target_type(ty);
            let of_the_library = self.is_of_the_library(ty);
            if declared == ty && !of_the_library {
                return Some(None);
            }
            let mut parts = self.get_type_arguments(ty).to_vec();
            if !of_the_library {
                let interface = self.ty(declared).as_interface_type();
                bound.extend(interface.type_parameters().iter().copied());
                bound.insert(interface.this_type);
                parts.push(declared);
            }
            return Some(Some(parts));
        }
        let mut parts = Vec::new();
        if flags.intersects(ObjectFlags::INSTANTIATED) {
            let symbol = self.ty(ty).symbol;
            let declaration = self.sym(symbol).declarations.first().copied()?;
            parts = self.outer_arguments(ty, declaration, bound)?;
            parts.push(self.ty(ty).as_object_type().target);
        } else if flags.intersects(ObjectFlags::MAPPED) {
            bound.insert(self.ty(ty).as_mapped_type().type_parameter);
            parts.push(self.get_template_type_from_mapped_type(ty));
        } else {
            return Some(None);
        }
        Some(Some(parts))
    }

    /// The type arguments that the instance `ty` of the type written at
    /// `declaration` has of the type parameters around it, where they are
    /// known.
    fn outer_arguments(
        &mut self,
        ty: TypeId,
        declaration: Node,
        bound: &mut FxHashSet<TypeId>,
    ) -> Option<Vec<TypeId>> {
        let mapper = self.ty(ty).as_object_type().mapper;
        let outer = self
            .type_node_links
            .get(declaration)
            .outer_type_parameters
            .clone()?;
        bound.extend(outer.iter().copied());
        Some(
            outer
                .iter()
                .map(|&parameter| self.get_mapped_type(parameter, mapper))
                .collect(),
        )
    }

    /// The functions that the running site's values surely are or hold, or
    /// that one of those returns, by what is written there: a function, a
    /// name of one, the members of a literal, there or that a `const` holds.
    /// Wherever the type of one is part of the values', the value there is
    /// that function: it is no part of the type of a value not followed; and
    /// of values one of which TypeScript's type may leave out for another's
    /// (an array's elements, a conditional's ways), each function gives
    /// nothing but what it makes, or is known by no more than the literal it
    /// returns. None where there is none, or where more
    /// than [`STEPS`] nodes beyond the site's own tell. Asked where the files
    /// are checked, for a place of the type `target`.
    pub(super) fn sure_functions(&mut self, target: TypeId) -> Option<Sure> {
        let check = &self.strict_check;
        let ast = self.ast;
        if check.unhooked || check.site_values.iter().any(|&value| !is_value(ast, value)) {
            return None;
        }
        if let Some(((values, asked), sure)) = &check.functions.site
            && *asked == target
            && *values == check.site_values
        {
            return sure.clone();
        }
        let values = check.site_values.clone();
        let mut names = self.written_names();
        names.follow_aliases();
        let stands = if values.len() > 1 {
            Stands::Beside
        } else {
            Stands::Alone
        };
        // (What is written at the site is followed once, and what it names
        // up to [`STEPS`].)
        let written = values.iter().fold(STEPS, |steps, value| {
            let length = value.end(ast).saturating_sub(value.pos(ast));
            steps.saturating_add(usize::try_from(length).unwrap_or(0))
        });
        let mut walk = SureWalk {
            steps: written,
            pending: values
                .iter()
                .map(|&value| Followed {
                    value,
                    stands,
                    kept: false,
                })
                .collect(),
            seen: FxHashSet::default(),
            functions: FxHashSet::default(),
            beside: FxHashSet::default(),
            apart: false,
            hidden: false,
            followed: FxHashSet::default(),
            elsewhere: FxHashSet::default(),
            open: Vec::new(),
            told: FxHashSet::default(),
            arguments: FxHashMap::default(),
            uncalled: FxHashSet::default(),
            names,
        };
        let sure = self
            .walk_sure(&mut walk)
            .and_then(|()| self.tell_parameters(&values, target, &mut walk))
            .and_then(|()| self.numbered(&walk));
        self.strict_check.functions.site = Some(((values, target), sure.clone()));
        sure
    }

    /// The functions that `walk` found and no value from elsewhere is of,
    /// numbered; none past [`SETS`].
    fn numbered(&mut self, walk: &SureWalk<'_>) -> Option<Sure> {
        if (walk.hidden || walk.apart)
            && walk.beside.iter().any(|&function| {
                self.makes_a_value(function)
                    && (walk.hidden || !self.returns_what_is_written(function))
            })
        {
            return None;
        }
        let functions: FxHashMap<Node, bool> = walk
            .functions
            .difference(&walk.elsewhere)
            .map(|&function| (function, !(walk.apart && walk.beside.contains(&function))))
            .collect();
        if functions.is_empty() {
            return None;
        }
        let mut set: Vec<(Node, bool)> = functions
            .iter()
            .map(|(&function, &wholly)| (function, wholly))
            .collect();
        set.sort_unstable();
        let sets = &mut self.strict_check.functions.sets;
        let next = u32::try_from(sets.len()).ok()?.checked_add(1)?;
        let number = *sets.entry(set).or_insert(next);
        (number < SETS).then(|| Sure {
            functions: Rc::new(functions),
            number,
        })
    }

    /// Whether what the function `function` returns is more than a primitive:
    /// it is of no weight otherwise which function its type stands for.
    fn makes_a_value(&mut self, function: Node) -> bool {
        let signature = self.get_signature_from_declaration(function);
        let returned = self.get_return_type_of_signature(signature);
        !self.is_all_primitive(returned)
    }

    /// Whether each way out of the function `function` is a literal or a
    /// function written there.
    fn returns_what_is_written(&mut self, function: Node) -> bool {
        let ast = self.ast;
        self.returns_only_literals(function)
            || returns_as_written(ast, function)
                && self.values_returned(function).iter().all(|&value| {
                    let mut ways = Vec::new();
                    ways_out(ast, value, &mut ways);
                    ways.into_iter().all(|way| {
                        is_function_expression_or_arrow_function(ast, way)
                            || matches!(
                                way.kind(ast),
                                SyntaxKind::ObjectLiteralExpression
                                    | SyntaxKind::ArrayLiteralExpression
                            )
                    })
                })
    }

    /// Follows the pending values of `walk` ([`Checker::sure_functions`]);
    /// none where nothing can be told of the site's functions.
    fn walk_sure(&mut self, walk: &mut SureWalk<'_>) -> Option<()> {
        let ast = self.ast;
        while let Some(Followed {
            value,
            stands,
            kept,
        }) = walk.pending.pop()
        {
            walk.steps = walk.steps.checked_sub(1)?;
            let value = past_transparent(ast, value);
            let followed = |value: Node, stands: Stands| Followed {
                value,
                stands,
                kept,
            };
            if value.is_nil() || !walk.seen.insert(followed(value, stands)) {
                continue;
            }
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                    self.follow_function(value, stands, walk)?;
                }
                // (A test may have left a name another type than its value's:
                // here, and at a member and a call that gives its argument
                // back, the relation reads that type.)
                SyntaxKind::Identifier if !self.has_its_own_type(value, &mut walk.names) => {
                    self.leave_value(value, stands, walk)?;
                }
                SyntaxKind::Identifier => match self.bound_value(value, &mut walk.names) {
                    Some(function) if is_function_like(ast, function) => {
                        self.follow_function(function, stands, walk)?;
                    }
                    Some(literal)
                        if stands != Stands::Returned
                            && literal.kind(ast) == SyntaxKind::ObjectLiteralExpression =>
                    {
                        self.follow_object(literal, stands, true, walk)?;
                    }
                    Some(name) if name.kind(ast) == SyntaxKind::Identifier => {
                        walk.pending.push(followed(name, stands));
                    }
                    _ => self.leave_value(value, stands, walk)?,
                },
                SyntaxKind::ObjectLiteralExpression => {
                    self.follow_object(value, stands, kept, walk)?;
                }
                SyntaxKind::ArrayLiteralExpression if kept && self.elements_a_function() => {
                    self.leave_value(value, stands, walk)?;
                }
                SyntaxKind::ArrayLiteralExpression => {
                    let elements: Vec<Node> = value.elements(ast).iter().collect();
                    let inner = beside(stands, elements.len() > 1);
                    for element in elements {
                        walk.steps = walk.steps.checked_sub(1)?;
                        match element.kind(ast) {
                            SyntaxKind::OmittedExpression => {}
                            SyntaxKind::SpreadElement => {
                                let spread = past_transparent(ast, element.expression(ast));
                                let inner = beside(stands, true);
                                if spread.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                                    walk.pending.push(followed(spread, inner));
                                } else {
                                    self.leave_value(spread, inner, walk)?;
                                }
                            }
                            _ => walk.pending.push(followed(element, inner)),
                        }
                    }
                }
                // (An assignment's value: its target holds a literal too, by
                // which the program may write its members.)
                SyntaxKind::BinaryExpression
                    if value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
                {
                    let assigned = past_transparent(ast, value.right(ast));
                    match assigned.kind(ast) {
                        SyntaxKind::ObjectLiteralExpression if stands != Stands::Returned => {
                            self.follow_object(assigned, stands, true, walk)?;
                        }
                        SyntaxKind::ArrowFunction
                        | SyntaxKind::FunctionExpression
                        | SyntaxKind::Identifier
                        | SyntaxKind::BinaryExpression => {
                            walk.pending.push(followed(assigned, stands));
                        }
                        _ => self.leave_value(value, stands, walk)?,
                    }
                }
                SyntaxKind::ConditionalExpression | SyntaxKind::BinaryExpression => {
                    let mut ways = Vec::new();
                    ways_out(ast, value, &mut ways);
                    // (Another operator's value.)
                    if ways.as_slice() == [value] {
                        self.leave_value(value, stands, walk)?;
                        continue;
                    }
                    let inner = beside(stands, ways.len() > 1);
                    walk.pending
                        .extend(ways.into_iter().map(|way| followed(way, inner)));
                }
                SyntaxKind::CallExpression
                    if let Some(passed) = self.passed_through(value)
                        && let ty = self.type_of_value(value)
                        && passed
                            .iter()
                            .any(|&argument| self.type_of_value(argument) == ty) =>
                {
                    let inner = beside(stands, passed.len() > 1);
                    walk.pending
                        .extend(passed.into_iter().map(|argument| followed(argument, inner)));
                }
                SyntaxKind::CallExpression => {
                    let signature = self.resolved_call(value).unwrap_or(SignatureId::NIL);
                    let declaration = if signature.is_some() {
                        self.declared_as(signature)
                    } else {
                        Node::NIL
                    };
                    if declaration.is_nil()
                        || self.is_prelude_declaration(declaration)
                        || !returns_as_written(ast, declaration)
                        || !self.is_surely(value.expression(ast), declaration)
                    {
                        self.leave_value(value, stands, walk)?;
                        continue;
                    }
                    self.note_arguments(signature, declaration, walk)?;
                    let returned = self.values_returned(declaration);
                    let inner = beside(stands, returned.len() > 1);
                    // (What a call makes, no name holds.)
                    walk.pending.extend(returned.iter().map(|&value| Followed {
                        value,
                        stands: inner,
                        kept: false,
                    }));
                }
                SyntaxKind::PropertyAccessExpression
                    if let Some((member, kept)) = self.member_read(value, walk) =>
                {
                    if member.kind(ast) == SyntaxKind::MethodDeclaration {
                        self.follow_function(member, stands, walk)?;
                    } else {
                        walk.pending.push(Followed {
                            value: member,
                            stands,
                            kept,
                        });
                    }
                }
                SyntaxKind::PropertyAccessExpression => {
                    let ty = self.type_of_value(value);
                    let signature = self.get_single_call_signature(ty);
                    let declaration = if signature.is_some() {
                        self.declared_as(signature)
                    } else {
                        Node::NIL
                    };
                    if declaration.is_some() && self.is_surely(value, declaration) {
                        self.note_arguments(signature, declaration, walk)?;
                        self.follow_function(declaration, stands, walk)?;
                    } else {
                        self.leave_value(value, stands, walk)?;
                    }
                }
                _ => self.leave_value(value, stands, walk)?,
            }
        }
        Some(())
    }

    /// Notes in `walk` what the signature `at`, an instance of that of the
    /// function `declaration`, gives each type parameter in scope there.
    fn note_arguments(
        &mut self,
        mut at: SignatureId,
        declaration: Node,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let mut mappers = Vec::new();
        while self.sig(at).target.is_some() {
            if self.sig(at).mapper.is_some() {
                mappers.push(self.sig(at).mapper);
            }
            at = self.sig(at).target;
        }
        if mappers.is_empty() {
            return Some(());
        }
        mappers.reverse();
        let mut parameters = self.get_outer_type_parameters(declaration, true);
        parameters.extend(self.sig(at).type_parameters.iter().copied());
        for parameter in parameters {
            walk.steps = walk.steps.checked_sub(1)?;
            let argument = self.seen_through(parameter, &mappers);
            if argument != parameter {
                walk.arguments.entry(parameter).or_default().push(argument);
            }
        }
        Some(())
    }

    /// Notes in `walk` what each type parameter that a value not known is of
    /// stands for: what the calls followed give it, and of a function that is
    /// a value itself, what the type `target` of the place tells its callers
    /// to. None where another call may give it more, but one around the
    /// site's `values`, whose parts have its type there and no function's.
    fn tell_parameters(
        &mut self,
        values: &[Node],
        target: TypeId,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let site = values.first().copied()?;
        while let Some((parameter, stands)) = walk.open.pop() {
            if !walk.told.insert((parameter, stands)) {
                continue;
            }
            let uncalled = walk.uncalled.contains(&parameter);
            if uncalled {
                walk.hidden |= stands != Stands::Alone;
                let functions = self.functions_of(target, Names::Taken)?;
                walk.leave(&functions, Stands::Alone);
            }
            let Some(arguments) = walk.arguments.get(&parameter).cloned() else {
                if uncalled || self.is_in_scope(parameter, site) {
                    continue;
                }
                return None;
            };
            for argument in arguments {
                walk.steps = walk.steps.checked_sub(1)?;
                self.leave_type(argument, stands, walk)?;
            }
        }
        Some(())
    }

    /// Whether the type parameter `parameter` is of a declaration around
    /// `site` (the `this` type of a class: of that class).
    fn is_in_scope(&self, parameter: TypeId, site: Node) -> bool {
        let ast = self.ast;
        let symbol = self.ty(parameter).symbol;
        if symbol.is_nil() {
            return false;
        }
        self.sym(symbol).declarations.iter().any(|&declaration| {
            let around = if declaration.kind(ast) == SyntaxKind::TypeParameter {
                declaration.parent(ast)
            } else {
                declaration
            };
            find_ancestor(ast, site, |node| node == around).is_some()
        })
    }

    /// The arguments one of which the call `call` surely gives back, at the
    /// type parameter that the result of its function is (`id<T>(t: T): T`):
    /// a function, or a name of what a `const` holds. None where it may give
    /// another value, or one that its body may write a member of.
    fn passed_through(&mut self, call: Node) -> Option<Vec<Node>> {
        self.passed_within(call, DEPTH)
    }

    /// [`Checker::passed_through`], where the argument may be such a call
    /// itself, `depth` deep (`id(id(make))`).
    fn passed_within(&mut self, call: Node, depth: usize) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        while self.sig(signature).target.is_some() {
            signature = self.sig(signature).target;
        }
        if declaration.is_nil() || self.sig(signature).type_parameters.is_empty() {
            return None;
        }
        let result = self.get_return_type_of_signature(signature);
        if !self.sig(signature).type_parameters.contains(&result) {
            return None;
        }
        let positions = self.parameters_returned(declaration)?;
        if !self.is_surely(call.expression(ast), declaration) {
            return None;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let mut passed = Vec::new();
        for (position, &argument) in arguments.iter().enumerate() {
            if is_spread_element(ast, argument) {
                return None;
            }
            if positions.binary_search(&position).is_err() {
                continue;
            }
            let mut ways = Vec::new();
            ways_out(ast, argument, &mut ways);
            for &way in &ways {
                if !is_function_expression_or_arrow_function(ast, way)
                    && way.kind(ast) != SyntaxKind::Identifier
                    && !(way.kind(ast) == SyntaxKind::CallExpression
                        && self.passed_within(way, depth.checked_sub(1)?).is_some())
                {
                    return None;
                }
            }
            passed.append(&mut ways);
        }
        (!passed.is_empty()).then_some(passed)
    }

    /// The positions of the parameters of the function `declaration` that
    /// it returns, where each way out of it is the name of one it never
    /// assigns; found once.
    fn parameters_returned(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        if let Some(known) = self.strict_check.functions.passed.get(&declaration) {
            return known.clone();
        }
        let found = self.find_parameters_returned(declaration);
        self.strict_check
            .functions
            .passed
            .insert(declaration, found.clone());
        found
    }

    /// See [`Checker::parameters_returned`].
    fn find_parameters_returned(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        let ast = self.ast;
        if !gives_its_returns(ast, declaration) {
            return None;
        }
        let parameters: Vec<Node> = declaration.parameters(ast).iter().collect();
        // (A `this` has no argument, and a rest, a pattern and a default
        // are other values than one.)
        if parameters
            .iter()
            .any(|&parameter| is_this_parameter(ast, parameter))
        {
            return None;
        }
        let at: FxHashMap<Node, usize> = parameters
            .into_iter()
            .enumerate()
            .filter(|&(_, parameter)| {
                parameter.dot_dot_dot_token(ast).is_nil()
                    && parameter.initializer(ast).is_nil()
                    && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
            })
            .map(|(position, parameter)| (parameter, position))
            .collect();
        let mut names = self.written_names();
        let mut positions = Vec::new();
        for value in values_of_returns(ast, declaration) {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            for way in ways {
                if way.kind(ast) != SyntaxKind::Identifier {
                    return None;
                }
                // (Or a name that a `const` gives it, `const u = t`.)
                let mut read = way;
                let mut symbol = self.sure_value(read, &mut names)?;
                for _ in 0..DEPTH {
                    if at.contains_key(&self.sym(symbol).value_declaration) {
                        break;
                    }
                    read = self
                        .bound_value(read, &mut names)
                        .filter(|bound| bound.kind(ast) == SyntaxKind::Identifier)?;
                    symbol = self.sure_value(read, &mut names)?;
                }
                let position = *at.get(&self.sym(symbol).value_declaration)?;
                if self.is_symbol_assigned(symbol) {
                    return None;
                }
                positions.push(position);
            }
        }
        positions.sort_unstable();
        positions.dedup();
        Some(Rc::from(positions))
    }

    /// The positions of the parameters that the function `declaration` gives
    /// back, where each is read nowhere but as what it returns: no other
    /// place holds the argument then.
    pub(super) fn gives_back_alone(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        if let Some(known) = self.strict_check.functions.alone.get(&declaration) {
            return known.clone();
        }
        let found = self.find_given_back_alone(declaration);
        self.strict_check
            .functions
            .alone
            .insert(declaration, found.clone());
        found
    }

    /// See [`Checker::gives_back_alone`].
    fn find_given_back_alone(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        let ast = self.ast;
        let positions = self.parameters_returned(declaration)?;
        let mut returned: FxHashMap<Name, usize> = FxHashMap::default();
        for &value in self.values_given(declaration).iter() {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            for way in ways {
                let times = returned.entry(way.text_name(ast)).or_default();
                *times = times.saturating_add(1);
            }
        }
        let parameters: Vec<Node> = declaration.parameters(ast).iter().collect();
        for &position in positions.iter() {
            let name = parameters.get(position)?.name(ast).text_name(ast);
            let times = returned.get(&name).copied()?;
            if self.times_named(declaration, &name) != times.saturating_add(1) {
                return None;
            }
        }
        (!positions.is_empty()).then_some(positions)
    }

    /// Follows the function `function`, which a value of `walk` surely is,
    /// to what it returns.
    fn follow_function(
        &mut self,
        function: Node,
        stands: Stands,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        walk.functions.insert(function);
        let signature = self.get_signature_from_declaration(function);
        walk.uncalled
            .extend(self.sig(signature).type_parameters.iter().copied());
        if stands != Stands::Alone {
            walk.beside.insert(function);
        }
        if !walk.followed.insert((function, stands)) {
            return Some(());
        }
        let inner = if stands == Stands::Alone {
            Stands::Alone
        } else {
            Stands::Returned
        };
        if !returns_as_written(ast, function) {
            let returned = self.get_return_type_of_signature(signature);
            return self.leave_type(returned, inner, walk);
        }
        let returned = self.values_returned(function);
        let inner = beside(inner, returned.len() > 1);
        for &value in returned.iter() {
            walk.steps = walk.steps.checked_sub(1)?;
            walk.pending.push(Followed {
                value,
                stands: inner,
                kept: false,
            });
        }
        Some(())
    }

    /// Follows the members of the object literal `literal`, one that a
    /// `const` holds, or a part of such a value, where `kept`: a member the
    /// program may write is then of its type alone.
    fn follow_object(
        &mut self,
        literal: Node,
        stands: Stands,
        kept: bool,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        // (A table of data, however long, is one step.)
        let data = &mut self.strict_check.functions.data;
        if kept
            && *data
                .entry(literal)
                .or_insert_with(|| is_plain_data(ast, literal))
        {
            return Some(());
        }
        let properties: Vec<Node> = literal.properties(ast).iter().collect();
        // (The values that computed names write are of one type.)
        let computed = properties.iter().any(|&property| {
            property.kind(ast) != SyntaxKind::SpreadAssignment
                && property.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName
        });
        let inner = beside(stands, computed);
        let followed = |value: Node| Followed {
            value,
            stands: inner,
            kept,
        };
        // (The members written so far that no spread was asked against.)
        let mut before: Vec<Node> = Vec::new();
        for property in properties {
            walk.steps = walk.steps.checked_sub(1)?;
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                // (Its member may stand for one written here, whose type is
                // then one of a union, or is not told by the type where that
                // is a type parameter's.)
                let spread = property.expression(ast);
                let ty = self.type_of_value(spread);
                if self.may_hold_a_function(ty) {
                    for member in std::mem::take(&mut before) {
                        let member = self.get_type_of_symbol(member.symbol(ast));
                        if self.may_hold_a_function(member) {
                            return None;
                        }
                    }
                }
                self.leave_type(ty, Stands::Beside, walk)?;
                continue;
            }
            before.push(property);
            let written =
                kept && member_name(ast, property).is_none_or(|name| self.is_member_written(&name));
            match property.kind(ast) {
                SyntaxKind::MethodDeclaration if !written => {
                    self.follow_function(property, inner, walk)?;
                }
                SyntaxKind::PropertyAssignment if !written => {
                    walk.pending.push(followed(property.initializer(ast)));
                }
                SyntaxKind::ShorthandPropertyAssignment if !written => {
                    walk.pending.push(followed(property.name(ast)));
                }
                kind => {
                    // (A member's symbol would check its value again.)
                    let ty = match kind {
                        SyntaxKind::PropertyAssignment => {
                            self.type_of_value(property.initializer(ast))
                        }
                        SyntaxKind::ShorthandPropertyAssignment => {
                            self.type_of_value(property.name(ast))
                        }
                        _ => self.get_type_of_symbol(property.symbol(ast)),
                    };
                    self.leave_type(ty, inner, walk)?;
                }
            }
        }
        Some(())
    }

    /// Whether the program may write another value to a member of the name
    /// `name` of an object literal that a name holds.
    pub(super) fn is_member_written(&mut self, name: &Name) -> bool {
        let places = self.places();
        places.any || places.written.contains(name) || self.keys_a_function()
    }

    /// The value, or the method, that `access` reads down the members of an
    /// object literal, one written there or that a `const` holds: none where
    /// another may be a member's value. With whether a name holds the
    /// literal.
    fn member_read(&mut self, access: Node, walk: &mut SureWalk<'_>) -> Option<(Node, bool)> {
        let ast = self.ast;
        let ty = self.type_of_value(access);
        let mut path = Vec::new();
        let mut value = access;
        while value.kind(ast) == SyntaxKind::PropertyAccessExpression {
            walk.steps = walk.steps.checked_sub(1)?;
            path.push(value.name(ast).text_name(ast));
            value = past_transparent(ast, value.expression(ast));
        }
        // (A name holds the literal: the program may write its members.)
        let mut kept = false;
        while let Some(name) = path.pop() {
            while value.kind(ast) == SyntaxKind::Identifier {
                walk.steps = walk.steps.checked_sub(1)?;
                value = self.bound_value(value, &mut walk.names)?;
                kept = true;
            }
            if value.kind(ast) != SyntaxKind::ObjectLiteralExpression
                || kept && self.is_member_written(&name)
            {
                return None;
            }
            let property = self.gives_member(value, &name)?;
            if path.is_empty() && self.get_type_of_symbol(property.symbol(ast)) != ty {
                return None;
            }
            value = match property.kind(ast) {
                SyntaxKind::MethodDeclaration if path.is_empty() => {
                    return Some((property, kept));
                }
                SyntaxKind::PropertyAssignment => past_transparent(ast, property.initializer(ast)),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                _ => return None,
            };
        }
        Some((value, kept))
    }

    /// The property of the object literal `literal` that gives its member
    /// `name` the value it has ([`given_members`]).
    fn gives_member(&mut self, literal: Node, name: &Name) -> Option<Node> {
        let ast = self.ast;
        let given = &mut self.strict_check.functions.given;
        given
            .entry(literal)
            .or_insert_with(|| given_members(ast, literal))
            .get(name)
            .copied()
    }

    /// Notes in `walk` the value `value`, which is not followed.
    fn leave_value(&mut self, value: Node, stands: Stands, walk: &mut SureWalk<'_>) -> Option<()> {
        let ty = self.type_of_value(value);
        self.leave_type(ty, stands, walk)
    }

    /// Notes in `walk` a value of the type `ty` that is not followed: the
    /// functions its type names are any of their types; none where it is, or
    /// holds, a function beside another whose type may stand for its own.
    fn leave_type(&mut self, ty: TypeId, stands: Stands, walk: &mut SureWalk<'_>) -> Option<()> {
        // (There is no value of `never`.)
        if self.is_all_primitive(ty) || self.ty(ty).flags.intersects(TypeFlags::NEVER) {
            return Some(());
        }
        let functions = self.functions_of(ty, Names::Given)?;
        walk.apart |= stands == Stands::Returned;
        walk.hidden |= stands != Stands::Alone && !functions.declarations.is_empty();
        walk.leave(&functions, stands);
        Some(())
    }

    /// Whether the name `name`, where it surely names one value, has that
    /// value's type where it stands.
    pub(super) fn has_its_own_type(&mut self, name: Node, names: &mut WrittenNames<'_>) -> bool {
        self.sure_value(name, names)
            .is_none_or(|symbol| self.get_type_of_symbol(symbol) == self.type_of_value(name))
    }

    /// The value the name `name` surely has: the function or the class it
    /// declares, or the initializer of a variable of no written type that
    /// nothing assigns.
    fn bound_value(&mut self, name: Node, names: &mut WrittenNames<'_>) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.sure_value(name, names)?;
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() {
            return None;
        }
        match bound.kind(ast) {
            SyntaxKind::FunctionDeclaration | SyntaxKind::ClassDeclaration => Some(bound),
            SyntaxKind::VariableDeclaration if bound.type_(ast).is_nil() => {
                self.initial_value(symbol, bound)
            }
            _ => None,
        }
    }

    /// The initializer of the variable `symbol`, declared by `bound`, where
    /// nothing assigns it another value.
    pub(super) fn initial_value(&mut self, symbol: SymbolId, bound: Node) -> Option<Node> {
        let ast = self.ast;
        if bound.name(ast).kind(ast) != SyntaxKind::Identifier
            || !(is_var_const(ast, bound) || self.is_never_assigned(symbol))
        {
            return None;
        }
        Some(past_transparent(ast, bound.initializer(ast))).filter(|value| value.is_some())
    }

    /// The value of the variable `name`, of a written type or none, where
    /// nothing assigns it another.
    pub(super) fn value_of_variable(&mut self, name: Node) -> Option<Node> {
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let bound = self.sym(symbol).value_declaration;
        (bound.is_some() && bound.kind(self.ast) == SyntaxKind::VariableDeclaration)
            .then(|| self.initial_value(symbol, bound))
            .flatten()
    }

    /// Whether the variable `symbol` is one of a `let` that nothing assigns,
    /// by its name or as a member of its namespace.
    pub(super) fn is_never_assigned(&mut self, symbol: SymbolId) -> bool {
        let data = self.sym(symbol);
        let (declaration, name) = (data.value_declaration, data.name.clone());
        is_var_let(self.ast, declaration)
            && !self.is_symbol_assigned(symbol)
            && !self.is_member_written(&name)
    }

    fn places(&mut self) -> Rc<Places> {
        if let Some(places) = &self.strict_check.functions.places {
            return Rc::clone(places);
        }
        let ast = self.ast;
        let files: Vec<Node> = self
            .files
            .iter()
            .copied()
            .filter(|&file| !with_source_file_info(ast, file, |info| info.is_declaration_file))
            .collect();
        let places = Rc::new(Places::of(ast, &files));
        self.strict_check.functions.places = Some(Rc::clone(&places));
        places
    }

    /// The declaration of the signature `signature`, nil of a union's, which
    /// stands for each member's.
    pub(super) fn declared_as(&self, signature: SignatureId) -> Node {
        let mut at = signature;
        while at.is_some() {
            if self.sig(at).composite.is_some() {
                return Node::NIL;
            }
            at = self.sig(at).target;
        }
        self.sig(signature).declaration
    }

    /// The signature the check of `call` resolved it to, where it did.
    pub(super) fn resolved_call(&self, call: Node) -> Option<SignatureId> {
        self.signature_links
            .try_get(call)
            .map(|links| links.resolved_signature)
            .filter(|signature| signature.is_some())
    }

    /// Whether a call of the function `declaration` may give a value made
    /// there: a way out of it is written as one, as a name that alone reads a
    /// variable, or as a part of either, or it may have an empty array that an
    /// assignment gave to a place.
    pub(super) fn gives_a_made_value(&mut self, declaration: Node) -> bool {
        self.gives_a_written_value(declaration)
            // (A `[]` that an assignment gave is of the place's type, `empty_arrays`.)
            || self
                .values_given(declaration)
                .iter()
                .any(|&value| self.may_hold_an_empty_array(value))
    }

    /// See [`Checker::gives_a_made_value`], but for an assignment.
    fn gives_a_written_value(&mut self, declaration: Node) -> bool {
        if let Some(&known) = self.strict_check.functions.gives.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let made = self.values_given(declaration).iter().any(|&value| {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            ways.into_iter().any(|way| {
                let read = read_of(ast, way);
                is_made(ast, read)
                    || read.kind(ast) == SyntaxKind::Identifier && self.read_once(read).is_some()
            })
        });
        self.strict_check.functions.gives.insert(declaration, made);
        made
    }

    /// [`Checker::gives_a_made_value`], of a function of no written return
    /// type, which is a view of what it returns.
    pub(super) fn returns_a_made_value(&mut self, declaration: Node) -> bool {
        declaration.is_some()
            && returns_as_written(self.ast, declaration)
            && self.gives_a_made_value(declaration)
    }

    /// Whether the value of the expression `callee` is surely the function
    /// `declaration`: written there; a name of its declaration, or of a
    /// `const`'s whose initializer it is; a member of an object literal that
    /// a `const` holds, or of a class whose instance, or subclass's, the
    /// receiver surely is, which the program writes no other value to.
    pub(super) fn is_surely(&mut self, callee: Node, declaration: Node) -> bool {
        let ast = self.ast;
        let callee = past_transparent(ast, callee);
        let mut names = self.written_names();
        names.follow_aliases();
        match callee.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => callee == declaration,
            SyntaxKind::Identifier => {
                // (A second name of the function too, `const again = make`.)
                let mut value = callee;
                for _ in 0..DEPTH {
                    match self.bound_value(value, &mut names) {
                        Some(bound) if bound.kind(ast) == SyntaxKind::Identifier => value = bound,
                        bound => return bound == Some(declaration),
                    }
                }
                false
            }
            SyntaxKind::PropertyAccessExpression => {
                let member = if declaration.kind(ast) == SyntaxKind::MethodDeclaration {
                    declaration
                } else {
                    let mut member = declaration.parent(ast);
                    while member.kind(ast) == SyntaxKind::ParenthesizedExpression {
                        member = member.parent(ast);
                    }
                    member
                };
                if !matches!(
                    member.kind(ast),
                    SyntaxKind::MethodDeclaration
                        | SyntaxKind::PropertyAssignment
                        | SyntaxKind::PropertyDeclaration
                ) {
                    return false;
                }
                let owner = member.parent(ast);
                let receiver = past_transparent(ast, callee.expression(ast));
                let Some(name) = member_name(ast, member) else {
                    return false;
                };
                let held = if owner.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                    (receiver.kind(ast) == SyntaxKind::Identifier
                        && self.bound_value(receiver, &mut names) == Some(owner)
                        && self.gives_member(owner, &name) == Some(member))
                    .then_some(Receiver::Itself)
                } else {
                    self.receiver_of_a_class(receiver, &mut names)
                };
                let Some(held) = held else {
                    return false;
                };
                let places = self.places();
                !places.any
                    && !places.written.contains(&name)
                    && !(held == Receiver::OrSubclass && places.overridden.contains(&name))
                    && !self.keys_a_function()
            }
            _ => false,
        }
    }

    /// Whether the value of the expression `callee` is surely the class that
    /// `class` declares, named by its own name or another's.
    pub(super) fn is_surely_the_class(&mut self, callee: Node, class: Node) -> bool {
        let callee = past_transparent(self.ast, callee);
        let mut names = self.written_names();
        names.follow_aliases();
        callee.kind(self.ast) == SyntaxKind::Identifier
            && self.bound_value(callee, &mut names) == Some(class)
    }

    /// Whether a subclass of the program has a member `name` of its own beside that of its base.
    pub(super) fn is_overridden(&mut self, name: &Name) -> bool {
        self.places().overridden.contains(name)
    }

    /// Whether the program may read the member `name` in brackets: it writes the
    /// text as a string, or a key whose type is of the name (``c[`ke${part}` as
    /// const]``).
    pub(super) fn is_quoted(&mut self, name: &Name) -> bool {
        self.places().quoted.contains(name) || self.names_of_keys().contains(name)
    }

    /// Whether the program has a key in brackets in a file that its check has not come to, whose type
    /// is not asked for before that.
    pub(super) fn has_keys_to_come(&mut self) -> bool {
        let places = self.places();
        (places.keys.iter()).any(|&key| self.is_in_a_file_to_come(key))
    }

    /// The names that the types of the program's keys in brackets are of, but
    /// those of literals.
    fn names_of_keys(&mut self) -> Rc<FxHashSet<Name>> {
        if let Some(names) = &self.strict_check.functions.key_names {
            return Rc::clone(names);
        }
        let mut names = FxHashSet::default();
        let mut met = FxHashSet::default();
        for &key in &self.places().keys {
            let mut pending = vec![self.type_of_value(key)];
            while let Some(t) = pending.pop() {
                if !met.insert(t) {
                    continue;
                }
                if self.is_type_usable_as_property_name(t) {
                    names.insert(self.get_property_name_from_type_as_name(t));
                } else if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
                    let constraint = self.get_base_constraint_of_type(t);
                    pending.extend(constraint.is_some().then_some(constraint));
                } else if self
                    .ty(t)
                    .flags
                    .intersects(TypeFlags::UNION_OR_INTERSECTION)
                {
                    pending.extend(self.ty(t).types().iter().copied());
                }
            }
        }
        let names = Rc::new(names);
        self.strict_check.functions.key_names = Some(Rc::clone(&names));
        names
    }

    /// Whether `receiver` surely is an instance of a class the program
    /// declares, or the class: `new C()`, a `const` it initializes, `C`;
    /// `this` and `super` in one, or in a subclass. A value typed by a class
    /// is always of the class or of a subclass (O-30); of the very class only
    /// where nothing else tells what `new` and `extends` give.
    fn receiver_of_a_class(
        &mut self,
        receiver: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Receiver> {
        let ast = self.ast;
        let mut value = receiver;
        if value.kind(ast) == SyntaxKind::Identifier {
            value = self.bound_value(value, names)?;
        }
        let class = match value.kind(ast) {
            SyntaxKind::ClassDeclaration if value != receiver => value,
            SyntaxKind::NewExpression => {
                let class = past_transparent(ast, value.expression(ast));
                if class.kind(ast) != SyntaxKind::Identifier {
                    return None;
                }
                self.bound_value(class, names)
                    .filter(|class| class.kind(ast) == SyntaxKind::ClassDeclaration)?
            }
            SyntaxKind::SuperKeyword => get_containing_class(ast, value),
            SyntaxKind::ThisKeyword => {
                let ty = self.type_of_value(value);
                return self
                    .ty(ty)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
                    .then_some(Receiver::OrSubclass);
            }
            _ => return None,
        };
        let itself = !self.places().constructs_another && self.names_its_bases(class, names);
        Some(if itself {
            Receiver::Itself
        } else {
            Receiver::OrSubclass
        })
    }

    /// Whether the class `class` surely extends the classes its type does:
    /// each heritage clause names a class's declaration, up to [`DEPTH`].
    fn names_its_bases(&mut self, class: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let mut class = class;
        for _ in 0..DEPTH {
            if class.is_nil() {
                return false;
            }
            let heritage = get_class_extends_heritage_element(ast, class);
            if heritage.is_nil() {
                return true;
            }
            let base = past_transparent(ast, heritage.expression(ast));
            if base.kind(ast) != SyntaxKind::Identifier {
                return false;
            }
            match self.bound_value(base, names) {
                Some(bound) if bound.kind(ast) == SyntaxKind::ClassDeclaration => class = bound,
                _ => return false,
            }
        }
        false
    }

    /// Whether each value of the type `ty` is a primitive.
    pub(super) fn is_all_primitive(&self, ty: TypeId) -> bool {
        let of = self.ty(ty);
        if of.flags.intersects(TypeFlags::UNION) {
            of.types_list()
                .iter()
                .all(|&member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
        } else {
            of.flags.intersects(TypeFlags::PRIMITIVE)
        }
    }
}
