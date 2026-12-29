//! The types an operator builds of its parts, for the alias-root walk
//! (`alias_roots`, I-526): which parts reach the result, so that a part
//! of its own the result keeps is refused for itself beside the alias,
//! and one it drops is not.
//!
//! - **A conditional type** is one of its branches; its check and extends
//!   types decide which. A part of the check type that an `infer` of the
//!   extends type takes reaches a branch too (`{ a: S; b: symbol } extends
//!   infer X ? X : never`): the extends type is matched against the check
//!   type where both write the same form (a function type's parameters
//!   and result, a tuple's elements, an array's element, a type literal's
//!   members, a reference's type arguments), and taken whole elsewhere. A
//!   branch that is a written `any` is a part of its own only where the
//!   type built holds `any` (D-618's written `any`).
//! - **An application of a generic alias** is its body instantiated by
//!   its arguments: an argument reaches it where its type parameter is
//!   written in the body out of a conditional's check and extends types
//!   (through an application of another alias, where that alias's own
//!   parameter does), or where an `infer` of a conditional body takes a
//!   part of it; a missing argument's default likewise; a type literal
//!   argument that the instance maps member by member (`Partial`, `Pick`,
//!   `Omit`: each instance's property declared by the argument's member)
//!   reaches it by the members kept alone. The body's parts of their own
//!   (`symbol` of a `type W<T> = { a: T; b: symbol }`) reach it as well;
//!   an intrinsic body (`Uppercase`) is its arguments'.
//! - **An intersection** is of its members' members. (A shape of no
//!   lowering whatever its members are is I-548's, INT-113's.)
//! - **An indexed access** of a literal key into a type literal or an
//!   interface of the script is the member's type; any other operator
//!   (`keyof`, a mapped type, a template literal, an indexed access) of
//!   all its parts.
//!
//! INT-111 (I-535): an application whose body forwards to another alias
//! (`type F<T> = H<T>`) is that alias's application; a body of `T[K]` of
//! literal keys is of the members they name; a conditional whose check
//! is decided by an argument of nothing of the script is of the branch
//! taken; an `infer` reaches by the check's parts it matches and the true
//! branch names; an intrinsic string mapping of no string is refused for
//! itself. A conditional decided by the alias is of both branches and of
//! the parts that decide it, an `any` branch of its own (I-536).
//!
//! INT-114 (I-549): the forms of a check and an extends type may decide the
//! branch whatever the alias is fixed to (a bare `infer`, a tuple of as
//! many, `ReturnType`'s function type; an object beside a primitive, a type
//! without a property the other requires); a type variable's instance, a
//! `never` distributed over, a nested conditional that drops its `infer`s
//! and an index into a tuple or at a parameter's key are read as the
//! checker resolves them. An `any` a declaration of the script writes is
//! reported there, and no part of a use's own.
//!
//! Each alias's reaching parameters are found once per lowering; every
//! node, member and property read is charged to the walks' budget, and
//! past it (or past [`MAX_ALIAS_DEPTH`] applications nested in bodies)
//! every argument reaches (fail-safe: no root hidden).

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

use super::alias_roots::{Parts, Written};
use super::alias_values::literal_name;
use super::script::{Lowerer, present};
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId};

/// How deep the search of an alias's reaching parameters goes through the
/// applications of other aliases in its body.
const MAX_ALIAS_DEPTH: u32 = 64;

/// What the walk finds of the script's aliases once per lowering.
#[derive(Debug, Default)]
pub(super) struct OperatorIndex {
    /// Of each generic alias's declaration (and whether its top
    /// conditional's check is matched by the caller), how each type
    /// parameter reaches its body's result.
    reaching: FxHashMap<(Node, bool), Reach>,
    /// The aliases whose reaching parameters are being found (a cycle).
    finding: rustc_hash::FxHashSet<Node>,
    /// The capped answers of the current top-level search, read by it
    /// alone (so a chain past the depth is walked once per search).
    capped: FxHashMap<(Node, bool), Reach>,
    /// Of each type literal or interface an indexed access reads, its
    /// members by name.
    keyed: FxHashMap<Node, std::rc::Rc<FxHashMap<String, Keyed>>>,
    /// Of each conditional type nested in a true branch, whether an
    /// `infer` of its own that its result is made of may take a part of
    /// its check type ([`Lowerer::infers_used`]).
    takes: FxHashMap<Node, bool>,
    /// Those the current top-level question found to have one only by the
    /// cap on its depth, and whether the answer being found rests on one.
    capped_takes: FxHashSet<Node>,
    is_takes_capped: bool,
    /// Of each alias (by its first type parameter) and type node of its
    /// body, the indexes of the type parameters the node names.
    named: FxHashMap<(Node, Node), Vec<usize>>,
    /// Of each object type a mapped type of an application is, its
    /// members that may be a part of it ([`Lowerer::members_kept`]).
    kept: FxHashMap<TypeId, std::rc::Rc<Option<Vec<Node>>>>,
}

/// The parts of one tuple type or signature that are at the keys an
/// indexed access reads ([`Lowerer::may_be_member_at`]), found once for
/// the parts of the same one in a row.
#[derive(Default)]
struct Places {
    holder: Option<Node>,
    /// `None` where each may be.
    at: Option<Vec<Node>>,
}

/// Whether the type node `node` is by its form of no part refused for
/// itself: a primitive type's keyword but `symbol`, or a literal type.
fn is_of_no_own_part(ast: &crate::prelude::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::LiteralType
    )
}

impl Lowerer<'_, '_> {
    /// The parts of the application `node` of the generic alias `symbol`
    /// to `arguments`.
    pub(super) fn application_parts(
        &mut self,
        node: Node,
        symbol: SymbolId,
        arguments: Vec<Node>,
    ) -> Parts {
        self.applied_at(node, symbol, arguments, 0)
    }

    /// [`Self::application_parts`] through `depth` aliases whose bodies
    /// apply the next to their parameters.
    fn applied_at(
        &mut self,
        node: Node,
        symbol: SymbolId,
        arguments: Vec<Node>,
        depth: u32,
    ) -> Parts {
        let ast = self.ast;
        let Some(declaration) = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
        else {
            return Parts::Built(arguments);
        };
        let body = skip_parenthesized_types(ast, declaration.type_(ast));
        let intrinsic = body.kind(ast) == SyntaxKind::IntrinsicKeyword;
        let parameters: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        // (A string mapping of an operand the lowering writes none of,
        // `Uppercase<T & string>`: no lowering whatever its parts are.)
        // (One of a type parameter of a body the use is out of is what the
        // use's instance makes of its argument: of its arguments.)
        if intrinsic && self.is_unlowered_string_mapping(node) {
            let mapped = self.checker.get_type_from_type_node(node);
            return if self.checker.could_contain_type_variables(mapped)
                && !self.is_written_in_scope(node)
            {
                Parts::Built(arguments)
            } else {
                Parts::Refused
            };
        }
        // (A body that applies another alias to the parameters, `type F<T>
        // = H<T>`: that application, of these arguments, I-535.)
        if !intrinsic
            && depth < MAX_ALIAS_DEPTH
            && let Some((inner, substituted)) = self.forwarded(&parameters, body, &arguments)
        {
            match self.applied_at(node, inner, substituted, depth.saturating_add(1)) {
                Parts::Applied {
                    arguments: mut written,
                    mut reaching,
                    deciding,
                    functions_decide,
                    body,
                    opened,
                } => {
                    let mut all = arguments;
                    // (An `any` the script's body writes is reported there: no
                    // part of the use's own.)
                    if self.is_script_symbol(symbol) {
                        let of_use = |part: &Node| {
                            part.kind(ast) != SyntaxKind::AnyKeyword || all.contains(part)
                        };
                        written.retain(of_use);
                        reaching.retain(of_use);
                    }
                    for each in written {
                        if !all.contains(&each) {
                            all.push(each);
                        }
                    }
                    return Parts::Applied {
                        arguments: all,
                        reaching,
                        deciding,
                        functions_decide,
                        body,
                        opened,
                    };
                }
                Parts::Refused => return Parts::Refused,
                _ => {}
            }
        }
        // (`type F<T, K extends keyof T> = T[K]` of literal keys: the
        // members they name, I-535.)
        if let Some(reaching) = self.indexed_body_members(&parameters, body, &arguments) {
            return Parts::Applied {
                arguments,
                reaching,
                deciding: Vec::new(),
                functions_decide: false,
                body: Vec::new(),
                opened: Vec::new(),
            };
        }
        // (A conditional body whose check type is a parameter its argument,
        // written of nothing of the script, decides: the branch the checker
        // takes, I-535.)
        let decided = self.decided_branch(&parameters, body, &arguments);
        // (Of a check type of `never`, `never`: of none of its parts.)
        if decided == Some(DecidedBranch::Neither) {
            return Parts::Applied {
                arguments,
                reaching: Vec::new(),
                deciding: Vec::new(),
                functions_decide: false,
                body: Vec::new(),
                opened: Vec::new(),
            };
        }
        let decided = decided.and_then(DecidedBranch::taken);
        let reach = match decided {
            Some(branch) => self.branch_reach(declaration, branch),
            None if intrinsic => Reach::default(),
            None => self.reaching_parameters(declaration, 0, true),
        };
        let mut reaching = Vec::new();
        let mut opened = Vec::new();
        // (A missing argument's default reaches as its parameter does, and
        // so do the parameters it names, `U = T`.)
        let mut through_defaults = vec![false; parameters.len()];
        for (index, parameter) in parameters.iter().enumerate().skip(arguments.len()) {
            let default = parameter.default_type(ast);
            // (An `any` the script's alias writes is reported there.)
            let reported = default.is_some()
                && default.kind(ast) == SyntaxKind::AnyKeyword
                && self.is_script_symbol(symbol);
            if default.is_some() && !reported && reach.reaches(index) {
                reaching.push(default);
                for named in self.alias_parameters_named(&parameters, default) {
                    if let Some(flag) = through_defaults.get_mut(named) {
                        *flag = true;
                    }
                }
            }
        }
        for (index, argument) in arguments.iter().enumerate() {
            let defaulted = through_defaults.get(index).copied().unwrap_or(false);
            if !defaulted
                && decided.is_none()
                && reach.reaches(index)
                && reach.is_whole(index)
                && body.kind(ast) == SyntaxKind::ConditionalType
            {
                reaching.extend(self.kept_union_members(
                    &parameters,
                    body,
                    &arguments,
                    index,
                    *argument,
                ));
            } else if defaulted || (reach.reaches(index) && reach.is_whole(index)) {
                reaching.push(*argument);
            } else if reach.reaches(index) {
                let kept = self.kept_members(node, *argument);
                if kept == [*argument] {
                    opened.push(*argument);
                }
                reaching.extend(kept);
            }
        }
        let mut deciding = Vec::new();
        let mut functions_decide = false;
        if body.kind(ast) == SyntaxKind::ConditionalType {
            // (A function type an argument writes decides the branch where
            // no `infer` takes its parts whatever they are, I-549.)
            functions_decide = !self.holds_infer(body.extends_type(ast));
            // (A conditional body whose check type is a parameter: what its
            // extends type's `infer`s take of the argument, where the true
            // branch may be the instance.)
            let check = skip_parenthesized_types(ast, body.check_type(ast));
            if decided.is_none_or(|branch| branch == body.true_type(ast))
                && let Some(index) = self.parameter_index(&parameters, check)
                && let Some(argument) = arguments.get(index)
            {
                let used = self.infers_used(body, true, 0);
                self.infer_matched(body.extends_type(ast), *argument, &used, &mut reaching);
            }
            // (Where no branch is decided, the arguments of the parameters
            // its check and extends types name decide which it is, I-536.)
            if decided.is_none() {
                for written in [body.check_type(ast), body.extends_type(ast)] {
                    for index in self.alias_parameters_named(&parameters, written) {
                        if let Some(argument) = arguments.get(index)
                            && !deciding.contains(argument)
                        {
                            deciding.push(*argument);
                        }
                    }
                }
            }
        }
        let root = decided.unwrap_or(body);
        Parts::Applied {
            arguments,
            reaching,
            deciding,
            functions_decide,
            body: if intrinsic || root.is_nil() {
                Vec::new()
            } else {
                self.body_parts(root)
            },
            opened,
        }
    }

