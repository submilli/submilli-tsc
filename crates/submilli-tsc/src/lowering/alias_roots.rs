//! The uses rooted at a refused alias (I-456, I-482): a type outside the
//! subset written through an alias of the script whose declaration was
//! refused (`x: S` of a `type S = symbol`, `S[]`, a cast `as S`) is the
//! alias's type, whose refusal is its root, though the checker labels no
//! such type with the alias (an intrinsic, an array or a union it builds
//! at the use). The use is the alias's only where the alias is its whole
//! cause: what stays refused once the alias is fixed is refused for itself
//! too (`S | symbol` is `number | symbol` of a `type S = number`).
//!
//! - **Where the type is written.** A use's type is followed to where it
//!   is written ([`Lowerer::is_rooted_at_refused_alias`]): a type node, a
//!   cast's type, a call's type arguments or the return type its
//!   signature's declaration writes, a read's declaration (its annotation,
//!   or a variable's or a parameter's initializer), a closure's written
//!   parameter and return types, the parts of a literal and of an `&&`,
//!   `||` or `??`. A read or a call of an instance (a member of a generic
//!   type, a generic signature) is not followed: the declaration writes
//!   the type before its instantiation.
//! - **Parts.** A type built of its parts (a union, an intersection, an
//!   array, a tuple of no rest element, an object type of members and one
//!   call signature at most, a function type of no `this`, an application
//!   of an interface or a class, a literal of values) is the alias's where
//!   a part is, and refused for itself where another part is (asked of the
//!   part's own type, with the lowering's question); where no part is the
//!   alias's, its own type decides. A type an alias or an operator builds
//!   of a part (`keyof S`, `S["k"]`, `Partial<{ a: S }>`, a conditional
//!   or mapped type) is the alias's where a part is, as before (I-456),
//!   where the use writes it; met through a value (a cast's type in a
//!   literal, a declaration's annotation) it is refused for itself too, as
//!   the base refused such a value, since what the operator makes of the
//!   part is not the walk's to tell. Any other (a tuple of a rest
//!   element, a constructor type, an object type of a construct signature
//!   or of a call signature beside members, a `this` parameter: no
//!   lowering whatever their parts are) is asked of its own type.
//! - **When.** The walk asks the lowering only where its answers are
//!   kept: once the script's types are declared, and out of a generic
//!   signature's names and a higher-order call's instance (whose answers
//!   are theirs). While the types are declared, a build's reading of a
//!   failure (left to an alias it has not reached, `leave_to_alias`, or its
//!   own) depends on what it met before, and a question asked then would
//!   change it; anywhere nothing is kept, a question would cost its type
//!   at each use. There the base's rule decides (a use of a type that
//!   writes a refused alias anywhere is the alias's, I-456; I-526 records
//!   what it hides), or the walk where it finds every part the alias's
//!   (`typeof s` of a cast to `S`), asking nothing (a part not the alias's
//!   counted refused for itself) and keeping nothing. A composite that
//!   writes a type parameter by its name (`T[]` of a generic function
//!   type's `T`) is decided by its parts: its own type has no answer out
//!   of their scope.
//! - **Bounds.** Each node met is weighed once for the whole lowering
//!   ([`AliasCauses`]); a node met again inside itself (a circular
//!   `typeof`) adds nothing to the type it is met in, which is what its
//!   other parts make. All walks of a lowering together enter at most
//!   [`WALK_BUDGET`] nodes: past it a use is refused for itself, as the
//!   base refused a value (fail-safe, no root hidden).

use rustc_hash::{FxHashMap, FxHashSet};

use super::declarations::DeclarationKind;
use super::script::Lowerer;
use super::types::Outside;
use crate::ast::is_type_node;
use crate::prelude::{ElementFlags, Node, SyntaxKind, TypeData, TypeId};

/// What makes a use's type refused, as far as a refused alias goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cause {
    /// It is, or holds, a type written through a refused alias.
    alias: bool,
    /// It holds a part refused for itself, which fixing the alias leaves
    /// refused.
    own: bool,
    /// It holds a type parameter written by its name, which the lowering
    /// writes only in its scope: a question of its type has no answer
    /// elsewhere, so its parts decide it.
    generic: bool,
}

/// How many nodes the walks of one lowering enter at most, together.
const WALK_BUDGET: usize = 1 << 20;

