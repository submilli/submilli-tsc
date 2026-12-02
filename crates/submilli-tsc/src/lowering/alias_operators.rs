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
use super::script::Lowerer;
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags};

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
        if intrinsic && self.is_unlowered_string_mapping(node) {
            return Parts::Refused;
        }
        // (A body that applies another alias to the parameters, `type F<T>
        // = H<T>`: that application, of these arguments, I-535.)
        if !intrinsic
            && depth < MAX_ALIAS_DEPTH
            && let Some((inner, substituted)) = self.forwarded(&parameters, body, &arguments)
        {
            match self.applied_at(node, inner, substituted, depth.saturating_add(1)) {
                Parts::Applied {
                    arguments: written,
                    reaching,
                    deciding,
                    body,
                } => {
                    let mut all = arguments;
                    for each in written {
                        if !all.contains(&each) {
                            all.push(each);
                        }
                    }
                    return Parts::Applied {
                        arguments: all,
                        reaching,
                        deciding,
                        body,
                    };
                }
                Parts::Refused => return Parts::Refused,
                _ => {}
            }
        }
        // (`type F<T, K extends keyof T> = T[K]` of a literal key: the
        // members it names, I-535.)
        if let Some(reaching) = self.indexed_body_members(&parameters, body, &arguments) {
            return Parts::Applied {
                arguments,
                reaching,
                deciding: Vec::new(),
                body: None,
            };
        }
        // (A conditional body whose check type is a parameter its argument,
        // written of nothing of the script, decides: the branch the checker
        // takes, I-535.)
        let decided = self.decided_branch(&parameters, body, &arguments);
        let reach = match decided {
            Some(branch) => self.branch_reach(declaration, branch),
            None if intrinsic => Reach::default(),
            None => self.reaching_parameters(declaration, 0, true),
        };
        let mut reaching = Vec::new();
        // (A missing argument's default reaches as its parameter does, and
        // so do the parameters it names, `U = T`.)
        let mut through_defaults = vec![false; parameters.len()];
        for (index, parameter) in parameters.iter().enumerate().skip(arguments.len()) {
            let default = parameter.default_type(ast);
            if default.is_some() && reach.reaches(index) {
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
            if defaulted || (reach.reaches(index) && reach.is_whole(index)) {
                reaching.push(*argument);
            } else if reach.reaches(index) {
                reaching.extend(self.kept_members(node, *argument));
            }
        }
        let mut deciding = Vec::new();
        if body.kind(ast) == SyntaxKind::ConditionalType {
            // (A conditional body whose check type is a parameter: what its
            // extends type's `infer`s take of the argument, where the true
            // branch may be the instance.)
            let check = skip_parenthesized_types(ast, body.check_type(ast));
            if decided.is_none_or(|branch| branch == body.true_type(ast))
                && let Some(index) = self.parameter_index(&parameters, check)
                && let Some(argument) = arguments.get(index)
            {
                let used = self.infers_used(body);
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
            body: (!intrinsic && root.is_some()).then_some(root),
        }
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
        let symbol = self
            .checker
            .get_symbol_at_location(body.type_name(ast), true);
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

    /// Of the alias body `body` that is an indexed access of a parameter
    /// by a parameter (`T[K]`), where `K`'s argument is a literal key (or
    /// a union of them) and `T`'s a type literal or an interface of the
    /// script that writes each member it names: those members, and the
    /// key's argument.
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
        let object = self.parameter_index(
            parameters,
            skip_parenthesized_types(ast, body.object_type(ast)),
        )?;
        let index = self.parameter_index(
            parameters,
            skip_parenthesized_types(ast, body.index_type(ast)),
        )?;
        let (object, key) = (*arguments.get(object)?, *arguments.get(index)?);
        let keys = self.literal_keys(key)?;
        let holder = self.keyed_holder(object)?;
        let keyed = self.keyed_of(holder);
        let mut members = Vec::new();
        for name in keys {
            match keyed.get(&name) {
                Some(Keyed::Written(member)) => members.push(*member),
                _ => return None,
            }
        }
        members.push(key);
        Some(members)
    }

    /// The literal keys the type node `node` writes: a string or numeric
    /// literal type, or a union of them; `None` otherwise.
    fn literal_keys(&mut self, node: Node) -> Option<Vec<String>> {
        let ast = self.ast;
        let node = skip_parenthesized_types(ast, node);
        let members: Vec<Node> = if node.kind(ast) == SyntaxKind::UnionType {
            node.types(ast).nodes(ast).iter().collect()
        } else {
            vec![node]
        };
        self.charge_alias_walk(members.len());
        members
            .into_iter()
            .map(|member| literal_key(ast, skip_parenthesized_types(ast, member)))
            .collect()
    }

    /// Of the conditional alias body `body` whose check type is a
    /// parameter alone, the branch the checker takes for its argument
    /// among `arguments`, where neither the argument nor the extends type
    /// is written of anything of the script (a refused alias, a type that
    /// may write one, a value's type) or of a type variable, the extends
    /// type holds no `infer` and no parameter, and the argument is no
    /// union (which distributes), `any` or `never`: TypeScript's true
    /// branch where the argument is assignable to the extends type, its
    /// false branch otherwise (`getConditionalType` of types of no type
    /// variable). `None` otherwise.
    fn decided_branch(
        &mut self,
        parameters: &[Node],
        body: Node,
        arguments: &[Node],
    ) -> Option<Node> {
        let ast = self.ast;
        if body.kind(ast) != SyntaxKind::ConditionalType {
            return None;
        }
        let check = skip_parenthesized_types(ast, body.check_type(ast));
        let argument = *arguments.get(self.parameter_index(parameters, check)?)?;
        let extends = body.extends_type(ast);
        if !self.is_written_of_nothing_of_the_script(argument)
            || !self.is_written_of_nothing_of_the_script(extends)
            || self.holds_infer(extends)
            || !self.alias_parameters_named(parameters, extends).is_empty()
        {
            return None;
        }
        let checked = self.checker.get_type_from_type_node(argument);
        let pattern = self.checker.get_type_from_type_node(extends);
        if self.checker.could_contain_type_variables(checked)
            || self.checker.could_contain_type_variables(pattern)
            || self
                .checker
                .ty(checked)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::NEVER | TypeFlags::UNION)
        {
            return None;
        }
        Some(if self.checker.is_type_assignable_to(checked, pattern) {
            body.true_type(ast)
        } else {
            body.false_type(ast)
        })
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
                let symbol = self.checker.get_symbol_at_location(name, true);
                if self
                    .library
                    .script()
                    .is_some_and(|script| script.of_symbol(symbol).is_some())
                {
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
        let symbol = self
            .checker
            .get_symbol_at_location(node.type_name(ast), true);
        if symbol.is_nil() {
            return None;
        }
        parameters
            .iter()
            .position(|parameter| self.checker.get_symbol_of_declaration(*parameter) == symbol)
    }

    /// The indexes of the type parameters of `parameters` that the type
    /// node `node` names, each node read charged.
    fn alias_parameters_named(&mut self, parameters: &[Node], node: Node) -> Vec<usize> {
        let ast = self.ast;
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
                    let symbol = self
                        .checker
                        .get_symbol_at_location(node.type_name(ast), true);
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
                        let used = self.infers_used(node);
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
        let symbol = self
            .checker
            .get_symbol_at_location(index.type_name(ast), true);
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
    /// by a member of the literal), the members kept; else the argument.
    fn kept_members(&mut self, application: Node, argument: Node) -> Vec<Node> {
        let ast = self.ast;
        let literal = skip_parenthesized_types(ast, argument);
        if literal.kind(ast) != SyntaxKind::TypeLiteral {
            return vec![argument];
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

    /// The parts of the conditional type `node`: all its parts decide it,
    /// its branches (and what an `infer` of its extends type takes of its
    /// check type) reach it; a branch that is a written `any` is left to
    /// its own type's `any`.
    pub(super) fn conditional_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let check = node.check_type(ast);
        let extends = node.extends_type(ast);
        let mut branches = Vec::new();
        let mut any_branch = false;
        for branch in [node.true_type(ast), node.false_type(ast)] {
            if skip_parenthesized_types(ast, branch).kind(ast) == SyntaxKind::AnyKeyword {
                any_branch = true;
            } else {
                branches.push(branch);
            }
        }
        let used = self.infers_used(node);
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
            let pattern = skip_parenthesized_types(ast, pattern);
            let checked = skip_parenthesized_types(ast, checked);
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
                    if element.kind(ast) == SyntaxKind::RestType
                        || (element.kind(ast) == SyntaxKind::NamedTupleMember
                            && element.dot_dot_dot_token(ast).is_some())
                    {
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
        // (A checked parameter of no written type pairs with nothing.)
        pairs.retain(|(_, checked)| checked.is_some());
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
            let name = member.name(ast);
            let named = name.is_some()
                && matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
                );
            // (A name declared twice, an overload: of no pair.)
            if named
                && by_name
                    .insert(name.text(ast).to_string(), *member)
                    .is_some()
            {
                by_name.remove(name.text(ast));
            }
        }
        let mut pairs = Vec::new();
        for member in pattern.members(ast).iter() {
            if !self.holds_infer(member) {
                continue;
            }
            let name = member.name(ast);
            if name.is_nil() {
                return None;
            }
            let taken = *by_name.get(name.text(ast))?;
            match (member.kind(ast), taken.kind(ast)) {
                (SyntaxKind::PropertySignature, SyntaxKind::PropertySignature) => {
                    if taken.type_(ast).is_some() {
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
        let left = self
            .checker
            .get_symbol_at_location(left.type_name(ast), true);
        let right = self
            .checker
            .get_symbol_at_location(right.type_name(ast), true);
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
    /// charged; past the budget, all of them.
    pub(super) fn infers_used(&mut self, node: Node) -> FxHashSet<SymbolId> {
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
                let symbol = self.checker.get_symbol_at_location(at.type_name(ast), true);
                if declared.contains(&symbol) {
                    used.insert(symbol);
                    if used.len() == declared.len() {
                        return used;
                    }
                }
            }
            at.for_each_child(ast, |child| {
                pending.push_back(child);
                false
            });
        }
        used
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

    /// The parts of the indexed access type `node`: of a literal key into
    /// a type literal or an interface of the script, the member's type and
    /// the key; into an application of a generic alias, that application's
    /// parts, of the instance's member at the key where the instance keeps
    /// the argument's members apart (I-535); else its object and index
    /// types.
    pub(super) fn indexed_access_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let object = skip_parenthesized_types(ast, node.object_type(ast));
        let index = skip_parenthesized_types(ast, node.index_type(ast));
        let Some(key) = literal_key(ast, index) else {
            return Parts::Built(self.type_parts(node));
        };
        if object.kind(ast) == SyntaxKind::TypeReference && object.type_arguments(ast).len() > 0 {
            let symbol = self
                .checker
                .get_symbol_at_location(object.type_name(ast), true);
            if self.applied_alias(symbol).is_some() {
                let arguments: Vec<Node> = object.type_arguments(ast).iter().collect();
                if let Parts::Applied {
                    arguments,
                    reaching,
                    deciding,
                    body,
                } = self.application_parts(object, symbol, arguments)
                {
                    // (A member the instance keeps apart is read at its key
                    // alone; an argument it takes whole stays, and so does a
                    // member of no written name, `["b"]`, which may be the
                    // key's: fail-safe.)
                    let reaching = reaching
                        .into_iter()
                        .filter(|part| {
                            !matches!(
                                part.kind(ast),
                                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature
                            ) || written_name(ast, part.name(ast))
                                .is_none_or(|name| name == key.as_str())
                        })
                        .collect();
                    return Parts::Applied {
                        arguments,
                        reaching,
                        deciding,
                        body,
                    };
                }
            }
            return Parts::Built(self.type_parts(node));
        }
        let Some(holder) = self.keyed_holder(object) else {
            return Parts::Built(self.type_parts(node));
        };
        let keyed = self.keyed_of(holder);
        match keyed.get(&key) {
            Some(Keyed::Written(member)) => Parts::Built(vec![*member, node.index_type(ast)]),
            // (A second declaration of the name, a method's overloads or a
            // merged member: of its own type, a set of signatures the
            // lowering may have no form for whatever their parts are.)
            Some(Keyed::Many) => Parts::Own,
            Some(Keyed::Unwritten) | None => Parts::Built(self.type_parts(node)),
        }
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
                let symbol = self
                    .checker
                    .get_symbol_at_location(object.type_name(ast), true);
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
            let name = member.name(ast);
            let named = name.is_some()
                && matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
                );
            if !named {
                continue;
            }
            let found = match member.kind(ast) {
                SyntaxKind::PropertySignature if member.type_(ast).is_some() => {
                    Keyed::Written(member.type_(ast))
                }
                SyntaxKind::MethodSignature => Keyed::Written(member),
                _ => Keyed::Unwritten,
            };
            keyed
                .entry(name.text(ast).to_string())
                .and_modify(|seen| *seen = Keyed::Many)
                .or_insert(found);
        }
        keyed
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

/// The name `name` of a member where it is written literally (an
/// identifier, a string or a numeric literal).
fn written_name(ast: &crate::ast::Ast, name: Node) -> Option<String> {
    (name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
        ))
    .then(|| name.text(ast).to_string())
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