    /// The alias body `body` an application is of, and the branches of a
    /// conditional one that nothing decides, but a written `any`
    /// ([`Self::conditional_parts`]).
    fn body_parts(&mut self, body: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut parts = vec![body];
        let conditional = skip_parenthesized_types(ast, body);
        if conditional.kind(ast) == SyntaxKind::ConditionalType
            && self.decided_branch_of(conditional).is_none()
        {
            let branches = [conditional.true_type(ast), conditional.false_type(ast)];
            parts.extend(branches.into_iter().filter(|branch| {
                skip_parenthesized_types(ast, *branch).kind(ast) != SyntaxKind::AnyKeyword
            }));
        }
        parts
    }

    /// Where the alias body `body` applies another generic alias to the
    /// type parameters `parameters` (each argument a parameter alone, or
    /// written of none), that alias and its arguments with `arguments` put
    /// for the parameters; `None` otherwise, or where a parameter so passed
    /// is given no argument.
    fn forwarded(
        &mut self,
        parameters: &[Node],
        body: Node,
        arguments: &[Node],
    ) -> Option<(SymbolId, Vec<Node>)> {
        let ast = self.ast;
        if body.kind(ast) != SyntaxKind::TypeReference || body.type_arguments(ast).len() == 0 {
            return None;
        }
        let symbol = self.symbol_at(body.type_name(ast));
        self.applied_alias(symbol)?;
        let mut substituted = Vec::new();
        for argument in body.type_arguments(ast).iter() {
            self.charge_alias_walk(1);
            if let Some(index) =
                self.parameter_index(parameters, skip_parenthesized_types(ast, argument))
            {
                substituted.push(*arguments.get(index)?);
            } else if self.alias_parameters_named(parameters, argument).is_empty() {
                substituted.push(argument);
            } else {
                return None;
            }
        }
        Some((symbol, substituted))
    }

    /// Of the alias body `body` that is an indexed access of literal keys
    /// (`T[K]`, `T["a"]`, `{ a: S }[K]`), the members they name, and the
    /// key's type: its object and its index each a parameter alone (its
    /// argument, or its default) or written of none, the object writing
    /// each member the keys name ([`Self::member_at`]).
    fn indexed_body_members(
        &mut self,
        parameters: &[Node],
        body: Node,
        arguments: &[Node],
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        if body.kind(ast) != SyntaxKind::IndexedAccessType {
            return None;
        }
        let object = self.instantiated(parameters, body.object_type(ast), arguments)?;
        let key = self.instantiated(parameters, body.index_type(ast), arguments)?;
        let mut members = Vec::new();
        for name in self.literal_keys(key)? {
            members.push(self.member_at(object, &name)?);
        }
        members.push(key);
        Some(members)
    }

    /// The type node `written` of an alias body as `arguments` instantiate
    /// it: a parameter's argument, or its default where it has none; itself
    /// where it names no parameter; else `None`.
    fn instantiated(
        &mut self,
        parameters: &[Node],
        written: Node,
        arguments: &[Node],
    ) -> Option<Node> {
        let ast = self.ast;
        let written = skip_parenthesized_types(ast, written);
        if let Some(index) = self.parameter_index(parameters, written) {
            return arguments.get(index).copied().or_else(|| {
                let parameter = parameters.get(index)?;
                present(parameter.default_type(ast))
            });
        }
        self.alias_parameters_named(parameters, written)
            .is_empty()
            .then_some(written)
    }

    /// The type node of the member the type node `object` writes at the
    /// literal key `key`: of a type literal or an interface of the script,
    /// the member it declares once there; of a tuple type, its element at
    /// that index before any rest. `None` where it writes none.
    fn member_at(&mut self, object: Node, key: &str) -> Option<Node> {
        let ast = self.ast;
        let written = skip_parenthesized_types(ast, object);
        if written.kind(ast) == SyntaxKind::TupleType {
            return self.tuple_element_at(written, key);
        }
        let holder = self.keyed_holder(written)?;
        match self.keyed_of(holder).get(key) {
            Some(Keyed::Written(member)) => Some(*member),
            _ => None,
        }
    }

    /// The element of the tuple type node `tuple` at the literal key `key`,
    /// before any rest element, each element read charged.
    fn tuple_element_at(&mut self, tuple: Node, key: &str) -> Option<Node> {
        let ast = self.ast;
        let index = key.parse::<usize>().ok()?;
        let elements = tuple.elements(ast);
        self.charge_alias_walk(elements.len());
        let before: Vec<Node> = elements.iter().take(index.saturating_add(1)).collect();
        if before.iter().any(|element| is_rest_element(ast, *element)) {
            return None;
        }
        before.get(index).copied()
    }

