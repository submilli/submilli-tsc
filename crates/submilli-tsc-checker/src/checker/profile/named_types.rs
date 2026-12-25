//! What the types that a type node names, or that a type is made of, would
//! ask the checker for: which of the program's members and expressions
//! (`stated_types`, D-1009).
//!
//! TypeScript types a member of no annotation by its initializer or its
//! body, once it is asked for. A question asked while a read is typed must
//! ask for none, as the member's type may ask for that read: the checker
//! then calls a valid program circular. A type node by itself asks for none
//! but by a `typeof`; an operation on types may ask for a member's (`C["x"]`,
//! a mapped or a conditional type, an intersection's reduction, a relation,
//! an inference), so each asks here whether every member it may reach has
//! its type written.
//!
//! An operation that reads one member of a class or an interface makes the
//! checker resolve them all, of each declaration merged with it and of each
//! base: every one of those must name its members plainly, and write its
//! index signatures by types that ask for none
//! ([`Checker::shape_of`]). An enum's values are computed together, from
//! every initializer ([`Checker::is_constant_enum`]).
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

use super::written_types::{WrittenNames, charge};
use crate::prelude::*;

/// Most nodes read of the types that one type node names.
const NAMED: usize = 2048;

/// What the type of a type node asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Asks {
    /// An expression's type, or more than was read of it.
    Expressions,
    /// Members' types, each of which is written: it is computed from them.
    Members,
    /// No more than its names.
    Nothing,
}

/// What a walk of the types a node names stops at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// A type that asks for an expression's.
    Expressions,
    /// That, down the members of each type, or a member with no written
    /// type.
    Unwritten,
    /// A type that asks for an expression's, or a conditional type.
    Conditions,
}

/// What the walks of a program found, by type node, class or function.
#[derive(Default)]
pub(super) struct NamedTypes {
    asks: FxHashMap<Node, Asks>,
    writes_members: FxHashMap<Node, bool>,
    decides_none: FxHashMap<Node, bool>,
    /// By declaration of a class or an interface: what resolving its
    /// members reads ([`Checker::shape_of`]).
    shapes: FxHashMap<Node, Option<Rc<Vec<Node>>>>,
    /// By declaration of an enum ([`is_constant_enum`]).
    constant_enums: FxHashMap<Node, bool>,
}

/// Whether the value `value` is a literal of a primitive type.
fn is_primitive_literal(ast: &Ast, value: Node) -> bool {
    value.is_some()
        && matches!(
            value.kind(ast),
            SyntaxKind::NumericLiteral
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
        )
}

/// The key that names `member`, where it is a computed one of no literal.
fn computed_key(ast: &Ast, member: Node) -> Option<Node> {
    let name = member.name(ast);
    (name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName)
        .then(|| name.expression(ast))
        .filter(|&key| !is_string_or_numeric_literal_like(ast, key))
}

/// Whether the value of each member of the enum `declaration` is computed
/// from literals and the enum's own members alone, so that no expression is
/// checked for it.
fn is_constant_enum(ast: &Ast, declaration: Node) -> bool {
    let mut pending: Vec<Node> = Vec::new();
    let mut own: FxHashSet<Name> = FxHashSet::default();
    for member in declaration.members(ast).iter() {
        if computed_key(ast, member).is_some() {
            return false;
        }
        own.insert(member.name(ast).text_name(ast));
        pending.push(member.initializer(ast));
    }
    while let Some(value) = pending.pop() {
        if value.is_nil() || is_primitive_literal(ast, value) {
            continue;
        }
        match value.kind(ast) {
            SyntaxKind::Identifier if own.contains(&value.text_name(ast)) => {}
            SyntaxKind::ParenthesizedExpression => pending.push(value.expression(ast)),
            SyntaxKind::PrefixUnaryExpression => pending.push(value.operand(ast)),
            SyntaxKind::BinaryExpression => {
                pending.push(value.left(ast));
                pending.push(value.right(ast));
            }
            _ => return false,
        }
    }
    true
}

/// The type nodes that write the type of `member`, a class's member or a
/// function: those of its parameters and its result; none where one is not
/// written, but for a literal's. Of a member plainly named
/// ([`Checker::is_plainly_named`]).
fn written_parts(ast: &Ast, member: Node) -> Option<Vec<Node>> {
    let written = |declaration: Node, parts: &mut Vec<Node>| {
        let stated = declaration.type_(ast);
        parts.extend(Some(stated).filter(|stated| stated.is_some()));
        stated.is_some() || is_primitive_literal(ast, declaration.initializer(ast))
    };
    let mut parts = Vec::new();
    match member.kind(ast) {
        SyntaxKind::PropertyDeclaration => {
            return written(member, &mut parts).then_some(parts);
        }
        SyntaxKind::IndexSignature => return Some(vec![member]),
        SyntaxKind::SemicolonClassElement | SyntaxKind::ClassStaticBlockDeclaration => {
            return Some(parts);
        }
        SyntaxKind::Constructor | SyntaxKind::SetAccessor => {}
        _ if is_function_like(ast, member) => {
            let result = member.type_(ast);
            if result.is_nil() {
                return None;
            }
            parts.push(result);
        }
        _ => return None,
    }
    parts.extend(member.type_parameters(ast));
    member
        .parameters(ast)
        .iter()
        .all(|parameter| written(parameter, &mut parts))
        .then_some(parts)
}