/// The [`Cause`] of each node weighed once the script's types are
/// declared, by the node and whether a value led to it, for every later
/// use: then nothing it is made of changes (the aliases' refusals, the
/// checker's types, the lowering's answers outside a higher-order call's
/// instance or a generic signature's names, where nothing is kept), but
/// an alias the lowering declares later (none it reads as a refused one
/// yet, a use reported as at the base). A walk that met a node again
/// inside itself keeps nothing: what it found of the nodes of the cycle
/// depends on where it entered it. And the nodes all walks entered so far
/// ([`WALK_BUDGET`]).
#[derive(Debug, Default)]
pub(super) struct AliasCauses {
    weighed: FxHashMap<(Node, bool, bool), Cause>,
    /// The answers of the walks that ask nothing (whether a use reaches a
    /// refused alias), kept once the script's types are declared: they
    /// depend on no question, so on no instance or names.
    reached: FxHashMap<(Node, bool, bool), Cause>,
    /// Whether the lowering refuses each type asked of for itself
    /// (`own_cause`), kept as the causes are.
    own_by_type: FxHashMap<TypeId, bool>,
    /// Whether each object type of the checker's is one the lowering has
    /// no form for whatever its parts are (`is_callable_object`'s
    /// question of the checker alone, kept for the whole lowering).
    callable_by_type: FxHashMap<TypeId, bool>,
    settled: bool,
    entered: usize,
    /// Whether the walk asks the lowering of the parts' types (off while
    /// it looks for an alias alone).
    asking: bool,
}

impl AliasCauses {
    /// The script's types are declared: what is weighed from now on is
    /// kept.
    pub(super) fn settle(&mut self) {
        self.settled = true;
        self.asking = true;
    }
}

/// How a node's [`Cause`] is made of what it is written of.
enum Parts {
    /// A reference to a refused alias of no type parameters.
    Alias,
    /// A reference to a type parameter: no part of its own.
    TypeParameter,
    /// A type or a value whose type is made of these parts: the alias's
    /// where one is, refused for itself where one is; where none is the
    /// alias's, the node's own type decides.
    Made(Vec<Node>),
    /// A type an operator builds of these parts: the alias's where one is;
    /// otherwise the node's own type decides.
    Built(Vec<Node>),
    /// A part of a type of no type of its own (a member of a type
    /// literal, a parameter or a type parameter of a signature): of these
    /// parts alone.
    Of(Vec<Node>),
    /// Anything else: its own type decides.
    Own,
}

/// A step of the walk.
/// Each with whether a value led to the node (a part of a value that is
/// not the use itself).
enum Visit {
    /// Find the node's parts and weigh them first.
    Enter(Node, bool),
    /// Weigh the node of these parts, each weighed before.
    Exit(Node, bool, Parts),
}

impl Lowerer<'_, '_> {
    /// Whether the refusal of `node` for its type is rooted at an alias of
    /// the script whose declaration was refused, and at nothing of its own
    /// (the module documentation). An application of a generic alias is
    /// no such use (its instance is the checker's, which the alias's
    /// refusal need not be the cause of).
    pub(super) fn is_rooted_at_refused_alias(&mut self, node: Node) -> bool {
        if self.library.script().is_none() {
            return false;
        }
        // (While the script's types are declared, the base's rule, or the
        // walk where it finds the alias the whole cause with no question
        // asked: every part the alias's.)
        if !self.keeps_answers() && self.writes_refused_alias(node) {
            return true;
        }
        // Whether the use reaches a refused alias at all is asked first,
        // with no question of the lowering's: a use of none is no alias's,
        // whatever its parts are.
        self.alias_causes.asking = false;
        let reached = self.cause_of(node);
        self.alias_causes.asking = true;
        let cause = if reached.alias && self.keeps_answers() {
            self.cause_of(node)
        } else {
            reached
        };
        // (Past the walks' budget, the base's rule.)
        if self.alias_causes.entered >= WALK_BUDGET {
            return self.writes_refused_alias(node);
        }
        cause.alias && !cause.own
    }