    /// The literal keys the type node `node` writes: a string or numeric
    /// literal type, a union of them, the `keyof` of a type literal of
    /// written names, or an intersection of one of these with another
    /// `keyof` (`"a" & keyof T`, those it keeps); `None` otherwise.
    fn literal_keys(&mut self, node: Node) -> Option<Vec<String>> {
        let ast = self.ast;
        let mut keys = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            self.charge_alias_walk(1);
            let at = skip_parenthesized_types(ast, at);
            match at.kind(ast) {
                SyntaxKind::UnionType => pending.extend(at.types(ast).nodes(ast).iter()),
                SyntaxKind::IntersectionType => {
                    let members: Vec<Node> = at.types(ast).nodes(ast).iter().collect();
                    let (operators, literals): (Vec<Node>, Vec<Node>) =
                        members.into_iter().partition(|member| {
                            skip_parenthesized_types(ast, *member).kind(ast)
                                == SyntaxKind::TypeOperator
                        });
                    let [literal] = literals.as_slice() else {
                        return None;
                    };
                    if operators.is_empty() {
                        return None;
                    }
                    pending.push(*literal);
                }
                SyntaxKind::TypeOperator
                    if at.operator(ast) == SyntaxKind::KeyOfKeyword
                        && self.is_literal_of_written_names(at.type_(ast)) =>
                {
                    let literal = skip_parenthesized_types(ast, at.type_(ast));
                    for member in literal.members(ast).iter() {
                        keys.push(literal_name(ast, member.name(ast))?);
                    }
                }
                _ => keys.push(literal_key(ast, at)?),
            }
        }
        Some(keys)
    }

    /// Of the conditional alias body `body` whose check type is a
    /// parameter alone, the branch the checker takes for its argument
    /// among `arguments` ([`Self::branch_of`]), its extends type written of
    /// no parameter or a parameter's argument: distributed over a union, the
    /// branch every member takes, and none at all over `never`. `None`
    /// otherwise.
    fn decided_branch(
        &mut self,
        parameters: &[Node],
        body: Node,
        arguments: &[Node],
    ) -> Option<DecidedBranch> {
        let ast = self.ast;
        if body.kind(ast) != SyntaxKind::ConditionalType {
            return None;
        }
        let check = skip_parenthesized_types(ast, body.check_type(ast));
        let argument = *arguments.get(self.parameter_index(parameters, check)?)?;
        let extends = self.instantiated(parameters, body.extends_type(ast), arguments)?;
        self.branch_between(body, argument, extends, true)
    }

    /// The parts of `argument`, the check type of the conditional alias body
    /// `body` distributed over its members, that reach the instance: not a
    /// member decided to take a branch that names the parameter at `index`
    /// nowhere (`Exclude<symbol | S, symbol>` keeps `S` alone).
    fn kept_union_members(
        &mut self,
        parameters: &[Node],
        body: Node,
        arguments: &[Node],
        index: usize,
        argument: Node,
    ) -> Vec<Node> {
        let ast = self.ast;
        let written = skip_parenthesized_types(ast, argument);
        let check = skip_parenthesized_types(ast, body.check_type(ast));
        if written.kind(ast) != SyntaxKind::UnionType
            || self.parameter_index(parameters, check) != Some(index)
        {
            return vec![argument];
        }
        let Some(extends) = self.instantiated(parameters, body.extends_type(ast), arguments) else {
            return vec![argument];
        };
        let members = self.union_nodes_of(written);
        let mut kept = Vec::new();
        for member in members {
            let member = skip_parenthesized_types(ast, member);
            // (One that is no part refused for itself, and any past the
            // walks' budget, is kept, with no question of its branch.)
            if self.is_alias_walk_spent()
                || is_of_no_own_part(ast, member)
                || self.refused_alias_named(member).is_some()
            {
                kept.push(member);
                continue;
            }
            let branch = self.branch_between(body, member, extends, true);
            let dropped = match branch {
                Some(DecidedBranch::Taken(branch)) => !self
                    .alias_parameters_named(parameters, branch)
                    .contains(&index),
                Some(DecidedBranch::Neither) => true,
                None => false,
            };
            if !dropped {
                kept.push(member);
            }
        }
        kept
    }

    /// The members the type node `node` writes: of a union, each of its
    /// own and of a union written in it; else `node`. Each charged.
    fn union_nodes_of(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut members = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            self.charge_alias_walk(1);
            let written = skip_parenthesized_types(ast, at);
            if written.kind(ast) == SyntaxKind::UnionType {
                let parts: Vec<Node> = written.types(ast).nodes(ast).iter().collect();
                pending.extend(parts.into_iter().rev());
            } else {
                members.push(at);
            }
        }
        members
    }

    /// Whether the type node `checked`, no union, is of the type `extends`
    /// writes, a refused alias (or a declaration refused through one) or a
    /// union: such a one of no type arguments is of itself, whatever the
    /// alias is fixed to, and `symbol`, refused for itself, is of `symbol`
    /// and of no type an alias is fixed to. `None` where this does not tell.
    fn is_of_alias(&mut self, checked: Node, extends: Node) -> Option<bool> {
        let ast = self.ast;
        let checked = skip_parenthesized_types(ast, checked);
        let symbol = checked.kind(ast) == SyntaxKind::SymbolKeyword;
        let alias = self.refused_alias_named(checked);
        if !symbol && alias.is_none() {
            return None;
        }
        let mut of_alias = false;
        let mut of_another = false;
        for member in self.union_nodes_of(extends) {
            let member = skip_parenthesized_types(ast, member);
            let same = if symbol {
                member.kind(ast) == SyntaxKind::SymbolKeyword
            } else {
                self.refused_alias_named(member) == alias
            };
            if same {
                return Some(true);
            }
            if self.refused_alias_named(member).is_some() {
                of_alias = true;
            } else {
                of_another = of_another
                    || !matches!(
                        member.kind(ast),
                        SyntaxKind::StringKeyword
                            | SyntaxKind::NumberKeyword
                            | SyntaxKind::BooleanKeyword
                            | SyntaxKind::LiteralType
                    );
            }
        }
        (symbol && of_alias && !of_another).then_some(false)
    }

    /// The refused alias of the script, or the declaration refused through
    /// one, that the type node `node` is a reference to, of no type
    /// arguments.
    fn refused_alias_named(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        (node.kind(ast) == SyntaxKind::TypeReference
            && node.type_arguments(ast).is_empty()
            && self.is_refused_alias_reference(node))
        .then(|| self.symbol_at(node.type_name(ast)))
    }

    /// The branch of the conditional type `conditional` the checker takes
    /// for the check type `checked`, where neither it nor the extends type
    /// is written of anything of the script (a refused alias, a type that
    /// may write one, a value's type) or of a type variable, the extends
    /// type holds no `infer`, and the check type is no `any`: TypeScript's
    /// true branch where it is assignable to the extends type, its false
    /// branch otherwise (`getConditionalType` of types of no type
    /// variable); where it is distributed (`distributes`), of each member
    /// of a union the same, and none for `never`. `None` otherwise.
    fn branch_of(
        &mut self,
        conditional: Node,
        checked: Node,
        distributes: bool,
    ) -> Option<DecidedBranch> {
        let extends = conditional.extends_type(self.ast);
        self.branch_between(conditional, checked, extends, distributes)
    }

    /// [`Self::branch_of`] with `extends` in the place of the extends type
    /// (a parameter's argument).
    fn branch_between(
        &mut self,
        conditional: Node,
        checked: Node,
        extends: Node,
        distributes: bool,
    ) -> Option<DecidedBranch> {
        let ast = self.ast;
        // (By their forms, whatever a refused alias is fixed to; not a
        // `never` distributed.)
        let of_never = distributes && {
            let checked = self.checker.get_type_from_type_node(checked);
            self.checker.ty(checked).flags.intersects(TypeFlags::NEVER)
        };
        if !of_never && self.is_always_of(checked, extends) {
            return Some(DecidedBranch::Taken(conditional.true_type(ast)));
        }
        if self.is_never_of(checked, extends) {
            return Some(DecidedBranch::Taken(conditional.false_type(ast)));
        }
        if !of_never && let Some(fits) = self.is_of_alias(checked, extends) {
            return Some(DecidedBranch::Taken(if fits {
                conditional.true_type(ast)
            } else {
                conditional.false_type(ast)
            }));
        }
        if !self.is_written_of_nothing_of_the_script(checked)
            || !self.is_written_of_nothing_of_the_script(extends)
            || self.holds_infer(extends)
        {
            return None;
        }
        let checked = self.checker.get_type_from_type_node(checked);
        let pattern = self.checker.get_type_from_type_node(extends);
        if self.checker.could_contain_type_variables(checked)
            || self.checker.could_contain_type_variables(pattern)
            || self.checker.ty(checked).flags.intersects(TypeFlags::ANY)
        {
            return None;
        }
        let members: Vec<TypeId> = if distributes {
            if self.checker.ty(checked).flags.intersects(TypeFlags::NEVER) {
                return Some(DecidedBranch::Neither);
            }
            match self
                .checker
                .ty(checked)
                .data
                .as_union_or_intersection_type()
            {
                Some(union) if self.checker.ty(checked).flags.intersects(TypeFlags::UNION) => {
                    union.types.to_vec()
                }
                _ => vec![checked],
            }
        } else {
            vec![checked]
        };
        self.charge_alias_walk(members.len());
        let mut taken = None;
        for member in members {
            let fits = self.checker.is_type_assignable_to(member, pattern);
            if taken.is_some_and(|taken| taken != fits) {
                return None;
            }
            taken = Some(fits);
        }
        Some(DecidedBranch::Taken(if taken? {
            conditional.true_type(ast)
        } else {
            conditional.false_type(ast)
        }))
    }

    /// Whether the type the type node `checked` writes is of the type
    /// `extends` writes by its form alone: any is of an `infer` of no
    /// constraint, a tuple of required elements of a tuple of as many such
    /// `infer`s, and a function type of one of any arguments whose result
    /// is such an `infer` (`ReturnType`'s). Each element read charged.
    fn is_always_of(&mut self, checked: Node, extends: Node) -> bool {
        let ast = self.ast;
        let any_type = |element: Node| {
            let element = skip_parenthesized_types(ast, element);
            element.kind(ast) == SyntaxKind::InferType
                && element.type_parameter(ast).constraint(ast).is_nil()
        };
        if any_type(extends) {
            return true;
        }
        let pattern = skip_parenthesized_types(ast, extends);
        let checked = skip_parenthesized_types(ast, checked);
        if pattern.kind(ast) == SyntaxKind::FunctionType
            && (checked.kind(ast) == SyntaxKind::FunctionType
                || self.signature_declaration(checked, pattern).is_some())
        {
            let mut parameters = pattern.parameters(ast).iter();
            return any_type(pattern.type_(ast))
                && matches!((parameters.next(), parameters.next()), (Some(only), None)
                    if only.dot_dot_dot_token(ast).is_some()
                        && only.type_(ast).is_some()
                        && only.type_(ast).kind(ast) == SyntaxKind::AnyKeyword);
        }
        if pattern.kind(ast) != SyntaxKind::TupleType || checked.kind(ast) != SyntaxKind::TupleType
        {
            return false;
        }
        let (places, elements) = (pattern.elements(ast), checked.elements(ast));
        self.charge_alias_walk(places.len().saturating_add(elements.len()));
        places.len() == elements.len()
            && is_of_required_elements(ast, checked)
            && places.iter().all(any_type)
    }

    /// Whether no value of the type the type node `node` writes is one of
    /// the type `extends` writes by their shapes alone, whatever a refused
    /// alias they write is fixed to: an object type beside a primitive one
    /// written by its keyword, `undefined` or `null` beside an object type,
    /// or an object or a string, number or boolean type without a property
    /// the other requires. Each property read charged.
    fn is_never_of(&mut self, node: Node, extends: Node) -> bool {
        let ast = self.ast;
        let written = skip_parenthesized_types(ast, extends);
        let checked = self.checker.get_type_from_type_node(node);
        let pattern = self.checker.get_type_from_type_node(extends);
        if !self.is_of_written_shape(node, 0) || !self.is_of_written_shape(extends, 0) {
            return false;
        }
        // (A mapped type over a type variable has no names yet; any other
        // object type's are the same whatever its type variables are.)
        if self.checker.is_generic_mapped_type(checked)
            || self.checker.is_generic_mapped_type(pattern)
        {
            return false;
        }
        let flags = self.checker.ty(checked).flags;
        let object = flags.intersects(TypeFlags::OBJECT);
        let primitive =
            TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE | TypeFlags::BOOLEAN_LITERAL;
        if object
            && matches!(
                written.kind(ast),
                SyntaxKind::SymbolKeyword
                    | SyntaxKind::StringKeyword
                    | SyntaxKind::NumberKeyword
                    | SyntaxKind::BooleanKeyword
                    | SyntaxKind::LiteralType
            )
        {
            return true;
        }
        if !self.checker.ty(pattern).flags.intersects(TypeFlags::OBJECT) {
            return false;
        }
        if flags.intersects(TypeFlags::UNDEFINED | TypeFlags::NULL) {
            return true;
        }
        if !(object || flags.intersects(primitive)) {
            return false;
        }
        let required = self.checker.get_properties_of_type(pattern).to_vec();
        self.charge_alias_walk(required.len());
        let checked = self.checker.get_apparent_type(checked);
        required.into_iter().any(|property| {
            let symbol = self.checker.sym(property);
            let optional = symbol.flags.intersects(SymbolFlags::OPTIONAL);
            let name = symbol.name.clone();
            !optional && self.checker.get_property_of_type(checked, &name).is_nil()
        })
    }

    /// Whether the shape of the type the type node `node` writes (its kind
    /// and its members' names) is the same whatever a refused alias it
    /// writes is fixed to: a keyword's, a literal's, a literal of members,
    /// elements or a signature, a class's or an interface's, or an alias's
    /// of such a body but a keyword or a literal (what a refused alias is
    /// fixed to); not one an operator makes. Each alias read charged,
    /// [`MAX_ALIAS_DEPTH`] of them at most.
    fn is_of_written_shape(&mut self, node: Node, depth: u32) -> bool {
        let ast = self.ast;
        let node = skip_parenthesized_types(ast, node);
        self.charge_alias_walk(1);
        match node.kind(ast) {
            SyntaxKind::TypeReference => {
                let symbol = self.symbol_at(node.type_name(ast));
                let declared = SymbolFlags::CLASS | SymbolFlags::INTERFACE;
                if symbol.is_some() && self.checker.sym(symbol).flags.intersects(declared) {
                    return true;
                }
                depth < MAX_ALIAS_DEPTH
                    && self.declared_alias(symbol).is_some_and(|declaration| {
                        self.is_of_written_shape(declaration.type_(ast), depth.saturating_add(1))
                    })
            }
            SyntaxKind::TypeLiteral
            | SyntaxKind::TupleType
            | SyntaxKind::ArrayType
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType => true,
            SyntaxKind::LiteralType
            | SyntaxKind::StringKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::SymbolKeyword
            | SyntaxKind::BigIntKeyword
            | SyntaxKind::UndefinedKeyword => depth == 0,
            _ => false,
        }
    }

    /// Whether the type node `node` names nothing the script declares and
    /// no value's type (`typeof`, an import): what a fix of a refused alias
    /// cannot change. Each node read charged; past the budget, it names
    /// something.
    fn is_written_of_nothing_of_the_script(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent()
                || matches!(at.kind(ast), SyntaxKind::TypeQuery | SyntaxKind::ImportType)
            {
                return false;
            }
            if matches!(
                at.kind(ast),
                SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments
            ) {
                let name = if at.kind(ast) == SyntaxKind::TypeReference {
                    at.type_name(ast)
                } else {
                    at.expression(ast)
                };
                let symbol = self.symbol_at(name);
                if self.is_script_symbol(symbol) {
                    return false;
                }
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        true
    }

    /// Whether the script declares the type `symbol`.
    fn is_script_symbol(&self, symbol: SymbolId) -> bool {
        self.library
            .script()
            .is_some_and(|script| script.of_symbol(symbol).is_some())
    }

    /// Whether the application `node` of an intrinsic alias is a string
    /// mapping of an operand the lowering writes none of (`named`'s
    /// `lower_string_mapping`: of a string, a type variable or a `keyof`
    /// alone): no lowering whatever its parts are.
    fn is_unlowered_string_mapping(&mut self, node: Node) -> bool {
        let ty = self.checker.get_type_from_type_node(node);
        let TypeData::StringMapping(mapping) = &self.checker.ty(ty).data else {
            return false;
        };
        let target = mapping.target;
        !self
            .checker
            .ty(target)
            .flags
            .intersects(TypeFlags::STRING | TypeFlags::TYPE_VARIABLE | TypeFlags::INDEX)
    }

    /// The index of the type parameter of `parameters` that the type
    /// reference `node` names, if it names one.
    fn parameter_index(&mut self, parameters: &[Node], node: Node) -> Option<usize> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::TypeReference || node.type_arguments(ast).len() > 0 {
            return None;
        }
        let symbol = self.symbol_at(node.type_name(ast));
        if symbol.is_nil() {
            return None;
        }
        parameters
            .iter()
            .position(|parameter| self.checker.get_symbol_of_declaration(*parameter) == symbol)
    }

    /// The indexes of the type parameters of `parameters` that the type
    /// node `node` names, each node read charged, once per alias and node.
    fn alias_parameters_named(&mut self, parameters: &[Node], node: Node) -> Vec<usize> {
        let ast = self.ast;
        let Some(first) = parameters.first() else {
            return Vec::new();
        };
        let key = (*first, node);
        if let Some(named) = self.alias_causes.operators.named.get(&key) {
            return named.clone();
        }
        let mut named = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if let Some(index) = self.parameter_index(parameters, at) {
                named.push(index);
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        named.sort_unstable();
        named.dedup();
        self.alias_causes.operators.named.insert(key, named.clone());
        named
    }

    /// How each type parameter of the generic alias `declaration` reaches
    /// its body's result ([`Reach`]): written out of a conditional's check
    /// and extends types, or in a check type an `infer` of the extends
    /// type takes parts of (but, where `top`, the check of a conditional
    /// body that is a parameter alone, which the caller matches against its
    /// argument); through another alias's application where that alias's
    /// parameter does. Kept per alias for the whole lowering, but an answer
    /// past [`MAX_ALIAS_DEPTH`] nested aliases, the walks' budget, or
    /// through a cycle, where each parameter reaches whole (fail-safe) and
    /// nothing derived from it is kept.
    fn reaching_parameters(&mut self, declaration: Node, depth: u32, top: bool) -> Reach {
        let ast = self.ast;
        // (A top-level search starts with no capped answer: each one is kept
        // for the search alone, which no other use reads.)
        if depth == 0 {
            self.alias_causes.operators.capped.clear();
        }
        let key = (declaration, top);
        if let Some(reach) = self.alias_causes.operators.reaching.get(&key) {
            return reach.clone();
        }
        if let Some(reach) = self.alias_causes.operators.capped.get(&key) {
            return reach.clone();
        }
        let parameters: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        let all = Reach {
            reaching: vec![true; parameters.len()],
            whole: vec![true; parameters.len()],
            capped: true,
        };
        if depth >= MAX_ALIAS_DEPTH || !self.alias_causes.operators.finding.insert(declaration) {
            return all;
        }
        let reach = self.reaching_walk(declaration, declaration.type_(ast), depth, top);
        self.alias_causes.operators.finding.remove(&declaration);
        let Some(reach) = reach else {
            return all;
        };
        if reach.capped {
            self.alias_causes
                .operators
                .capped
                .insert(key, reach.clone());
        } else {
            self.alias_causes
                .operators
                .reaching
                .insert(key, reach.clone());
        }
        reach
    }

    /// How each type parameter of the alias `declaration` reaches the
    /// result of `root`, its body or a branch of it the instance takes
    /// ([`Self::reaching_parameters`]); `None` past the walks' budget.
    fn reaching_walk(
        &mut self,
        declaration: Node,
        root: Node,
        depth: u32,
        top: bool,
    ) -> Option<Reach> {
        let ast = self.ast;
        let parameters: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        let mut reach = Reach {
            reaching: vec![false; parameters.len()],
            whole: vec![false; parameters.len()],
            capped: false,
        };
        let body = root;
        // Each with whether it reaches the result, and whether it is the
        // object of an indexed access or the operand of `keyof` (a use of
        // the parameter by its members, not whole).
        let mut pending = vec![(body, true, false)];
        while let Some((node, reaches, by_members)) = pending.pop() {
            if node.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            match node.kind(ast) {
                SyntaxKind::TypeReference => {
                    if let Some(index) = self.parameter_index(&parameters, node) {
                        if reaches {
                            reach.mark(index, !by_members);
                        }
                        continue;
                    }
                    let symbol = self.symbol_at(node.type_name(ast));
                    let inner = self.applied_alias(symbol).map(|other| {
                        self.reaching_parameters(other, depth.saturating_add(1), false)
                    });
                    reach.capped = reach.capped || inner.as_ref().is_some_and(|inner| inner.capped);
                    for (index, argument) in node.type_arguments(ast).iter().enumerate() {
                        let (through, whole) = match &inner {
                            Some(inner) => (inner.reaches(index), inner.is_whole(index)),
                            None => (true, true),
                        };
                        // (A parameter passed alone to one the other alias
                        // reads by its members is read by its members, where
                        // that application is this body, its instance.)
                        let alone = node == skip_parenthesized_types(ast, root)
                            && self.parameter_index(&parameters, argument).is_some();
                        pending.push((argument, reaches && through, alone && !whole));
                    }
                }
                SyntaxKind::ConditionalType => {
                    let check = node.check_type(ast);
                    let extends = node.extends_type(ast);
                    let matched = top
                        && node == skip_parenthesized_types(ast, root)
                        && self
                            .parameter_index(&parameters, skip_parenthesized_types(ast, check))
                            .is_some();
                    // (What an `infer` the true branch names takes of the
                    // check type reaches it, matched form by form, I-535.)
                    if !matched && reaches {
                        // (Named in a nested conditional's check type too: what
                        // decides that branch is asked of no other part here.)
                        let used = self.infers_used(node, false, 0);
                        let mut taken = Vec::new();
                        self.infer_matched(extends, check, &used, &mut taken);
                        pending.extend(taken.into_iter().map(|part| (part, true, false)));
                    }
                    pending.push((check, false, false));
                    pending.push((extends, false, false));
                    pending.push((node.true_type(ast), reaches, false));
                    pending.push((node.false_type(ast), reaches, false));
                }
                // (By its members only where the instance's member is the
                // argument's member at its key: `T[P]` of the mapped type's own
                // key `P`; `T[keyof T]` or `T["b"]` reads other members, so
                // whole. `keyof T` reads its keys alone, no member's type.)
                SyntaxKind::IndexedAccessType => {
                    let by_key =
                        self.is_mapped_key_of(node.index_type(ast), node, (declaration, root));
                    pending.push((node.object_type(ast), reaches, by_key));
                    pending.push((node.index_type(ast), reaches, false));
                }
                SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::KeyOfKeyword => {
                    pending.push((node.type_(ast), reaches, true));
                }
                SyntaxKind::ParenthesizedType => {
                    pending.push((node.type_(ast), reaches, by_members));
                }
                _ => {
                    node.for_each_child(ast, |child| {
                        pending.push((child, reaches, false));
                        false
                    });
                }
            }
        }
        Some(reach)
    }

    /// [`Self::reaching_walk`] of the branch `branch` of the alias
    /// `declaration`'s conditional body, the one its instance takes: kept
    /// for no later use; every parameter reaching past a bound or in a
    /// cycle.
    fn branch_reach(&mut self, declaration: Node, branch: Node) -> Reach {
        let count = declaration.type_parameters(self.ast).len();
        let all = Reach {
            reaching: vec![true; count],
            whole: vec![true; count],
            capped: true,
        };
        // (A top-level search, as `reaching_parameters` at depth 0: no
        // `reaching_walk` applies an alias, so none runs inside another.)
        self.alias_causes.operators.capped.clear();
        if !self.alias_causes.operators.finding.insert(declaration) {
            return all;
        }
        let reach = self.reaching_walk(declaration, branch, 0, false);
        self.alias_causes.operators.finding.remove(&declaration);
        reach.unwrap_or(all)
    }

    /// Whether the type node `index` names the key parameter of the mapped
    /// type that is the alias `declaration`'s `root` (its body, or the
    /// branch of it the instance takes) and encloses `node`, each ancestor
    /// read charged.
    fn is_mapped_key_of(
        &mut self,
        index: Node,
        node: Node,
        (declaration, root): (Node, Node),
    ) -> bool {
        let ast = self.ast;
        let index = skip_parenthesized_types(ast, index);
        if index.kind(ast) != SyntaxKind::TypeReference || index.type_arguments(ast).len() > 0 {
            return false;
        }
        let symbol = self.symbol_at(index.type_name(ast));
        if symbol.is_nil() {
            return false;
        }
        let Some(key) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        let mapped = key.parent(ast);
        // (Of the mapped type that is the body, the instance whose members
        // `kept_members` reads: a nested one's keys are all of them.)
        if key.kind(ast) != SyntaxKind::TypeParameter
            || mapped.kind(ast) != SyntaxKind::MappedType
            || mapped != skip_parenthesized_types(ast, root)
        {
            return false;
        }
        let mut at = node.parent(ast);
        while at.is_some() && at != declaration {
            self.charge_alias_walk(1);
            if at == mapped {
                return true;
            }
            at = at.parent(ast);
        }
        false
    }

    /// The declaration of `symbol` where it is a generic alias.
    pub(super) fn applied_alias(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::TYPE_ALIAS)
        {
            return None;
        }
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration
                    && !declaration.type_parameters(ast).is_empty()
            })
    }

    /// The parts of `argument` of the application `application` that reach
    /// its instance: of a type literal of properties and methods alone that
    /// the instance maps member by member (each of its properties declared
    /// by a member of the literal), the members kept; of a tuple it maps to
    /// a tuple of as many elements, the elements; else the argument.
    fn kept_members(&mut self, application: Node, argument: Node) -> Vec<Node> {
        let ast = self.ast;
        let literal = skip_parenthesized_types(ast, argument);
        // (A tuple of required elements, which a homomorphic mapped type
        // maps element by element: its elements.)
        if literal.kind(ast) == SyntaxKind::TupleType && is_of_required_elements(ast, literal) {
            let elements: Vec<Node> = literal.elements(ast).iter().collect();
            self.charge_alias_walk(elements.len());
            let instance = self.checker.get_type_from_type_node(application);
            let mapped = self.checker.is_tuple_type(instance)
                && self.checker.get_type_arguments(instance).len() == elements.len();
            if mapped {
                return elements;
            }
            // (Mapped by keys of its own, `Pick<[S, symbol], 0>`: the
            // elements at them.)
            return self
                .elements_kept(literal, instance)
                .unwrap_or_else(|| vec![argument]);
        }
        if literal.kind(ast) != SyntaxKind::TypeLiteral {
            // (Of an interface, a class or an intersection: the members the
            // instance keeps, by their declarations.)
            // (One declared by the script and refused for nothing, or
            // through a refused alias alone, holds no part of its own.)
            if literal.kind(ast) == SyntaxKind::TypeReference
                && literal.type_arguments(ast).is_empty()
            {
                let symbol = self.symbol_at(literal.type_name(ast));
                if self.applied_alias(symbol).is_none()
                    && (!self.is_refused_declaration(symbol) || self.is_root_declaration(symbol))
                {
                    return vec![argument];
                }
            }
            let instance = self.checker.get_type_from_type_node(application);
            return self
                .members_kept(application, instance)
                .unwrap_or_else(|| vec![argument]);
        }
        let members = literal.members(ast);
        self.charge_alias_walk(members.len());
        if !members.iter().all(|member| {
            matches!(
                member.kind(ast),
                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature
            )
        }) {
            return vec![argument];
        }
        let instance = self.checker.get_type_from_type_node(application);
        if !self
            .checker
            .ty(instance)
            .flags
            .intersects(TypeFlags::OBJECT)
        {
            return vec![argument];
        }
        let properties = self.checker.get_properties_of_type(instance);
        self.charge_alias_walk(properties.len());
        let written: FxHashSet<Node> = members.iter().collect();
        let mut kept = Vec::new();
        for property in properties.iter() {
            let declarations = &self.checker.sym(*property).declarations;
            let count = declarations.len();
            kept.extend(
                declarations
                    .iter()
                    .copied()
                    .filter(|declaration| written.contains(declaration)),
            );
            self.charge_alias_walk(count);
        }
        if kept.is_empty() {
            vec![argument]
        } else {
            kept
        }
    }

    /// The elements of the tuple type node `tuple` that the properties of
    /// the object type `instance` are named by; `None` where one is named
    /// by none. Each charged.
    fn elements_kept(&mut self, tuple: Node, instance: TypeId) -> Option<Vec<Node>> {
        let object = self
            .checker
            .ty(instance)
            .flags
            .intersects(TypeFlags::OBJECT);
        if !object || self.checker.is_array_like_type_exported(instance) {
            return None;
        }
        let properties = self.checker.get_properties_of_type(instance).to_vec();
        let mut kept = Vec::new();
        for property in properties {
            let name = self
                .ast
                .names
                .text(&self.checker.sym(property).name)
                .to_owned();
            kept.push(self.tuple_element_at(tuple, &name)?);
            if self.is_alias_walk_spent() {
                return None;
            }
        }
        (!kept.is_empty()).then_some(kept)
    }

    /// The declarations of the properties of the object type `instance` at
    /// `keys` (of each, where `None`), as the checker finds them through
    /// what makes it (an application, an intersection, a mapped type of
    /// another's keys): each a property, a method or an accessor whose declared type is
    /// of no type variable, so that no type argument is a part of it, that
    /// writes no `any`, and that no refused alias writes in its body (the
    /// alias's, for the use `node`). `None` where one is not so declared, or it has none. Each
    /// charged.
    pub(super) fn declared_members(
        &mut self,
        node: Node,
        instance: TypeId,
        keys: Option<&[String]>,
    ) -> Option<Vec<Node>> {
        let members = self.members_as_declared(instance, keys)?;
        members
            .iter()
            .all(|member| {
                !self.is_of_type_variables(*member)
                    && !self.writes_any(*member)
                    && !self.is_written_in_refused_alias(*member, node)
            })
            .then_some(members)
    }

    /// The members of the object type `instance`, for the use
    /// `application` ([`Self::declared_members`]), that may be a part
    /// refused for itself, and one that is the alias's: found once per
    /// instance, each kept charged at each use.
    fn members_kept(&mut self, application: Node, instance: TypeId) -> Option<Vec<Node>> {
        let known = self
            .alias_causes
            .operators
            .kept
            .get(&instance)
            .map(std::rc::Rc::clone);
        let kept = match known {
            Some(kept) => kept,
            None => {
                let kept = std::rc::Rc::new(self.members_to_keep(instance));
                // (Which declarations are refused is known by then.)
                if self.keeps_answers() && !self.is_alias_walk_spent() {
                    self.alias_causes
                        .operators
                        .kept
                        .insert(instance, std::rc::Rc::clone(&kept));
                }
                kept
            }
        };
        let members = kept.as_ref().as_ref()?;
        self.charge_alias_walk(members.len());
        members
            .iter()
            .all(|member| !self.is_written_in_refused_alias(*member, application))
            .then(|| members.clone())
    }

    /// The members [`Self::members_kept`] finds of `instance`.
    fn members_to_keep(&mut self, instance: TypeId) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut kept = Vec::new();
        let mut of_alias = false;
        for member in self.members_as_declared(instance, None)? {
            if self.is_of_type_variables(member) || self.writes_any(member) {
                return None;
            }
            let written = match member.kind(ast) {
                SyntaxKind::PropertySignature | SyntaxKind::PropertyDeclaration => {
                    present(member.type_(ast))
                }
                _ => None,
            };
            if let Some(written) = written {
                let written = skip_parenthesized_types(ast, written);
                if is_of_no_own_part(ast, written) {
                    continue;
                }
                if self.refused_alias_named(written).is_some() {
                    if of_alias {
                        continue;
                    }
                    of_alias = true;
                }
            }
            kept.push(member);
        }
        Some(kept)
    }

    /// Whether the member `declaration` writes an `any` in its type or
    /// its signature: a root where it is written (D-1431), which is no part
    /// of what reads the member.
    fn writes_any(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        self.charge_alias_walk(declaration.parameters(ast).len());
        declaration
            .parameters(ast)
            .iter()
            .chain([declaration.type_(ast)])
            .any(|written| written.is_some() && self.written_below(written, Written::Any))
    }

    /// [`Self::declared_members`], whatever their types are written of and
    /// wherever they are.
    fn members_as_declared(
        &mut self,
        instance: TypeId,
        keys: Option<&[String]>,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let instance = self.checker.get_reduced_type(instance);
        let ty = self.checker.ty(instance);
        if !ty
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            || self.checker.is_array_like_type_exported(instance)
        {
            return None;
        }
        let properties: Vec<SymbolId> = match keys {
            Some(keys) => keys
                .iter()
                .map(|key| self.checker.get_property_of_type_exported(instance, key))
                .collect(),
            None if self.checker.get_index_infos_of_type(instance).is_empty() => {
                self.checker.get_properties_of_type(instance).to_vec()
            }
            None => return None,
        };
        self.charge_alias_walk(properties.len());
        let mut members = Vec::new();
        for property in properties {
            if property.is_nil() || self.is_alias_walk_spent() {
                return None;
            }
            let mut declarations = self.checker.sym(property).declarations.to_vec();
            self.charge_alias_walk(declarations.len());
            if declarations.is_empty() {
                return None;
            }
            // (Declared by several members of an intersection: of a type it
            // makes of theirs, the alias's where one is the alias.)
            let of_several = declarations.len() > 1
                && self
                    .checker
                    .ty(instance)
                    .flags
                    .intersects(TypeFlags::INTERSECTION);
            if of_several
                && let Some(of_alias) = declarations.iter().copied().find(|declaration| {
                    present(declaration.type_(ast)).is_some_and(|written| {
                        let written = skip_parenthesized_types(ast, written);
                        self.refused_alias_named(written).is_some()
                    })
                })
            {
                declarations = vec![of_alias];
            }
            for declaration in declarations {
                if !matches!(
                    declaration.kind(ast),
                    SyntaxKind::PropertySignature
                        | SyntaxKind::MethodSignature
                        | SyntaxKind::PropertyDeclaration
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                ) {
                    return None;
                }
                members.push(declaration);
            }
        }
        (!members.is_empty()).then_some(members)
    }

    /// Whether the member `declaration`'s type may hold a type variable
    /// ([`Self::is_declared_of_type_variables`]): a method of no type
    /// parameters and of written types, by those (the checker takes any
    /// method's type to hold one).
    fn is_of_type_variables(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::MethodSignature | SyntaxKind::MethodDeclaration
        ) || !declaration.type_parameters(ast).is_empty()
        {
            return self.is_declared_of_type_variables(declaration);
        }
        let parameters = declaration.parameters(ast);
        self.charge_alias_walk(parameters.len());
        parameters
            .iter()
            .map(|parameter| parameter.type_(ast))
            .chain([declaration.type_(ast)])
            .any(|written| {
                written.is_nil() || {
                    let ty = self.checker.get_type_from_type_node(written);
                    self.checker.could_contain_type_variables(ty)
                }
            })
    }

    /// The branch of the conditional type `node` that its written check
    /// type takes, where nothing of the script decides it
    /// ([`Self::branch_of`]).
    pub(super) fn decided_branch_of(&mut self, node: Node) -> Option<Node> {
        self.branch_of(node, node.check_type(self.ast), false)
            .and_then(DecidedBranch::taken)
    }

    /// The parts of the conditional type `node`: all its parts decide it,
    /// its branches (and what an `infer` of its extends type takes of its
    /// check type) reach it; a branch that is a written `any` is left to
    /// its own type's `any`.
    pub(super) fn conditional_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let check = node.check_type(ast);
        let extends = node.extends_type(ast);
        let decided = self.decided_branch_of(node);
        let mut branches = Vec::new();
        let mut any_branch = false;
        for branch in [node.true_type(ast), node.false_type(ast)] {
            if decided.is_some_and(|decided| decided != branch) {
                continue;
            }
            if skip_parenthesized_types(ast, branch).kind(ast) == SyntaxKind::AnyKeyword {
                any_branch = true;
            } else {
                branches.push(branch);
            }
        }
        let used = self.infers_used(node, true, 0);
        self.infer_matched(extends, check, &used, &mut branches);
        let mut all = vec![check, extends, node.true_type(ast), node.false_type(ast)];
        all.extend(branches.iter().copied());
        Parts::Branches {
            all,
            deciding: vec![check, extends],
            branches,
            any_branch,
        }
    }

    /// Adds to `out` the parts of `checked` that an `infer` of the extends
    /// type `pattern` takes, of the `infer`s `used` names (those its true
    /// branch reads): matched form by form where both write the same one,
    /// `checked` whole where they do not and the pattern holds such an
    /// `infer`, none where it holds none. Each node met is charged.
    fn infer_matched(
        &mut self,
        pattern: Node,
        checked: Node,
        used: &FxHashSet<SymbolId>,
        out: &mut Vec<Node>,
    ) {
        let ast = self.ast;
        let mut pending = vec![(pattern, checked)];
        while let Some((pattern, checked)) = pending.pop() {
            if pattern.is_nil() || checked.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                out.push(checked);
                continue;
            }
            let mut pattern = skip_parenthesized_types(ast, pattern);
            let checked = skip_parenthesized_types(ast, checked);
            // (A conditional type of the pattern that nothing of the script
            // decides is the branch it takes, `1 extends 1 ? { a: infer A }
            // : never`, I-549.)
            while pattern.kind(ast) == SyntaxKind::ConditionalType
                && let Some(DecidedBranch::Taken(branch)) =
                    self.branch_of(pattern, pattern.check_type(ast), false)
            {
                pattern = skip_parenthesized_types(ast, branch);
            }
            // (An `infer` the true branch names takes its part; one it does
            // not names nothing of the result, I-535.)
            if pattern.kind(ast) == SyntaxKind::InferType {
                let declared = pattern.type_parameter(ast);
                let symbol = self.checker.get_symbol_of_declaration(declared);
                if used.contains(&symbol) {
                    out.push(checked);
                }
                continue;
            }
            if !self.holds_used_infer(pattern, used) {
                continue;
            }
            if pattern.kind(ast) == SyntaxKind::FunctionType
                && let Some(declaration) = self.signature_declaration(checked, pattern)
            {
                match self.signature_pairs(pattern, declaration) {
                    Some(pairs) => pending.extend(pairs),
                    None => out.push(checked),
                }
                continue;
            }
            let pairs = match (pattern.kind(ast), checked.kind(ast)) {
                (SyntaxKind::FunctionType, SyntaxKind::FunctionType)
                | (SyntaxKind::ConstructorType, SyntaxKind::ConstructorType) => {
                    self.signature_pairs(pattern, checked)
                }
                // (Tuples of required elements alone, of other lengths: no
                // match, nothing taken.)
                (SyntaxKind::TupleType, SyntaxKind::TupleType)
                    if pattern.elements(ast).len() != checked.elements(ast).len()
                        && is_of_required_elements(ast, pattern)
                        && is_of_required_elements(ast, checked) =>
                {
                    Some(Vec::new())
                }
                (SyntaxKind::TupleType, SyntaxKind::TupleType)
                    if pattern.elements(ast).len() == checked.elements(ast).len() =>
                {
                    Some(
                        pattern
                            .elements(ast)
                            .iter()
                            .zip(checked.elements(ast).iter())
                            .collect(),
                    )
                }
                // (A tuple pattern of a rest element, `[infer A, ...infer
                // B]`, of a tuple of required elements.)
                (SyntaxKind::TupleType, SyntaxKind::TupleType)
                    if is_of_required_elements(ast, checked) =>
                {
                    self.rest_tuple_pairs(pattern, checked)
                }
                (SyntaxKind::ArrayType, SyntaxKind::ArrayType) => {
                    Some(vec![(pattern.element_type(ast), checked.element_type(ast))])
                }
                (SyntaxKind::TypeLiteral, SyntaxKind::TypeLiteral) => {
                    self.member_pairs(pattern, checked)
                }
                (SyntaxKind::TypeReference, SyntaxKind::TypeReference)
                    if pattern.type_arguments(ast).len() == checked.type_arguments(ast).len()
                        && self.names_same_type(pattern, checked) =>
                {
                    Some(
                        pattern
                            .type_arguments(ast)
                            .iter()
                            .zip(checked.type_arguments(ast).iter())
                            .collect(),
                    )
                }
                _ => None,
            };
            match pairs {
                Some(pairs) => pending.extend(pairs),
                None => out.push(checked),
            }
        }
    }

    /// The pairs of the elements of the tuple type `pattern` of one rest
    /// element, the others required, and those of the tuple type `checked`
    /// of required elements alone: the ones before the rest in order, the
    /// ones after it from the end, and each between them the rest's (what
    /// `...infer B` takes, or an array type's element). None where
    /// `checked` has fewer than it requires (no match); `None` of another
    /// pattern. Each element read charged.
    fn rest_tuple_pairs(&mut self, pattern: Node, checked: Node) -> Option<Vec<(Node, Node)>> {
        let ast = self.ast;
        let pattern: Vec<Node> = pattern.elements(ast).iter().collect();
        let checked: Vec<Node> = checked.elements(ast).iter().collect();
        self.charge_alias_walk(pattern.len().saturating_add(checked.len()));
        let mut rests = pattern
            .iter()
            .enumerate()
            .filter(|(_, element)| is_rest_element(ast, **element));
        let (at, rest) = rests.next()?;
        if rests.next().is_some()
            || pattern
                .iter()
                .any(|element| element.kind(ast) == SyntaxKind::OptionalType)
        {
            return None;
        }
        let taken = skip_parenthesized_types(ast, rest.type_(ast));
        let of_rest = match taken.kind(ast) {
            SyntaxKind::InferType => taken,
            SyntaxKind::ArrayType => taken.element_type(ast),
            _ => return None,
        };
        let Some(between) = checked.len().checked_sub(pattern.len().saturating_sub(1)) else {
            return Some(Vec::new());
        };
        let before = pattern.iter().take(at).copied();
        let after = pattern.iter().skip(at.saturating_add(1)).copied();
        let places = before
            .chain(std::iter::repeat_n(of_rest, between))
            .chain(after);
        Some(places.zip(checked).collect())
    }

    /// The signature the type node `checked` names by where it is declared,
    /// a function's (`typeof f`) or a member's read by its key (`C["m"]`, a
    /// method, or a property of a function type), of the types an `infer`
    /// of the function type `pattern` takes: its written result, and its
    /// written parameters where one of the pattern's holds an `infer`, none
    /// of a type variable. Of overloads the last, as inference takes it.
    fn signature_declaration(&mut self, checked: Node, pattern: Node) -> Option<Node> {
        let ast = self.ast;
        let declarations = match checked.kind(ast) {
            SyntaxKind::TypeQuery if checked.type_arguments(ast).len() == 0 => {
                let symbol = self.symbol_at(checked.expr_name(ast));
                if symbol.is_nil() {
                    return None;
                }
                let declarations = self.checker.sym(symbol).declarations.to_vec();
                self.charge_alias_walk(declarations.len());
                declarations
                    .iter()
                    .all(|declaration| declaration.kind(ast) == SyntaxKind::FunctionDeclaration)
                    .then_some(declarations)?
            }
            SyntaxKind::IndexedAccessType => {
                let keys = self.literal_keys(checked.index_type(ast))?;
                if keys.len() != 1 {
                    return None;
                }
                let object = self
                    .checker
                    .get_type_from_type_node(checked.object_type(ast));
                let members = self.members_as_declared(object, Some(&keys))?;
                members
                    .iter()
                    .all(|member| !self.is_written_in_refused_alias(*member, checked))
                    .then_some(members)?
            }
            _ => return None,
        };
        // (The implementation of overloads is no signature of theirs.)
        let overloaded = declarations.len() > 1;
        let declaration = declarations
            .into_iter()
            .rfind(|declaration| !overloaded || declaration.body(ast).is_nil())?;
        let declaration = match declaration.kind(ast) {
            SyntaxKind::PropertySignature | SyntaxKind::PropertyDeclaration => {
                let written = present(declaration.type_(ast))?;
                let written = skip_parenthesized_types(ast, written);
                (written.kind(ast) == SyntaxKind::FunctionType).then_some(written)?
            }
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => return None,
            _ => declaration,
        };
        let parameters = declaration.parameters(ast);
        self.charge_alias_walk(parameters.len());
        let mut taken = vec![declaration.type_(ast)];
        if pattern
            .parameters(ast)
            .iter()
            .any(|parameter| self.holds_infer(parameter.type_(ast)))
        {
            taken.extend(parameters.iter().map(|parameter| parameter.type_(ast)));
        }
        taken
            .into_iter()
            .all(|written| {
                written.is_some() && {
                    let ty = self.checker.get_type_from_type_node(written);
                    !self.checker.could_contain_type_variables(ty)
                }
            })
            .then_some(declaration)
    }

    /// The pairs of a pattern's and a checked signature type's parameter
    /// types and results; `None` where they do not pair (a rest parameter
    /// of the pattern takes the checked type's parameters from its place
    /// on, each one).
    fn signature_pairs(&mut self, pattern: Node, checked: Node) -> Option<Vec<(Node, Node)>> {
        let ast = self.ast;
        let mut pairs = vec![(pattern.type_(ast), checked.type_(ast))];
        // (A `this` parameter is none of the parameters inference pairs.)
        let written: Vec<Node> = checked
            .parameters(ast)
            .iter()
            .filter(|parameter| !crate::ast::is_this_parameter(ast, *parameter))
            .collect();
        self.charge_alias_walk(written.len());
        for (index, parameter) in pattern.parameters(ast).iter().enumerate() {
            if parameter.dot_dot_dot_token(ast).is_some() {
                if !self.holds_infer(parameter.type_(ast)) {
                    continue;
                }
                let rest = skip_parenthesized_types(ast, parameter.type_(ast));
                // (`...args: infer P`: the parameters from here on, each.)
                if rest.kind(ast) == SyntaxKind::InferType {
                    for taken in written.iter().skip(index) {
                        pairs.push((parameter.type_(ast), *taken));
                    }
                    continue;
                }
                // (`...args: [infer A, ...any[]]`: each element with the
                // parameter at its place, up to a rest element.)
                if rest.kind(ast) != SyntaxKind::TupleType {
                    return None;
                }
                self.charge_alias_walk(rest.elements(ast).len());
                for (offset, element) in rest.elements(ast).iter().enumerate() {
                    if is_rest_element(ast, element) {
                        if self.holds_infer(element) {
                            return None;
                        }
                        break;
                    }
                    if let Some(taken) = written.get(index.saturating_add(offset)) {
                        pairs.push((element, *taken));
                    }
                }
                continue;
            }
            let Some(taken) = written.get(index) else {
                continue;
            };
            pairs.push((parameter.type_(ast), taken.type_(ast)));
        }
        // (A parameter of no written type pairs with nothing.)
        pairs.retain(|(pattern, checked)| pattern.is_some() && checked.is_some());
        Some(pairs)
    }

    /// The pairs of a pattern's and a checked type literal's members of
    /// the same name (a property's types, a method's signatures); `None`
    /// where a pattern member holding an `infer` has no such member of its
    /// kind to pair with.
    fn member_pairs(&mut self, pattern: Node, checked: Node) -> Option<Vec<(Node, Node)>> {
        let ast = self.ast;
        let written: Vec<Node> = checked.members(ast).iter().collect();
        self.charge_alias_walk(written.len().saturating_add(pattern.members(ast).len()));
        let mut by_name: FxHashMap<String, Node> = FxHashMap::default();
        for member in &written {
            // (A name declared twice, an overload: of no pair.)
            if let Some(name) = literal_name(ast, member.name(ast))
                && by_name.insert(name.clone(), *member).is_some()
            {
                by_name.remove(&name);
            }
        }
        let mut pairs = Vec::new();
        for member in pattern.members(ast).iter() {
            if !self.holds_infer(member) {
                continue;
            }
            let taken = *by_name.get(&literal_name(ast, member.name(ast))?)?;
            match (member.kind(ast), taken.kind(ast)) {
                (SyntaxKind::PropertySignature, SyntaxKind::PropertySignature) => {
                    if member.type_(ast).is_some() && taken.type_(ast).is_some() {
                        pairs.push((member.type_(ast), taken.type_(ast)));
                    }
                }
                (SyntaxKind::MethodSignature, SyntaxKind::MethodSignature) => {
                    pairs.extend(self.signature_pairs(member, taken)?);
                }
                _ => return None,
            }
        }
        Some(pairs)
    }

    /// Whether two type references name the same declaration.
    fn names_same_type(&mut self, left: Node, right: Node) -> bool {
        let ast = self.ast;
        let left = self.symbol_at(left.type_name(ast));
        let right = self.symbol_at(right.type_name(ast));
        !left.is_nil() && left == right
    }

    /// Whether the type node `node` holds an `infer`, each node's answer
    /// kept for the walk (a nested conditional is read once, whichever
    /// conditionals around it ask), each node charged once (past the
    /// budget, it does).
    fn holds_infer(&mut self, node: Node) -> bool {
        !node.is_nil() && self.written_below(node, Written::Infer)
    }

    /// Whether the type node `node` holds an `infer` of `used`, each node
    /// charged (past the budget, it does).
    fn holds_used_infer(&mut self, node: Node, used: &FxHashSet<SymbolId>) -> bool {
        // (A part of no `infer` holds none of them, asked once.)
        if used.is_empty() || !self.holds_infer(node) {
            return false;
        }
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return true;
            }
            if at.kind(ast) == SyntaxKind::InferType {
                let symbol = self
                    .checker
                    .get_symbol_of_declaration(at.type_parameter(ast));
                if used.contains(&symbol) {
                    return true;
                }
            }
            push_in_infer_scope(ast, at, &mut pending);
        }
        false
    }

    /// The `infer`s of the conditional type `node`'s extends type that its
    /// true branch names (the only branch in their scope), each node read
    /// charged; past the budget, all of them. Where `in_result`, those that
    /// may be of the instance: not one named only in the check or extends
    /// type of a conditional nested there, which decides its branch, unless
    /// an `infer` of that conditional's own may take it back out of its
    /// check type (`B extends [infer C] ? C : 1`, I-549).
    fn infers_used(&mut self, node: Node, in_result: bool, depth: u32) -> FxHashSet<SymbolId> {
        let ast = self.ast;
        let mut declared = FxHashSet::default();
        // (An extends type of no `infer` declares none, asked once.)
        if !self.holds_infer(node.extends_type(ast)) {
            return declared;
        }
        let mut pending = vec![node.extends_type(ast)];
        while let Some(at) = pending.pop() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if at.kind(ast) == SyntaxKind::InferType {
                declared.insert(
                    self.checker
                        .get_symbol_of_declaration(at.type_parameter(ast)),
                );
            }
            push_in_infer_scope(ast, at, &mut pending);
        }
        if declared.is_empty() || self.is_alias_walk_spent() {
            return declared;
        }
        // (Breadth first, done once each is named: a nested conditional's
        // branch is read only where an `infer` is named no nearer.)
        let mut used = FxHashSet::default();
        let mut pending = std::collections::VecDeque::from([node.true_type(ast)]);
        while let Some(at) = pending.pop_front() {
            if at.is_nil() {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return declared;
            }
            if at.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self.symbol_at(at.type_name(ast));
                if declared.contains(&symbol) {
                    used.insert(symbol);
                    if used.len() == declared.len() {
                        return used;
                    }
                }
            }
            if in_result && at.kind(ast) == SyntaxKind::ConditionalType {
                pending.push_back(at.true_type(ast));
                pending.push_back(at.false_type(ast));
                if self.takes_of_its_check(at, depth) {
                    pending.push_back(at.check_type(ast));
                }
                continue;
            }
            at.for_each_child(ast, |child| {
                pending.push_back(child);
                false
            });
        }
        used
    }

    /// Whether the conditional type `node`, nested in the true branch of
    /// another, may have in its instance a part of its check type that an
    /// `infer` of its extends type takes ([`Self::infers_used`]): kept per
    /// conditional, and taken to have one [`MAX_ALIAS_DEPTH`] conditionals
    /// down (fail-safe: an answer that rests on that is kept for the
    /// top-level question alone).
    fn takes_of_its_check(&mut self, node: Node, depth: u32) -> bool {
        if let Some(takes) = self.alias_causes.operators.takes.get(&node) {
            return *takes;
        }
        if depth >= MAX_ALIAS_DEPTH || self.alias_causes.operators.capped_takes.contains(&node) {
            self.alias_causes.operators.is_takes_capped = true;
            return true;
        }
        let around = std::mem::take(&mut self.alias_causes.operators.is_takes_capped);
        let takes = !self
            .infers_used(node, true, depth.saturating_add(1))
            .is_empty();
        let operators = &mut self.alias_causes.operators;
        // (Capped or not, one that takes nothing takes nothing.)
        let capped = takes && operators.is_takes_capped;
        operators.is_takes_capped = around || capped;
        if capped {
            operators.capped_takes.insert(node);
        }
        if depth == 0 {
            operators.capped_takes.clear();
            operators.is_takes_capped = false;
        }
        if !capped && !self.is_alias_walk_spent() {
            self.alias_causes.operators.takes.insert(node, takes);
        }
        takes
    }

    /// The parts of the intersection type `node`: its members' members (a
    /// type literal's, as the checker's intersection of them is, which the
    /// lowering takes whole: a literal's generic `toString` is a member of
    /// it, D-339), its other members whole.
    pub(super) fn intersection_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let mut parts = Vec::new();
        for member in self.type_parts(node) {
            let written = skip_parenthesized_types(ast, member);
            if written.kind(ast) == SyntaxKind::TypeLiteral {
                self.charge_alias_walk(written.members(ast).len());
                parts.extend(written.members(ast).iter());
            } else {
                parts.push(member);
            }
        }
        Parts::Intersection(parts)
    }

    /// The parts of the indexed access type `node`: of literal keys into a
    /// type literal, an interface of the script or a tuple type, the
    /// members' types and the key; into an application of a generic alias,
    /// that application's parts, of the instance's members at the keys
    /// where the instance keeps the argument's members apart (I-535); else
    /// its object and index types.
    pub(super) fn indexed_access_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let object = skip_parenthesized_types(ast, node.object_type(ast));
        let Some(keys) = self.literal_keys(node.index_type(ast)) else {
            return Parts::Built(self.type_parts(node));
        };
        if object.kind(ast) == SyntaxKind::TypeReference && object.type_arguments(ast).len() > 0 {
            let symbol = self.symbol_at(object.type_name(ast));
            if self.applied_alias(symbol).is_some() {
                let arguments: Vec<Node> = object.type_arguments(ast).iter().collect();
                if let Parts::Applied {
                    arguments,
                    reaching,
                    deciding,
                    functions_decide,
                    body,
                    opened,
                } = self.application_parts(object, symbol, arguments)
                {
                    // (A member the instance keeps apart is read at its key
                    // alone; an argument it takes whole stays, and so does a
                    // member of no written name, which may be the key's:
                    // fail-safe.)
                    // (An argument reached by its members alone, by those
                    // the keys read.)
                    let instance = self.checker.get_type_from_type_node(object);
                    let mut kept = Vec::new();
                    let mut places = Places::default();
                    for part in reaching {
                        // (Past the walks' budget, whose answers no later
                        // part has.)
                        if self.is_alias_walk_spent() {
                            kept.push(part);
                        } else if opened.contains(&part)
                            && let Some(members) =
                                self.declared_members(node, instance, Some(&keys))
                        {
                            kept.extend(members);
                        } else if self.writes_instance(part, instance)
                            && let Some(members) = self.members_at(part, &keys)
                        {
                            kept.extend(members);
                        } else if self.may_be_member_at(instance, part, &keys, &mut places) {
                            kept.push(part);
                        }
                    }
                    let reaching = kept;
                    return Parts::Applied {
                        arguments,
                        reaching,
                        deciding,
                        functions_decide,
                        body,
                        opened,
                    };
                }
            }
            return self.read_members(node, object, &keys);
        }
        if object.kind(ast) == SyntaxKind::IntersectionType {
            return self.read_members(node, object, &keys);
        }
        if let Some(holder) = self.keyed_holder(object) {
            // (A second declaration of the name, a method's overloads or a
            // merged member: of its own type, a set of signatures the
            // lowering may have no form for whatever their parts are.)
            let keyed = self.keyed_of(holder);
            if keys
                .iter()
                .any(|key| matches!(keyed.get(key), Some(Keyed::Many)))
            {
                return Parts::Own;
            }
        }
        let mut members = Vec::new();
        for key in &keys {
            match self.member_at(object, key) {
                Some(member) => members.push(member),
                None => return self.read_members(node, object, &keys),
            }
        }
        members.push(node.index_type(ast));
        Parts::Built(members)
    }

    /// The parts of the indexed access type `node` of the literal keys
    /// `keys` into the object type `object`: the members it reads
    /// ([`Self::declared_members`]) and the key, else its object and index
    /// types whole (an intersection's members, not a type it builds).
    fn read_members(&mut self, node: Node, object: Node, keys: &[String]) -> Parts {
        let ty = self.checker.get_type_from_type_node(object);
        match self.declared_members(node, ty, Some(keys)) {
            Some(mut members) => {
                members.push(node.index_type(self.ast));
                Parts::Built(members)
            }
            None if object.kind(self.ast) == SyntaxKind::IntersectionType => {
                let mut parts = self.type_parts(object);
                parts.push(node.index_type(self.ast));
                Parts::Built(parts)
            }
            None => Parts::Built(self.type_parts(node)),
        }
    }

    /// Whether the type node `part` writes the type `instance`, a tuple or
    /// an object type.
    fn writes_instance(&mut self, part: Node, instance: TypeId) -> bool {
        matches!(
            part.kind(self.ast),
            SyntaxKind::TupleType | SyntaxKind::TypeLiteral
        ) && self.checker.get_type_from_type_node(part) == instance
    }

    /// The members the type node `object` writes at each of `keys`
    /// ([`Self::member_at`]).
    fn members_at(&mut self, object: Node, keys: &[String]) -> Option<Vec<Node>> {
        keys.iter().map(|key| self.member_at(object, key)).collect()
    }

    /// Whether the part `part` of an application's argument may be the
    /// instance's member at one of the literal keys `keys`: a type
    /// literal's member of another written name is not, nor is a tuple's
    /// element at another index ([`Self::kept_members`]), nor a parameter
    /// of another place where the instance is the tuple of a signature's.
    fn may_be_member_at(
        &mut self,
        instance: TypeId,
        part: Node,
        keys: &[String],
        places: &mut Places,
    ) -> bool {
        let ast = self.ast;
        if matches!(
            part.kind(ast),
            SyntaxKind::PropertySignature
                | SyntaxKind::MethodSignature
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::MethodDeclaration
        ) {
            return literal_name(ast, part.name(ast)).is_none_or(|name| keys.contains(&name));
        }
        let holder = part.parent(ast);
        if places.holder != Some(holder) {
            places.holder = Some(holder);
            places.at = if part.kind(ast) == SyntaxKind::Parameter {
                self.parameters_at(instance, holder, keys)
            } else if holder.kind(ast) == SyntaxKind::TupleType {
                keys.iter()
                    .map(|key| self.tuple_element_at(holder, key))
                    .collect()
            } else {
                None
            };
        }
        places.at.as_ref().is_none_or(|at| at.contains(&part))
    }

    /// The parameters of `signature` at the literal keys `keys` of the
    /// type `instance`, the tuple of them (past the last, a rest
    /// parameter); `None` where it is another type, or a key is no index.
    fn parameters_at(
        &mut self,
        instance: TypeId,
        signature: Node,
        keys: &[String],
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        self.charge_alias_walk(signature.parameters(ast).len());
        let parameters: Vec<Node> = signature
            .parameters(ast)
            .iter()
            .filter(|parameter| !crate::ast::is_this_parameter(ast, *parameter))
            .collect();
        if !self.checker.is_tuple_type(instance)
            || self.checker.get_type_arguments(instance).len() != parameters.len()
        {
            return None;
        }
        let last = parameters
            .last()
            .copied()
            .filter(|last| last.dot_dot_dot_token(ast).is_some());
        let mut at = Vec::new();
        for key in keys {
            match key.parse::<usize>() {
                Ok(index) => at.extend(parameters.get(index).copied().or(last)),
                Err(_) if key == "length" => {}
                Err(_) => return None,
            }
        }
        Some(at)
    }

    /// The type literal or interface of the script (of no type arguments)
    /// the type node `object` writes, whose members an indexed access reads
    /// by their keys.
    fn keyed_holder(&mut self, object: Node) -> Option<Node> {
        let ast = self.ast;
        let object = skip_parenthesized_types(ast, object);
        match object.kind(ast) {
            SyntaxKind::TypeLiteral => Some(object),
            SyntaxKind::TypeReference if object.type_arguments(ast).len() == 0 => {
                let symbol = self.symbol_at(object.type_name(ast));
                self.script_interface(symbol)
            }
            _ => None,
        }
    }

    /// [`Self::keyed_members`] of `holder`, found once per holder.
    fn keyed_of(&mut self, holder: Node) -> std::rc::Rc<FxHashMap<String, Keyed>> {
        if let Some(keyed) = self.alias_causes.operators.keyed.get(&holder) {
            return std::rc::Rc::clone(keyed);
        }
        let keyed = std::rc::Rc::new(self.keyed_members(holder));
        self.alias_causes
            .operators
            .keyed
            .insert(holder, std::rc::Rc::clone(&keyed));
        keyed
    }

    /// The members of the type literal or interface `holder` by the names
    /// written literally ([`Keyed`]), each member read charged once.
    fn keyed_members(&mut self, holder: Node) -> FxHashMap<String, Keyed> {
        let ast = self.ast;
        let members: Vec<Node> = if holder.kind(ast) == SyntaxKind::TypeLiteral {
            holder.members(ast).iter().collect()
        } else {
            self.interface_parts(holder)
        };
        self.charge_alias_walk(members.len());
        let mut keyed: FxHashMap<String, Keyed> = FxHashMap::default();
        for member in members {
            let Some(name) = literal_name(ast, member.name(ast)) else {
                continue;
            };
            let found = match member.kind(ast) {
                SyntaxKind::PropertySignature if member.type_(ast).is_some() => {
                    Keyed::Written(member.type_(ast))
                }
                SyntaxKind::MethodSignature => Keyed::Written(member),
                _ => Keyed::Unwritten,
            };
            keyed
                .entry(name)
                .and_modify(|seen| *seen = Keyed::Many)
                .or_insert(found);
        }
        keyed
    }
}