impl Checker<'_> {
    /// Whether the name of `member` asks for no type of the program's: any
    /// but a computed one of another key than a literal or a symbol of the
    /// library's `Symbol`.
    fn is_plainly_named(&mut self, member: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let Some(key) = computed_key(ast, member) else {
            return true;
        };
        if key.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let object = key.expression(ast);
        object.kind(ast) == SyntaxKind::Identifier
            && object.text(ast) == "Symbol"
            && self
                .sure_value(object, names)
                .is_some_and(|symbol| self.is_librarys(symbol, names))
    }

    /// [`is_constant_enum`], found once.
    pub(super) fn is_constant_enum(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        *self
            .strict_check
            .named
            .constant_enums
            .entry(declaration)
            .or_insert_with(|| is_constant_enum(ast, declaration))
    }

    /// What `node`, a type node or a class, asks for: an expression's type
    /// by a `typeof` within it, or within the types of the program that it
    /// names, down their aliases, their bases and their constraints, or by
    /// a class it names that extends a value but a class by its name; and
    /// members' types where one of these is computed from others. Each
    /// node's answer is found once, from at most [`NAMED`] nodes.
    pub(super) fn asks(&mut self, node: Node, names: &mut WrittenNames<'_>) -> Asks {
        if node.is_nil() {
            return Asks::Expressions;
        }
        if let Some(&known) = self.strict_check.named.asks.get(&node) {
            return known;
        }
        let found = match self.walk_named(node, Refused::Expressions, names) {
            None => Asks::Expressions,
            Some(false) => Asks::Nothing,
            Some(true) if self.writes_members(node, names) => Asks::Members,
            Some(true) => Asks::Expressions,
        };
        self.strict_check.named.asks.insert(node, found);
        found
    }

    /// Whether `node` asks for no expression's type ([`Checker::asks`]).
    pub(super) fn asks_no_expression(&mut self, node: Node, names: &mut WrittenNames<'_>) -> bool {
        self.asks(node, names) != Asks::Expressions
    }

    /// Whether every member of each type that `node`, a type node, a class
    /// or a function, names, down the members' own, has its type written.
    pub(super) fn writes_members(&mut self, node: Node, names: &mut WrittenNames<'_>) -> bool {
        self.walks(node, Refused::Unwritten, names)
    }

    /// Whether no type that `node`, a type node or a class, names or holds
    /// at a member is a conditional one, but within an interface of the
    /// library's: the types stated of a call's arguments are those of their
    /// declarations, and a conditional type may be another type of a value
    /// that a test narrowed (`[T] extends [number] ? undefined : number`).
    pub(super) fn decides_nothing(&mut self, node: Node, names: &mut WrittenNames<'_>) -> bool {
        self.walks(node, Refused::Conditions, names)
    }

    /// The index signatures of the class or the interface `declaration`,
    /// whose types the checker reads with any of its members; none where a
    /// member's name asks for an expression's type. Found once.
    fn shape_of(
        &mut self,
        declaration: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Rc<Vec<Node>>> {
        let ast = self.ast;
        if let Some(known) = self.strict_check.named.shapes.get(&declaration) {
            return known.clone();
        }
        let mut signatures = Some(Vec::new());
        for member in declaration.members(ast).iter() {
            if !self.is_plainly_named(member, names) {
                signatures = None;
                break;
            }
            if member.kind(ast) == SyntaxKind::IndexSignature
                && let Some(signatures) = &mut signatures
            {
                signatures.push(member);
            }
        }
        let shape = signatures.map(Rc::new);
        self.strict_check
            .named
            .shapes
            .insert(declaration, shape.clone());
        shape
    }

    /// Whether a walk of what `node` names meets nothing `refused`: found
    /// once.
    fn walks(&mut self, node: Node, refused: Refused, names: &mut WrittenNames<'_>) -> bool {
        if node.is_nil() {
            return false;
        }
        let known = &self.strict_check.named;
        let known = if refused == Refused::Conditions {
            &known.decides_none
        } else {
            &known.writes_members
        };
        if let Some(&known) = known.get(&node) {
            return known;
        }
        let found = self.walk_named(node, refused, names).is_some();
        let known = &mut self.strict_check.named;
        if refused == Refused::Conditions {
            known.decides_none.insert(node, found);
        } else {
            known.writes_members.insert(node, found);
        }
        found
    }

    /// Walks the types that `node` names, down to one that `refused` says,
    /// which gives none, as more than [`NAMED`] nodes do; and whether one is
    /// computed from others' members.
    fn walk_named(
        &mut self,
        node: Node,
        refused: Refused,
        names: &mut WrittenNames<'_>,
    ) -> Option<bool> {
        let ast = self.ast;
        let mut computed = false;
        let mut left = NAMED;
        let mut seen: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            charge(&mut left)?;
            // (What is merged with it is of the same type.)
            if is_class_like(ast, node) || node.kind(ast) == SyntaxKind::InterfaceDeclaration {
                seen.insert(node);
                pending.extend(self.shape_of(node, names)?.iter());
                let symbol = self.get_symbol_of_declaration(node);
                for &other in &self.sym(symbol).declarations {
                    if (is_class_like(ast, other)
                        || other.kind(ast) == SyntaxKind::InterfaceDeclaration)
                        && seen.insert(other)
                    {
                        pending.push(other);
                    }
                }
            }
            match node.kind(ast) {
                SyntaxKind::TypeQuery | SyntaxKind::ImportType => return None,
                SyntaxKind::ConditionalType if refused == Refused::Conditions => return None,
                SyntaxKind::ConditionalType
                | SyntaxKind::MappedType
                | SyntaxKind::IndexedAccessType
                | SyntaxKind::IntersectionType
                | SyntaxKind::TypeOperator => computed = true,
                _ if is_class_like(ast, node) => {
                    pending.extend(node.type_parameters(ast));
                    for member in node.members(ast).iter() {
                        if refused == Refused::Expressions {
                            break;
                        }
                        charge(&mut left)?;
                        match refused {
                            Refused::Expressions => {}
                            Refused::Unwritten => pending.extend(written_parts(ast, member)?),
                            Refused::Conditions => {
                                pending.push(member.type_(ast));
                                if is_function_like(ast, member) {
                                    pending.extend(
                                        member
                                            .parameters(ast)
                                            .iter()
                                            .map(|parameter| parameter.type_(ast)),
                                    );
                                }
                            }
                        }
                    }
                    pending.retain(|part| part.is_some());
                    let base = get_class_extends_heritage_element(ast, node);
                    if base.is_some() {
                        pending.extend(base.type_arguments(ast));
                        let class = skip_parentheses(ast, base.expression(ast));
                        if class.kind(ast) != SyntaxKind::Identifier {
                            return None;
                        }
                        let symbol = self.sure_value(class, names)?;
                        if !self.is_librarys(symbol, names) {
                            let declaration = self.sym(symbol).value_declaration;
                            if declaration.is_nil() || !is_class_like(ast, declaration) {
                                return None;
                            }
                            if seen.insert(declaration) {
                                pending.push(declaration);
                            }
                        }
                    }
                    continue;
                }
                // (A function's own, as a type is asked of it.)
                _ if refused == Refused::Unwritten && is_function_like_declaration(ast, node) => {
                    if !self.is_plainly_named(node, names) {
                        return None;
                    }
                    pending.extend(written_parts(ast, node)?);
                    continue;
                }
                // (Its members state their types each on its own.)
                SyntaxKind::InterfaceDeclaration if refused == Refused::Expressions => {
                    pending.extend(node.type_parameters(ast));
                    pending.extend(get_extends_heritage_clause_elements(ast, node));
                    continue;
                }
                SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments => {
                    let name = if node.kind(ast) == SyntaxKind::TypeReference {
                        node.type_name(ast)
                    } else {
                        node.expression(ast)
                    };
                    pending.extend(node.type_arguments(ast));
                    if name.kind(ast) == SyntaxKind::Identifier
                        && is_const_type_reference(ast, node)
                    {
                        continue;
                    }
                    let symbol = self.sure_type(name, names)?;
                    let librarys = self.is_librarys(symbol, names);
                    if librarys {
                        // (Most of the library's aliases are computed.)
                        computed |= self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS);
                        if refused != Refused::Conditions {
                            continue;
                        }
                    }
                    for declaration in self.sym(symbol).declarations.clone() {
                        if librarys && declaration.kind(ast) != SyntaxKind::TypeAliasDeclaration {
                            continue;
                        }
                        if !seen.insert(declaration) {
                            continue;
                        }
                        match declaration.kind(ast) {
                            SyntaxKind::TypeAliasDeclaration => {
                                pending.extend(declaration.type_parameters(ast));
                                pending.push(declaration.type_(ast));
                            }
                            SyntaxKind::TypeParameter
                            | SyntaxKind::InterfaceDeclaration
                            | SyntaxKind::ClassDeclaration
                            | SyntaxKind::ClassExpression => pending.push(declaration),
                            SyntaxKind::EnumDeclaration => {
                                self.is_constant_enum(declaration).then_some(())?;
                            }
                            SyntaxKind::EnumMember => {
                                self.is_constant_enum(declaration.parent(ast))
                                    .then_some(())?;
                            }
                            // (A namespace merged with the type.)
                            _ => {}
                        }
                    }
                    continue;
                }
                _ if !self.is_plainly_named(node, names) => return None,
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                pending.len() > NAMED
            });
        }
        Some(computed)
    }

    /// Whether the checker may ask for each member of the type `ty`, down
    /// their types, and ask for no expression's: each is written. As far as
    /// the types' own declarations tell: an anonymous type that an
    /// instantiation made hides its type arguments.
    pub(super) fn is_written_out(
        &mut self,
        ty: TypeId,
        budget: &mut usize,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        self.each_written_out(vec![ty], budget, names).is_some()
    }

    fn each_written_out(
        &mut self,
        mut pending: Vec<TypeId>,
        budget: &mut usize,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let mut seen = FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            charge(budget)?;
            let data = self.ty(ty);
            if data
                .flags
                .intersects(TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NEVER)
            {
                continue;
            }
            let object = data.object_flags;
            let symbol = data.symbol;
            if let Some(alias) = data.alias.clone() {
                pending.extend(alias.type_arguments());
                self.each_declaration_written_out(alias.symbol(), names)?;
                continue;
            }
            if data
                .flags
                .intersects(TypeFlags::UNION | TypeFlags::INTERSECTION)
            {
                pending.extend(data.types());
                continue;
            }
            if data.flags.intersects(TypeFlags::OBJECT) && object.intersects(ObjectFlags::REFERENCE)
            {
                pending.extend(self.get_type_arguments(ty).iter().copied());
                // (A tuple is of no declaration.)
                if self.is_tuple_type(ty) {
                    continue;
                }
            } else if !data
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::TYPE_PARAMETER)
                || object.intersects(ObjectFlags::INSTANTIATED)
            {
                return None;
            }
            self.each_declaration_written_out(symbol, names)?;
        }
        Some(())
    }

    /// Goes on where each declaration of a type `symbol` is the library's,
    /// or has every member's type written.
    fn each_declaration_written_out(
        &mut self,
        symbol: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        if symbol.is_nil() {
            return None;
        }
        if self.is_librarys(symbol, names) {
            return Some(());
        }
        let declarations = self.sym(symbol).declarations.clone();
        for &declaration in &declarations {
            let written = match declaration.kind(ast) {
                SyntaxKind::TypeAliasDeclaration => declaration.type_(ast),
                SyntaxKind::TypeParameter
                | SyntaxKind::InterfaceDeclaration
                | SyntaxKind::TypeLiteral
                | SyntaxKind::MappedType
                | SyntaxKind::FunctionType
                | SyntaxKind::ConstructorType => declaration,
                _ if is_class_like(ast, declaration)
                    || is_function_like_declaration(ast, declaration) =>
                {
                    declaration
                }
                _ => return None,
            };
            if !self.writes_members(written, names) {
                return None;
            }
        }
        (!declarations.is_empty()).then_some(())
    }

    /// Whether each declaration of the member `member` of a value of the
    /// type `object` states its type.
    pub(super) fn is_stated(
        &mut self,
        member: SymbolId,
        object: TypeId,
        budget: &mut usize,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let ast = self.ast;
        let declarations = self.sym(member).declarations.clone();
        let read = declarations
            .iter()
            .any(|declaration| declaration.kind(ast) == SyntaxKind::GetAccessor);
        declarations
            .iter()
            .all(|&declaration| match declaration.kind(ast) {
                SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
                | SyntaxKind::FunctionDeclaration => true,
                SyntaxKind::ClassDeclaration => self.asks_no_expression(declaration, names),
                SyntaxKind::EnumMember => self.is_constant_enum(declaration.parent(ast)),
                // (A setter's is no type of a read.)
                SyntaxKind::SetAccessor => read,
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
                | SyntaxKind::Parameter
                | SyntaxKind::GetAccessor
                | SyntaxKind::VariableDeclaration => {
                    let stated = declaration.type_(ast);
                    if stated.is_some() {
                        // (It may be computed from the object's own type
                        // arguments.)
                        match self.asks(stated, names) {
                            Asks::Expressions => false,
                            Asks::Members => self.is_written_out(object, budget, names),
                            Asks::Nothing => true,
                        }
                    } else {
                        declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                            && is_primitive_literal(ast, declaration.initializer(ast))
                    }
                }
                _ => false,
            })
    }
}