    /// The [`Cause`] of `root`'s type: a work list in post-order, each
    /// node weighed once; refused for itself past the walks' budget.
    fn cause_of(&mut self, root: Node) -> Cause {
        // (Past the budget, refused for itself: the caller's base rule
        // decides then.)
        const PAST_BUDGET: Cause = Cause {
            alias: false,
            own: true,
            generic: false,
        };
        let asking = self.alias_causes.asking && self.keeps_answers();
        if let Some(cause) = self.kept_cause((root, false, true), asking) {
            return cause;
        }
        let mut weighed: FxHashMap<(Node, bool, bool), Cause> = FxHashMap::default();
        let mut pending = vec![Visit::Enter(root, false)];
        // The nodes entered and not weighed yet: one met again inside
        // itself (a circular initializer or `typeof`) adds nothing to the
        // causes of the type it is met in.
        let mut entered: FxHashSet<(Node, bool, bool)> = FxHashSet::default();
        let mut circular = false;
        while let Some(visit) = pending.pop() {
            match visit {
                Visit::Enter(node, valued) => {
                    let key = (node, valued, node == root);
                    if weighed.contains_key(&key) {
                        continue;
                    }
                    if let Some(cause) = self.kept_cause(key, asking) {
                        weighed.insert(key, cause);
                        continue;
                    }
                    if !entered.insert(key) {
                        circular = true;
                        continue;
                    }
                    if self.alias_causes.entered >= WALK_BUDGET {
                        return PAST_BUDGET;
                    }
                    // (The node, and each member or child its parts are
                    // found among, are charged: `parts_of` reads no more.)
                    let read = self.read_children(node);
                    self.alias_causes.entered = self
                        .alias_causes
                        .entered
                        .saturating_add(1)
                        .saturating_add(read);
                    let parts = self.parts_of(node);
                    let inner: Vec<Node> = match &parts {
                        Parts::Made(inner) | Parts::Built(inner) | Parts::Of(inner) => {
                            inner.clone()
                        }
                        Parts::Alias | Parts::TypeParameter | Parts::Own => Vec::new(),
                    };
                    // (A part of a value that is not the use is led to by a
                    // value.)
                    let inner_valued = valued || (node != root && self.is_value(node));
                    pending.push(Visit::Exit(node, valued, parts));
                    pending.extend(
                        inner
                            .into_iter()
                            .rev()
                            .map(|part| Visit::Enter(part, inner_valued)),
                    );
                }
                Visit::Exit(node, valued, parts) => {
                    let inner_valued = valued || (node != root && self.is_value(node));
                    // (A part not weighed yet is a node met again inside
                    // itself: the type being weighed, whose causes are those
                    // of its other parts.)
                    let of = |part: &Node| {
                        weighed
                            .get(&(*part, inner_valued, *part == root))
                            .copied()
                            .unwrap_or_default()
                    };
                    let alias = |inner: &[Node]| inner.iter().any(|part| of(part).alias);
                    let own = |inner: &[Node]| inner.iter().any(|part| of(part).own);
                    let generic = |inner: &[Node]| inner.iter().any(|part| of(part).generic);
                    let cause = match parts {
                        Parts::Alias => Cause {
                            alias: true,
                            ..Cause::default()
                        },
                        Parts::TypeParameter => Cause {
                            generic: true,
                            ..Cause::default()
                        },
                        Parts::Made(inner) => {
                            if alias(&inner) || generic(&inner) {
                                Cause {
                                    alias: alias(&inner),
                                    own: own(&inner),
                                    generic: generic(&inner),
                                }
                            } else {
                                self.own_cause(node)
                            }
                        }
                        // (Met through a value, refused for itself too.)
                        Parts::Built(inner) => {
                            if alias(&inner) {
                                Cause {
                                    alias: true,
                                    own: valued,
                                    generic: generic(&inner),
                                }
                            } else if generic(&inner) && !self.is_resolved_conditional(node) {
                                Cause {
                                    alias: false,
                                    own: own(&inner),
                                    generic: true,
                                }
                            } else {
                                self.own_cause(node)
                            }
                        }
                        Parts::Of(inner) => Cause {
                            alias: alias(&inner),
                            own: own(&inner),
                            generic: generic(&inner),
                        },
                        Parts::Own => self.own_cause(node),
                    };
                    let key = (node, valued, node == root);
                    entered.remove(&key);
                    weighed.insert(key, cause);
                }
            }
        }
        let cause = weighed
            .get(&(root, false, true))
            .copied()
            .unwrap_or_default();
        // (Nothing is kept of a walk at a higher-order call's instance or
        // under a generic signature's names, whose answers are theirs.)
        if !circular && asking {
            self.alias_causes.weighed.extend(weighed);
        } else if !circular && self.alias_causes.settled {
            self.alias_causes.reached.extend(weighed);
        }
        cause
    }