/// Which branch of a conditional type the checker takes, where nothing of
/// the script decides it ([`Lowerer::branch_of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecidedBranch {
    Taken(Node),
    /// Neither: distributed over `never`, it is `never`.
    Neither,
}

impl DecidedBranch {
    /// The branch taken.
    fn taken(self) -> Option<Node> {
        match self {
            DecidedBranch::Taken(branch) => Some(branch),
            DecidedBranch::Neither => None,
        }
    }
}

/// How the type parameters of a generic alias reach its body's result
/// ([`Lowerer::reaching_parameters`]).
#[derive(Clone, Debug, Default)]
pub(super) struct Reach {
    /// Whether each reaches it.
    reaching: Vec<bool>,
    /// Whether each reaches it whole somewhere (not only by its members,
    /// `T[P]` or `keyof T`), which keeps no member of its argument apart.
    whole: Vec<bool>,
    /// Whether the answer is fail-safe past a bound or a cycle (kept for
    /// no later use).
    capped: bool,
}

impl Reach {
    /// Whether the parameter at `index` reaches the result (one this
    /// answer has no entry of, fail-safe, does).
    fn reaches(&self, index: usize) -> bool {
        self.reaching.get(index).copied().unwrap_or(true)
    }

    /// Whether the parameter at `index` reaches it whole.
    fn is_whole(&self, index: usize) -> bool {
        self.whole.get(index).copied().unwrap_or(true)
    }

