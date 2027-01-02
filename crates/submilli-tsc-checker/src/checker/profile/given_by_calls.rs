//! What the calls of a program give, for the other names of an object (PRF-463, I-4046; D-2178):
//! a parameter has what each call of its function gives it, and the callback of
//! `each([c], (d) => { d.push((o = [])); })` what the type parameter of `each` says: an `X` that it
//! is called with is one of the `X[]` that `each` is given, for a generic function knows no other.
//! What such a function gives is told in the same way: the `X` of `id(c)` is `c`.
//!
//! [`super::second_names`] follows a value back through these. Of a function that is called by
//! names that are not told, those of its calls that are, are followed, and the answer is not all.
//!
//! What it does not own: what a function that is known returns ([`super::sure_functions`]), and
//! what an empty array that is given to a generic function is to its holder
//! ([`super::empty_calls`]).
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

use super::functions_called::{declaration_naming, parameters_given};
use super::joint_types::Part;
use super::map_values::may_be_accessed_within;
use super::shared_parts::{Way, rests};
use super::written_values::past_transparent;
use crate::prelude::*;

/// How deep in a type a type parameter is looked for, and in how many parts.
const DEPTH: usize = 4;
const PARTS: usize = 64;

/// The library's types that give each value of their type argument, as an array its elements.
const ITERATED: [&str; 8] = [
    "Iterable",
    "ArrayLike",
    "ConcatArray",
    "Set",
    "ReadonlySet",
    "Iterator",
    "IterableIterator",
    "Generator",
];

/// The library's function that gives a copy of all that its argument has.
const COPIES: &str = "structuredClone";

/// The calls of the program, by the function that each calls.
#[derive(Default)]
pub(super) struct Calls {
    /// The files whose calls are among them.
    files: FxHashSet<Node>,
    /// By file and function.
    of_functions: FxHashMap<(Node, Node), Vec<Node>>,
    /// By function: whether nothing calls it but by its name.
    by_name_alone: FxHashMap<Node, bool>,
}

/// A value, and the part of it that is followed.
pub(super) type PartOf = (Node, Way);