    /// Whether the type operator `node` is a conditional type the checker
    /// resolved to a type of no type variable (`P extends { k: infer U } ?
    /// U : never` of a `P` of no type parameter, whose `U` is bound inside
    /// it): its own type has an answer, which decides it.
    fn is_resolved_conditional(&mut self, node: Node) -> bool {
        if node.kind(self.ast) != SyntaxKind::ConditionalType {
            return false;
        }
        let ty = self.checker.get_type_from_type_node(node);
        !self.checker.could_contain_type_variables(ty)
    }

    /// A kept answer for `key`: of a walk that asked, where this one asks;
    /// where it asks nothing, of either (a walk that asked found the same
    /// alias).
    fn kept_cause(&self, key: (Node, bool, bool), asking: bool) -> Option<Cause> {
        let causes = &self.alias_causes;
        if asking {
            causes.weighed.get(&key).copied()
        } else {
            causes
                .reached
                .get(&key)
                .or_else(|| causes.weighed.get(&key))
                .copied()
        }
    }

    /// Whether answers are kept for later walks: once the script's types
    /// are declared, out of a higher-order call's instance and a generic
    /// signature's names, whose answers are theirs.
    fn keeps_answers(&self) -> bool {
        self.alias_causes.settled
            && self.instance_mapper.is_none()
            && self.renamed_type_parameters.is_empty()
    }

    /// Whether `node` is a value (no type node, nor a part of one).
    fn is_value(&self, node: Node) -> bool {
        !is_type_node(self.ast, node)
            && !matches!(
                node.kind(self.ast),
                SyntaxKind::Parameter
                    | SyntaxKind::PropertySignature
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
                    | SyntaxKind::CallSignature
                    | SyntaxKind::ConstructSignature
                    | SyntaxKind::IndexSignature
                    | SyntaxKind::TypeParameter
            )
    }

    /// The [`Cause`] of `node` by its own type, with no alias: refused for
    /// itself where the lowering has none of it for a reason of its own
    /// (outside the subset, unsupplied, circular), not where it names a
    /// refused declaration of the script, which is that declaration's.
    /// A type node is of the checker's type from it; an expression of the
    /// type the check recorded (refused for itself where it has none).
    fn own_cause(&mut self, node: Node) -> Cause {
        // (Where answers are not kept, while the script's types are
        // declared, inside a generic signature's names or at a higher-order
        // call's instance, no question is asked: a part not the alias's is
        // refused for itself, fail-safe.)
        if !self.keeps_answers() || !self.alias_causes.asking {
            return Cause {
                alias: false,
                own: true,
                generic: false,
            };
        }
        let ty: Option<TypeId> = if is_type_node(self.ast, node) {
            Some(self.checker.get_type_from_type_node(node))
        } else {
            self.expression_facts(node).map(|facts| facts.ty)
        };
        let Some(ty) = ty else {
            return Cause {
                alias: false,
                own: true,
                generic: false,
            };
        };
        // (Asked once per type, of the memo with no copy made.)
        if let Some(own) = self.alias_causes.own_by_type.get(&ty) {
            return Cause {
                alias: false,
                own: *own,
                generic: false,
            };
        }
        let own = match self.lowers(ty) {
            Ok(true) => false,
            Ok(false) => self.kept_outside(ty) != Outside::ScriptDeclaration,
            Err(_) => true,
        };
        self.alias_causes.own_by_type.insert(ty, own);
        Cause {
            alias: false,
            own,
            generic: false,
        }
    }