    /// Marks the parameter at `index` reaching, `whole` or by its members.
    fn mark(&mut self, index: usize, whole: bool) {
        if let Some(flag) = self.reaching.get_mut(index) {
            *flag = true;
        }
        if whole && let Some(flag) = self.whole.get_mut(index) {
            *flag = true;
        }
    }
}

/// A member a literal key selects ([`Lowerer::indexed_access_parts`]).
#[derive(Debug)]
pub(super) enum Keyed {
    /// Declared once, of this written type (a property's) or signature (a
    /// method's).
    Written(Node),
    /// Declared once, of no written type.
    Unwritten,
    /// Declared more than once (overloads, a merged member).
    Many,
}

/// The key the literal type node `node` writes: a string or numeric
/// literal's text.
fn literal_key(ast: &crate::ast::Ast, node: Node) -> Option<String> {
    if node.kind(ast) != SyntaxKind::LiteralType {
        return None;
    }
    let literal = node.literal(ast);
    matches!(
        literal.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
    )
    .then(|| literal.text(ast).to_string())
}

/// Whether the element `element` of a tuple type is a rest element
/// (`...T`, `...rest: T`).
fn is_rest_element(ast: &crate::ast::Ast, element: Node) -> bool {
    element.kind(ast) == SyntaxKind::RestType
        || (element.kind(ast) == SyntaxKind::NamedTupleMember
            && element.dot_dot_dot_token(ast).is_some())
}