impl Checker<'_> {
    /// What the calls of its function give the part `way` of the parameter at `index` of
    /// `function`; and whether these are all.
    pub(super) fn given_by_its_calls(
        &mut self,
        (function, index): (Node, usize),
        way: &Way,
    ) -> (Vec<PartOf>, bool) {
        let ast = self.ast;
        let calls = self.calls_of(function);
        let mut is_all = self.is_called_by_its_name_alone(function);
        let mut found = Vec::new();
        for call in calls {
            if self.out_of_work() {
                return (found, false);
            }
            let arguments = call.arguments(ast).iter();
            let mut before = arguments.take(index.saturating_add(1));
            if before.any(|each| is_spread_element(ast, each)) {
                is_all = false;
            } else if let Some(argument) = call.arguments(ast).iter().nth(index) {
                if self.may_be_asked_for(argument) {
                    found.push((argument, way.clone()));
                } else {
                    is_all = false;
                }
            }
        }
        (found, is_all)
    }

    /// The calls of `function`, in the order of the program: of the files that the program's check has
    /// come to, those that TypeScript resolves to it; of a file to come, which no question may have
    /// checked before its turn, those that surely call it by a name of its own.
    fn calls_of(&mut self, function: Node) -> Vec<Node> {
        let all = Rc::clone(&self.member_targets().calls);
        let mut found = Vec::new();
        for (file, calls) in all.iter() {
            if self.out_of_work() {
                break;
            }
            if !self.is_a_checked_file(*file) {
                found.extend(self.calls_to_come(*file, function));
                continue;
            }
            if !self
                .strict_check
                .assigned_members
                .calls
                .files
                .contains(file)
            {
                self.find_calls(*file, calls);
            }
            let known = &self.strict_check.assigned_members.calls.of_functions;
            found.extend(known.get(&(*file, function)).into_iter().flatten());
        }
        found
    }

    /// Keeps the function that each of `calls`, of the file `file`, calls.
    fn find_calls(&mut self, file: Node, calls: &[Node]) {
        for &call in calls {
            if self.out_of_work() {
                return;
            }
            let Some(signature) = self.signature_called(call) else {
                continue;
            };
            let function = self.declared_as(signature);
            if function.is_some() {
                let known = &mut self.strict_check.assigned_members.calls.of_functions;
                known.entry((file, function)).or_default().push(call);
            }
        }
        let known = &mut self.strict_check.assigned_members.calls.files;
        known.insert(file);
    }

    /// The calls in `file`, which the program's check has not come to, of the name that the file
    /// imports `function` as; of one of `file`, or that a script declares for each file, of its own.
    fn calls_to_come(&mut self, file: Node, function: Node) -> Vec<Node> {
        let ast = self.ast;
        let Some(declaration) = declaration_naming(ast, function) else {
            let mut value = function;
            while past_transparent(ast, value.parent(ast)) == function {
                value = value.parent(ast);
            }
            let call = value.parent(ast);
            let is_called_there = call.is_some()
                && call.kind(ast) == SyntaxKind::CallExpression
                && call.expression(ast) == value
                && get_source_file_of_node(ast, call) == file;
            return is_called_there.then_some(call).into_iter().collect();
        };
        let name = declaration.name(ast).text_name(ast);
        let scope = get_enclosing_block_scope_container(ast, declaration);
        if scope.is_nil() {
            return Vec::new();
        }
        let of_a_file = get_source_file_of_node(ast, scope);
        let mut names: FxHashSet<Name> = FxHashSet::default();
        if of_a_file == file || scope == of_a_file && !is_external_module(ast, scope) {
            names.insert(name.clone());
        }
        for used in self.named_within(file, &name) {
            let specifier = used.parent(ast);
            if specifier.kind(ast) == SyntaxKind::ImportSpecifier {
                names.insert(specifier.name(ast).text_name(ast));
            }
        }
        let mut names: Vec<Name> = names.into_iter().collect();
        names.sort_by(|one, other| ast.names.text(one).cmp(ast.names.text(other)));
        let mut found = Vec::new();
        for name in names {
            for used in self.named_within(file, &name) {
                let call = used.parent(ast);
                if call.kind(ast) == SyntaxKind::CallExpression
                    && call.expression(ast) == used
                    && self.is_surely(used, function)
                {
                    found.push(call);
                }
            }
        }
        found
    }

    /// Whether what `value` is may be asked for now: where the program's check has not come to its
    /// file, no more than names, accesses of these by a name or a literal, and literals may be, each
    /// name of what has a written type or is a constant of no more than that. The check of any other,
    /// before its turn, types what is around it in another order than TypeScript's.
    pub(super) fn may_be_asked_for(&mut self, value: Node) -> bool {
        if !self.is_in_a_file_to_come(value) {
            return true;
        }
        let ast = self.ast;
        let mut pending = vec![value];
        let mut met: FxHashSet<Node> = FxHashSet::default();
        while let Some(value) = pending.pop() {
            if !met.insert(value) {
                continue;
            }
            if met.len() > PARTS {
                return false;
            }
            match value.kind(ast) {
                SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword => {}
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::PropertyAccessExpression => pending.push(value.expression(ast)),
                SyntaxKind::ElementAccessExpression => {
                    pending.extend([value.expression(ast), value.argument_expression(ast)]);
                }
                SyntaxKind::ArrayLiteralExpression => pending.extend(value.elements(ast).iter()),
                SyntaxKind::ObjectLiteralExpression => {
                    for member in value.properties(ast).iter() {
                        pending.push(match member.kind(ast) {
                            SyntaxKind::PropertyAssignment
                                if member.name(ast).kind(ast)
                                    != SyntaxKind::ComputedPropertyName =>
                            {
                                member.initializer(ast)
                            }
                            SyntaxKind::ShorthandPropertyAssignment => member.name(ast),
                            _ => return false,
                        });
                    }
                }
                SyntaxKind::BinaryExpression
                    if value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
                {
                    pending.extend([value.left(ast), value.right(ast)]);
                }
                SyntaxKind::CallExpression => {
                    let Some(receiver) = may_be_accessed_within(ast, value) else {
                        return false;
                    };
                    pending.push(receiver);
                    pending.extend(value.arguments(ast).iter());
                }
                SyntaxKind::Identifier => match self.told_by_a_name(value) {
                    Some(value) => pending.extend(value),
                    None => return false,
                },
                _ => return false,
            }
        }
        true
    }

    /// Of what `name` names in a file to come, the value that types it, and none where the program
    /// writes its type; none at all where neither is told.
    fn told_by_a_name(&mut self, name: Node) -> Option<Option<Node>> {
        let ast = self.ast;
        let mut names = self.written_names();
        names.follow_aliases();
        let variable = self.sure_value(name, &mut names)?;
        let declaration = self.sym(variable).value_declaration;
        if declaration.is_nil() {
            return None;
        }
        // (That of a checked file is known.)
        if !self.is_in_a_file_to_come(declaration) {
            return Some(None);
        }
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                if declaration.type_(ast).is_some() =>
            {
                Some(None)
            }
            SyntaxKind::VariableDeclaration
                if declaration.name(ast).kind(ast) == SyntaxKind::Identifier
                    && declaration.initializer(ast).is_some() =>
            {
                Some(Some(declaration.initializer(ast)))
            }
            _ => None,
        }
    }

    /// See [`Checker::find_whether_called_by_its_name_alone`], found once for each function.
    fn is_called_by_its_name_alone(&mut self, function: Node) -> bool {
        let known = &self.strict_check.assigned_members.calls.by_name_alone;
        if let Some(&known) = known.get(&function) {
            return known;
        }
        let found = self.find_whether_called_by_its_name_alone(function);
        let known = &mut self.strict_check.assigned_members.calls.by_name_alone;
        known.insert(function, found);
        found
    }

    /// Whether the program names `function` in calls of it alone, so that nothing else calls it.
    fn find_whether_called_by_its_name_alone(&mut self, function: Node) -> bool {
        let ast = self.ast;
        let Some(declaration) = declaration_naming(ast, function) else {
            return false;
        };
        let name = declaration.name(ast);
        let is_its_own_name =
            function.kind(ast) == SyntaxKind::FunctionExpression && function.name(ast).is_some();
        let is_constant = declaration == function || is_var_const(ast, declaration);
        let scope = get_enclosing_block_scope_container(ast, declaration);
        // (The host calls `main`, and what a script or a module declares for others is theirs.)
        // (One of a written type is called as that says.)
        let is_of_its_own_type = declaration == function || declaration.type_(ast).is_nil();
        if is_its_own_name
            || !is_constant
            || !is_of_its_own_type
            || scope.is_nil()
            || scope.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, scope)
            || get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT)
            || name.text(ast) == "main"
        {
            return false;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        if self.sym(symbol).declarations.len() != 1 {
            return false;
        }
        for used in self.named_within(scope, &name.text_name(ast)) {
            if self.out_of_work() {
                return false;
            }
            if used == name
                || is_expression_node(ast, used) && self.get_resolved_symbol(used) != symbol
            {
                continue;
            }
            let call = used.parent(ast);
            let is_a_call =
                call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == used;
            if !is_a_call {
                return false;
            }
        }
        true
    }

    /// What `call`, of a generic function, is given that the part `way` of the parameter at `index`
    /// of its argument `callback` is, by the type parameters of that function.
    pub(super) fn inferred_for_a_callback(
        &mut self,
        (call, callback): (Node, Node),
        index: usize,
        way: &Way,
    ) -> Option<Vec<PartOf>> {
        let arguments = call.arguments(self.ast).iter();
        let at = arguments.take_while(|&each| each != callback).count();
        let generic = self.generic_called(call)?;
        let (at, index) = (i32::try_from(at).ok()?, i32::try_from(index).ok()?);
        let taken = self.try_get_type_at_position(generic, at);
        if taken.is_nil() {
            return None;
        }
        let taken = self.get_non_nullable_type(taken);
        let called = self.get_single_call_signature(taken);
        if called.is_nil() {
            return None;
        }
        let given = self.try_get_type_at_position(called, index);
        Some(self.given_by_its_type((call, generic), (given, callback), way))
    }

    /// What `call`, of a generic function, is given that the part `way` of its result is, by the
    /// type parameters of that function.
    pub(super) fn inferred_for_a_result(&mut self, call: Node, way: &Way) -> Option<Vec<PartOf>> {
        let ast = self.ast;
        let signature = self.signature_called(call)?;
        let generic = self.generic_called(call)?;
        let callee = skip_parentheses(ast, call.expression(ast));
        let is_a_copy = callee.kind(ast) == SyntaxKind::Identifier
            && callee.text(ast) == COPIES
            && self.is_prelude_declaration(self.sig(generic).declaration);
        if is_a_copy {
            return None;
        }
        let given = self.get_return_type_of_signature(generic);
        let mut found = self.given_by_its_type((call, generic), (given, Node::NIL), way);
        // (A member of a source is written to the target of `Object.assign`: what is assigned to
        // that one's later is not the source's.)
        if way.len() <= 1 && self.is_object_assign(signature) {
            let target = call.arguments(ast).iter().next();
            found.retain(|&(argument, _)| Some(argument) == target);
        }
        Some(found)
    }

    /// The generic function that `call` calls an instance of.
    fn generic_called(&mut self, call: Node) -> Option<SignatureId> {
        // (A call in a file to come is not asked for before the file is checked.)
        if self.is_in_a_file_to_come(call) {
            return None;
        }
        let signature = self.signature_called(call)?;
        let generic = self.sig(signature).target;
        (generic.is_some() && !self.sig(generic).type_parameters.is_empty()).then_some(generic)
    }

    /// The parts of the arguments of `call`, but of `but`, which the part `way` of a value of the
    /// type `given` may be: those where the function `generic` has a value of the same type
    /// parameter.
    fn given_by_its_type(
        &mut self,
        (call, generic): (Node, SignatureId),
        (given, but): (TypeId, Node),
        way: &Way,
    ) -> Vec<PartOf> {
        let ast = self.ast;
        let mut found = Vec::new();
        if given.is_nil() {
            return found;
        }
        for parameter in self.sig(generic).type_parameters.clone() {
            for from in self.ways_to(given, parameter) {
                let Some((left, [])) = rests(way, &from) else {
                    continue;
                };
                for (index, argument) in call.arguments(ast).iter().enumerate() {
                    if self.out_of_work() {
                        return found;
                    }
                    let Ok(position) = i32::try_from(index) else {
                        break;
                    };
                    // (No position tells an argument past a spread.)
                    if is_spread_element(ast, argument) {
                        break;
                    }
                    if argument == but {
                        continue;
                    }
                    let taken = self.try_get_type_at_position(generic, position);
                    if taken.is_nil() {
                        continue;
                    }
                    for to in self.ways_to(taken, parameter) {
                        found.push((
                            argument,
                            to.into_iter().chain(left.iter().cloned()).collect(),
                        ));
                    }
                }
            }
        }
        found
    }

    /// The ways to the parts of a value of the type `ty` that are of the type `parameter`.
    fn ways_to(&mut self, ty: TypeId, parameter: TypeId) -> Vec<Way> {
        let mut found = Vec::new();
        let mut pending = vec![(ty, Way::new())];
        let mut left = PARTS;
        while let Some((ty, way)) = pending.pop() {
            if self.out_of_work() {
                break;
            }
            let Some(rest) = left.checked_sub(1) else {
                break;
            };
            left = rest;
            if ty == parameter {
                found.push(way);
                continue;
            }
            let flags = self.ty(ty).flags;
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                let list = self.ty(ty).types_list();
                pending.extend(list.iter().map(|&member| (member, way.clone())));
                continue;
            }
            if way.len() >= DEPTH
                || !flags.intersects(TypeFlags::OBJECT)
                || !self.could_contain_type_variables(ty)
            {
                continue;
            }
            let within = |part: Option<Part>| way.iter().cloned().chain([part]).collect::<Way>();
            if let Some(value) = self.value_of_a_map(ty) {
                pending.push((value, within(Some(Part::Value(None)))));
            } else if self.is_tuple_type(ty) {
                for (position, element) in self.get_type_arguments(ty).iter().copied().enumerate() {
                    pending.push((element, within(Some(self.element_at(position)))));
                }
            } else if self.is_array_type(ty) || self.is_iterated(ty) {
                let element = self.get_type_arguments(ty).first().copied();
                pending.extend(element.map(|element| (element, within(Some(Part::Element)))));
            } else if !self.is_prelude_type(ty) {
                for property in self.get_properties_of_type(ty).to_vec() {
                    let member = Part::Member(self.sym(property).name.clone());
                    pending.push((self.get_type_of_symbol(property), within(Some(member))));
                }
                let infos = self.get_index_infos_of_type(ty).to_vec();
                let unlisted = infos
                    .into_iter()
                    .map(|info| self.index_info(info).value_type);
                pending.extend(unlisted.map(|unlisted| (unlisted, within(None))));
            }
        }
        found
    }

    /// Whether `ty` is one of [`ITERATED`].
    fn is_iterated(&mut self, ty: TypeId) -> bool {
        if !(self.ty(ty).object_flags).intersects(ObjectFlags::REFERENCE)
            || !self.is_prelude_type(ty)
        {
            return false;
        }
        let symbol = self.ty(ty).symbol;
        let name = self.sym(symbol).name.clone();
        ITERATED.contains(&self.ast.names.text(&name))
    }
}

/// The position of `parameter` among those that an argument of a call of `function` is given to.
pub(super) fn position_of(ast: &Ast, function: Node, parameter: Node) -> Option<usize> {
    let parameters = parameters_given(ast, function);
    parameters.iter().position(|&each| each == parameter)
}