    /// What `node`'s type is written of ([`Parts`]).
    fn parts_of(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        match node.kind(ast) {
            // A type node.
            SyntaxKind::TypeReference => {
                if self.is_refused_alias_reference(node) {
                    return Parts::Alias;
                }
                // A type parameter is no part of its own: the lowering
                // writes it by its name where it is in scope, which a
                // question asked of its type alone is not.
                let ty = self.checker.get_type_from_type_node(node);
                if self
                    .checker
                    .ty(ty)
                    .flags
                    .intersects(crate::prelude::TypeFlags::TYPE_PARAMETER)
                {
                    return Parts::TypeParameter;
                }
                // An application of a generic interface or class is of its
                // type arguments; of a generic alias, a type the alias
                // builds of them (`Partial<{ a: S }>`, `Pick<…>`, a
                // conditional alias).
                let arguments: Vec<Node> = node.type_arguments(ast).iter().collect();
                if arguments.is_empty() {
                    return Parts::Own;
                }
                let symbol = self
                    .checker
                    .get_symbol_at_location(node.type_name(ast), true);
                let of_alias = !symbol.is_nil()
                    && self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::TYPE_ALIAS);
                if of_alias {
                    Parts::Built(arguments)
                } else {
                    Parts::Made(arguments)
                }
            }
            // (A tuple of a rest element, `[S, ...number[]]`, and a
            // constructor type are of no lowering whatever their parts
            // are: their own types decide, below.)
            SyntaxKind::TupleType if !self.has_rest_element(node) => {
                Parts::Made(self.type_parts(node))
            }
            // (An object type of a construct signature, or of a call
            // signature beside members, likewise.)
            SyntaxKind::TypeLiteral if !self.is_callable_object(node) => {
                Parts::Made(self.type_parts(node))
            }
            SyntaxKind::UnionType
            | SyntaxKind::ArrayType
            | SyntaxKind::ParenthesizedType
            | SyntaxKind::OptionalType
            | SyntaxKind::RestType
            | SyntaxKind::NamedTupleMember
            | SyntaxKind::FunctionType => Parts::Made(self.type_parts(node)),
            SyntaxKind::TypeParameter => Parts::Of(self.type_parts(node)),
            SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::ReadonlyKeyword => {
                Parts::Made(self.type_parts(node))
            }
            // A declaration refused for its type (a class's property, a
            // variable): of its annotation, or of its initializer where it
            // has none.
            SyntaxKind::PropertyDeclaration | SyntaxKind::VariableDeclaration => {
                let annotation = node.type_(ast);
                let initializer = node.initializer(ast);
                if annotation.is_some() {
                    Parts::Of(vec![annotation])
                } else if initializer.is_some() {
                    Parts::Of(vec![initializer])
                } else {
                    Parts::Own
                }
            }
            // A `this` parameter (O-60) is refused for itself.
            SyntaxKind::Parameter if crate::ast::is_this_parameter(ast, node) => Parts::Own,
            // The members of a type literal and the parameters of a
            // signature: of the type each writes, refused for itself where
            // it writes none (an implicit `any`).
            // (A set accessor's type is its parameter's.)
            SyntaxKind::SetAccessor => Parts::Of(self.type_parts(node)),
            SyntaxKind::Parameter
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature => {
                if node.type_(ast).is_some() {
                    Parts::Of(self.type_parts(node))
                } else if node.kind(ast) == SyntaxKind::Parameter && node.initializer(ast).is_some()
                {
                    // (A parameter of no written type is of its default's.)
                    Parts::Of(vec![node.initializer(ast)])
                } else {
                    Parts::Own
                }
            }
            // `infer U` declares a type parameter: no part of its own.
            SyntaxKind::InferType => Parts::TypeParameter,
            // A type predicate is of the type it asserts (`y is symbol`).
            SyntaxKind::TypePredicate => Parts::Of(self.type_parts(node)),
            // (An intersection's parts are not its members: the
            // checker's intersection of them is, `{ a: S } & { toString<T>():
            // string }` one the lowering takes whole.)
            SyntaxKind::IntersectionType
            | SyntaxKind::TypeOperator
            | SyntaxKind::IndexedAccessType
            | SyntaxKind::ConditionalType
            | SyntaxKind::MappedType
            | SyntaxKind::TemplateLiteralType
            | SyntaxKind::TemplateLiteralTypeSpan => Parts::Built(self.type_parts(node)),
            // `typeof v`: of where `v`'s type is written.
            SyntaxKind::TypeQuery => {
                let name = node.expr_name(ast);
                if name.kind(ast) != SyntaxKind::Identifier || node.type_arguments(ast).len() > 0 {
                    return Parts::Own;
                }
                let symbol = self.checker.get_symbol_at_location(name, true);
                self.declared_parts(symbol)
            }
            // A value.
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => Parts::Made(vec![node.expression(ast)]),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if crate::ast::is_const_assertion(ast, node) {
                    Parts::Made(vec![node.expression(ast)])
                } else {
                    Parts::Made(vec![node.type_(ast)])
                }
            }
            SyntaxKind::ConditionalExpression => {
                Parts::Made(vec![node.when_true(ast), node.when_false(ast)])
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                ) =>
            {
                Parts::Made(vec![node.left(ast), node.right(ast)])
            }
            // A closure of a written return type: of its written types (a
            // parameter of none is refused for itself, above).
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                if node.type_(ast).is_some() =>
            {
                Parts::Made(self.type_parts(node))
            }
            SyntaxKind::ArrayLiteralExpression => {
                let mut parts = Vec::new();
                for element in node.elements(ast).iter() {
                    match element.kind(ast) {
                        SyntaxKind::SpreadElement => parts.push(element.expression(ast)),
                        SyntaxKind::OmittedExpression => return Parts::Own,
                        _ => parts.push(element),
                    }
                }
                Parts::Made(parts)
            }
            SyntaxKind::ObjectLiteralExpression => {
                let mut parts = Vec::new();
                for member in node.properties(ast).iter() {
                    match member.kind(ast) {
                        SyntaxKind::PropertyAssignment => parts.push(member.initializer(ast)),
                        SyntaxKind::ShorthandPropertyAssignment
                            if member.object_assignment_initializer(ast).is_nil() =>
                        {
                            parts.push(member.name(ast));
                        }
                        SyntaxKind::SpreadAssignment => parts.push(member.expression(ast)),
                        // (A method or an accessor: its type is the
                        // literal's to tell.)
                        _ => return Parts::Own,
                    }
                }
                Parts::Made(parts)
            }
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => {
                match self.expression_facts(node).and_then(|facts| facts.symbol) {
                    Some(symbol) => self.declared_parts(symbol),
                    None => Parts::Own,
                }
            }
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression => self.call_parts(node),
            _ => Parts::Own,
        }
    }

    /// How many members, elements or children `parts_of` reads to find
    /// `node`'s parts (the walk's budget charges them).
    fn read_children(&self, node: Node) -> usize {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => node.properties(ast).len(),
            SyntaxKind::ArrayLiteralExpression => node.elements(ast).len(),
            SyntaxKind::TypeLiteral => node.members(ast).len().saturating_mul(2),
            _ => {
                let mut children = 0usize;
                node.for_each_child(ast, |_| {
                    children = children.saturating_add(1);
                    false
                });
                children
            }
        }
    }

    /// Whether the checker's tuple of the tuple type `node` has a rest or
    /// a variadic element (`[S, ...number[]]`, `[...T]`), which the
    /// lowering has no tuple for (`structures`); a spread of a tuple of
    /// fixed elements (`[...T0, ...T0]`) is none.
    fn has_rest_element(&mut self, node: Node) -> bool {
        let ty = self.checker.get_type_from_type_node(node);
        let target = match &self.checker.ty(ty).data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => return false,
        };
        match &self.checker.ty(target).data {
            TypeData::Tuple(tuple) => tuple.element_infos.iter().any(|info| {
                info.flags
                    .intersects(ElementFlags::REST | ElementFlags::VARIADIC)
            }),
            _ => false,
        }
    }

    /// Whether the type literal `node` has a construct signature, a call
    /// signature beside other members, or a generic member the runtime
    /// calls itself (`toString`, `valueOf`, D-339, `structures`'
    /// `calls_a_generic_member_implicitly`): an object
    /// type the lowering has no form for whatever its parts are (a function
    /// type is one call signature alone).
    fn is_callable_object(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let members = node.members(ast);
        let calls = members
            .iter()
            .filter(|member| member.kind(ast) == SyntaxKind::CallSignature)
            .count();
        // (The lowering's own criterion, of the checker's type, asked once
        // per type.)
        let ty = self.checker.get_type_from_type_node(node);
        let implicit_generic = match self.alias_causes.callable_by_type.get(&ty) {
            Some(answer) => *answer,
            None => {
                let answer = self.calls_a_generic_member_implicitly(ty);
                self.alias_causes.callable_by_type.insert(ty, answer);
                answer
            }
        };
        members
            .iter()
            .any(|member| member.kind(ast) == SyntaxKind::ConstructSignature)
            || (calls > 0 && members.len() > 1)
            || implicit_generic
    }

    /// The type nodes `node` is written of: its children that are type
    /// nodes, members or parameters of signatures, or type parameters.
    fn type_parts(&self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut parts = Vec::new();
        node.for_each_child(ast, |child| {
            if is_type_node(ast, child)
                || matches!(
                    child.kind(ast),
                    SyntaxKind::Parameter
                        | SyntaxKind::PropertySignature
                        | SyntaxKind::MethodSignature
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                        | SyntaxKind::CallSignature
                        | SyntaxKind::ConstructSignature
                        | SyntaxKind::IndexSignature
                        | SyntaxKind::TypeParameter
                )
            {
                parts.push(child);
            }
            false
        });
        parts
    }

    /// Where the type of a read of `symbol` is written: its declaration's
    /// annotation, or a variable's or a parameter's initializer where it
    /// has none; only of
    /// the declaration's own symbol, not an instance's (a member of a
    /// generic type read at its type arguments).
    fn declared_parts(&mut self, symbol: crate::prelude::SymbolId) -> Parts {
        let ast = self.ast;
        if symbol.is_nil() {
            return Parts::Own;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || self.checker.get_symbol_of_declaration(declaration) != symbol {
            return Parts::Own;
        }
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => {
                let annotation = declaration.type_(ast);
                if annotation.is_some() {
                    return Parts::Made(vec![annotation]);
                }
                let initializer = declaration.initializer(ast);
                if matches!(
                    declaration.kind(ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                ) && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
                    && initializer.is_some()
                {
                    Parts::Made(vec![initializer])
                } else {
                    Parts::Own
                }
            }
            _ => Parts::Own,
        }
    }

    /// Where the type of the call `node` is written: its type arguments,
    /// where it writes them (`new Map<string, S>()`); else the return
    /// type its signature's declaration writes, of a signature that is no
    /// instance (no type parameters, and the declaration's own).
    fn call_parts(&mut self, node: Node) -> Parts {
        let ast = self.ast;
        let arguments: Vec<Node> = node.type_arguments(ast).iter().collect();
        if !arguments.is_empty() {
            return Parts::Made(arguments);
        }
        let Some(signature) = self
            .expression_facts(node)
            .and_then(|facts| facts.signature)
        else {
            return Parts::Own;
        };
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil()
            || !self.checker.sig(signature).type_parameters.is_empty()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::FunctionDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::FunctionExpression
                    | SyntaxKind::ArrowFunction
                    | SyntaxKind::CallSignature
                    | SyntaxKind::FunctionType
            )
            || self.checker.get_signature_from_declaration(declaration) != signature
        {
            return Parts::Own;
        }
        let returned = declaration.type_(ast);
        if returned.is_some() {
            Parts::Made(vec![returned])
        } else {
            Parts::Own
        }
    }

    /// Whether the type `node` writes names an alias of the script whose
    /// declaration was refused anywhere in it (I-456), the base's rule,
    /// while the script's types are declared, where the walk asks no
    /// question of the lowering's (its answers then depend on what the
    /// build met before): of a cast or a `satisfies`, the type it writes;
    /// of a call or a `new`, its type arguments; any other node that is no
    /// type writes none. Bounded by the size of the types written.
    fn writes_refused_alias(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending: Vec<Node> = match node.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => vec![node.type_(ast)],
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression => node.type_arguments(ast).iter().collect(),
            _ if is_type_node(ast, node) => vec![node],
            _ => return false,
        };
        pending.retain(|written| !written.is_nil());
        while let Some(written) = pending.pop() {
            if written.kind(ast) == SyntaxKind::TypeReference
                && self.is_refused_alias_reference(written)
            {
                return true;
            }
            written.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether the type reference `node` names an alias of the script, of
    /// no type parameters, whose declaration was refused (I-456). (Of an
    /// alias that declares type parameters, a reference is an
    /// application, of the checker's instance, which the alias's refusal
    /// need not be the cause of: `First<[symbol, string]>` of a
    /// conditional `First` is `symbol`, and so is `G` of a `G<T =
    /// symbol>`. One a function's block declares is read at the
    /// function's own type parameters: its body.)
    fn is_refused_alias_reference(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let symbol = self
            .checker
            .get_symbol_at_location(node.type_name(ast), true);
        self.library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_some_and(|script_type| {
                script_type.kind() == DeclarationKind::Alias
                    && script_type.is_refused()
                    && script_type.declaration.type_parameters(ast).is_empty()
            })
    }
}