/// `node` out of its parenthesized types.
pub(super) fn skip_parenthesized_types(ast: &crate::ast::Ast, mut node: Node) -> Node {
    while node.is_some() && node.kind(ast) == SyntaxKind::ParenthesizedType {
        node = node.type_(ast);
    }
    node
}

/// Whether the tuple type node `tuple` is of required elements alone (no
/// rest, optional or named element), whose length its type has.
fn is_of_required_elements(ast: &crate::ast::Ast, tuple: Node) -> bool {
    tuple.elements(ast).iter().all(|element| {
        !matches!(
            element.kind(ast),
            SyntaxKind::RestType | SyntaxKind::OptionalType | SyntaxKind::NamedTupleMember
        )
    })
}

/// Pushes onto `pending` the children of the type node `at` an `infer` of
/// the conditional around it may be declared in: a nested conditional's
/// extends type declares its own (TypeScript's scope), so its `infer`s are
/// none of the walk's, and the walk reads each node once however deep the
/// conditionals nest.
fn push_in_infer_scope(ast: &crate::ast::Ast, at: Node, pending: &mut Vec<Node>) {
    if at.kind(ast) == SyntaxKind::ConditionalType {
        pending.push(at.check_type(ast));
        pending.push(at.true_type(ast));
        pending.push(at.false_type(ast));
        return;
    }
    at.for_each_child(ast, |child| {
        pending.push(child);
        false
    });
}
