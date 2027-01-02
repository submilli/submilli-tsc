//! Narrowed reads (INT-006, D-227, D-228): a read of a name whose type at
//! the read the checker narrowed, by a condition, an assignment, an
//! initializer or a branch that ends.
//!
//! The checker decides every narrowing: the flow walk is the pin's, and the
//! lowering reads what it recorded for the reference (`typed_facts`, the
//! read's type beside the variable's declared one). A narrowed read is the
//! contract's `Narrowed` around the plain read: its `source` is the read
//! at the declared type, its `inner` a `LocalNarrowRef` of a binding of
//! its own (`#narrow_<n>`) at the narrowed type, and its `cast_info` the
//! cast between the two (`cast_info_for`). The back end evaluates the
//! source, casts it and reads the binding; the scope of the binding is
//! that one read. No `NarrowRegion` is built: a region would state where
//! a narrowing holds, which is the flow walk's to say, read by read.
//!
//! The read has the type the checker gives it, whatever narrowed it.
//! TypeScript keeps a narrowing past code that may have changed the value:
//! a call of a function that assigns the variable
//! (`narrowing-across-calls`, O-127), a call or a write that may write the
//! property (`path-narrowing-across-calls`, O-136). Its tree is the same:
//! the path says which place the read is of, and the back end reads every
//! place other code can write (a global, a variable a closure shares, a
//! property) at its use again, and checks the value where the narrowed
//! type is needed: a stale one throws a `TypeError` (PRF-034, D-1021). So
//! the path must name the place itself, never a temporary that holds its
//! value, which nothing writes and the back end trusts
//! ([`Lowerer::held_reference_path`]). Two rows of `docs/divergences.md`
//! §7 decide otherwise what the checker gives, in its flow walk: a `??` in
//! a condition narrows nothing (`coalesce-condition-narrowing`, O-128) and
//! a read in or after a loop has the type of a finished analysis
//! (`loop-incomplete-narrowing`, O-130). The lowering has no rule of its
//! own about any: the tree says what the checker says.
//!
//! A read of a property or an element that the flow walk narrowed
//! (INT-030) is the same `Narrowed`, around the plain read at the type the
//! check asked the walk with (D-243's record), with the path of the
//! reference it reads ([`Lowerer::reference_path`]: a binding, then its
//! fields and elements, as TypeScript matches a reference); the plain
//! read, its receiver and its key are a level below the `Narrowed`.

use submilli_front_end::narrowing::{
    BindingId, KeyKind, LiteralValue, PathElem, ReferencePath, ScopeId, cast_info_for,
};
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{ExprId, Ident, Span, Type};

use rustc_hash::{FxHashMap, FxHashSet};

use super::script::{Binding, Lowerer, Step};
use super::stale_reads::Question;
use crate::pattern_rules::CircularRead;
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId};

/// The role of a narrowed read's held value, whose temporaries are
/// `#narrowed_<n>` ([`Lowerer::narrow_held`]).
pub(super) const NARROWED_TEMPORARY: &str = "narrowed";

/// Whose path [`Lowerer::path_of`] gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathForm {
    /// A plain read's, which reads its path step by step.
    Plain,
    /// A held read's, of any form.
    Held,
}

/// The state of the narrowed reads of one script.
#[derive(Default)]
pub(super) struct Narrowing {
    /// How many bindings of narrowed reads the tree has (`#narrow_<n>`).
    bindings: u32,
    /// The scopes around the node being lowered, innermost last, and how
    /// many scopes the walk entered.
    scopes: Vec<ScopeId>,
    entered: u32,
    /// The answers to the questions about the values of expressions
    /// (`stale_reads`' `asks`), and how many expressions they went through.
    pub(super) answers: FxHashMap<(Question, Node), bool>,
    /// The questions `answers` says yes to (`stale_reads`' `hold_value`).
    pub(super) yeses: Vec<(Question, Node)>,
    pub(super) stale_steps: usize,
    /// The narrowed element whose read is lowered at its type before the
    /// narrowing (`stale_reads`' `lower_fallback_left`).
    pub(super) plain_read: Option<Node>,
}

impl Lowerer<'_, '_> {
    /// Enters a scope of locals: a function's parameters, or a block.
    pub(super) fn enter_scope(&mut self) {
        let narrowing = &mut self.narrowing;
        narrowing.entered = narrowing.entered.saturating_add(1);
        narrowing.scopes.push(ScopeId(narrowing.entered));
    }

    pub(super) fn leave_scope(&mut self) {
        self.narrowing.scopes.pop();
    }

    /// Notes the narrowed reads of getters that are lowered at their type
    /// before the test (`getter_reads`): one walk of the script, before
    /// anything is lowered, since an operator asks of its operand's facts
    /// before it lowers it.
    pub(super) fn note_getter_reads(&mut self) {
        let ast = self.ast;
        let mut getters = crate::getter_reads::Getters::default();
        let mut stack: Vec<Node> = self.modules.roots().collect();
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some(taken) = crate::getter_reads::taken(self.checker, ast, node) else {
                continue;
            };
            if getters
                .of_path(self.checker, ast, self.files, node)
                .is_some()
            {
                for taken in taken {
                    self.getter_reads.insert(taken.node, taken);
                }
            }
        }
    }

    /// The refusal of the receiver `left` of a member, an element or a
    /// method, through its parentheses and `!`, where it is a circular read
    /// that is not sound (`pattern_rules`, I-454): the read's own refusal,
    /// with its owner, before the member's route asks of its `any`.
    pub(super) fn refuse_circular_receiver(&mut self, left: Node) -> Step<()> {
        let ast = self.ast;
        let mut read = left;
        while matches!(
            read.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            read = read.expression(ast);
        }
        if self.covering().circular_read(read).is_some() {
            self.narrowed_to(read)?;
        }
        Ok(())
    }

    /// The scope a local declared here is declared in. (The top level
    /// declares globals: a defence.)
    pub(super) fn current_scope(&self) -> ScopeId {
        self.narrowing.scopes.last().copied().unwrap_or(ScopeId(0))
    }

    /// The type the checker narrowed the read `node` of a variable to,
    /// when it did: the type it recorded for the read is not the
    /// variable's declared one. (Two types of the checker may be one of
    /// the contract's: [`Self::narrowed_read`] tells.) A read with no
    /// declared type recorded is refused: the check of every variable
    /// read records it, but for a read the checker typed by a failed
    /// call's candidate (I-143), the pin's error, which covers it.
    pub(super) fn narrowed_to(&mut self, node: Node) -> Step<Option<TypeId>> {
        // A read the check made while the variable's type was circular, in a
        // default of the pattern that declares it (I-301), that is not
        // sound (`pattern_rules`; the facts of a sound one are those of
        // TypeScript's check at the variable's type): its error covers this
        // refusal, a defence, and no tree writes the read's `any`.
        // (Not one TypeScript typed since, in a function whose result it had
        // typed `any` from it: the type it made is what is refused.)
        if let Some(read) = self.covering().circular_read(node)
            && (matches!(read, CircularRead::Rejected(_))
                || self
                    .recorded_facts(node)
                    .is_none_or(|facts| self.checker.is_type_any(facts.ty)))
        {
            let name = self.source_text(node);
            let construct = format!(
                "a read of `{name}` that TypeScript types `any`, its type circular where the read is checked"
            );
            let note = match read {
                CircularRead::Rejected(_) => format!(
                    "TypeScript checks this default while `{name}`'s type waits for the pattern's initializer, reads `{name}` as `any` there and checks nothing of where its value goes, which here is a place its resolved type does not fit: the rule of row `circular-pattern-read` (the operator's O-171) rejects it"
                ),
                CircularRead::AnyTyped(_) => format!(
                    "TypeScript checks this default while `{name}`'s type waits for the pattern's initializer and reads `{name}` as `any` there, and types the expression its value reaches `any` from it, which row `any-ban` rejects (the operator's O-04, STC0065); read `{name}` after the declaration, or annotate the pattern"
                ),
            };
            return Err(self.refuse_with_note(node, &construct, note));
        }
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        match facts.declared {
            // A defaulted parameter's slot holds `undefined` for an argument
            // left out, which its default replaced before the body ran, and
            // a `let` without an initializer's until it is assigned (INT-022):
            // a read is of the checker's type (`parameters`,
            // `lower_uninitialized`), the plain read where that is the slot's.
            Some(declared)
                if declared == facts.ty
                    && facts
                        .symbol
                        .is_some_and(|symbol| self.widened_slots.contains(&symbol)) =>
            {
                Ok((!self.is_read_as_its_base(node, facts.symbol)).then_some(facts.ty))
            }
            Some(declared) if declared == facts.ty => Ok(None),
            Some(_) => Ok(Some(facts.ty)),
            // A name of no variable (a nested function, a function
            // expression's own name, INT-021): the checker narrows a
            // variable's read only (`checkIdentifier`), so the read is of
            // the symbol's type.
            None if facts.symbol.is_some_and(|symbol| {
                !self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::VARIABLE)
            }) =>
            {
                Ok(None)
            }
            None if let Some(declared) = self.declared_after(facts.symbol, facts.ty) => {
                let plain = declared == facts.ty
                    && !facts
                        .symbol
                        .is_some_and(|symbol| self.widened_slots.contains(&symbol));
                Ok((!plain).then_some(facts.ty))
            }
            None => {
                let name = self.source_text(node);
                let note = format!("the type checker recorded no declared type for `{name}` here");
                Err(self.refuse_with_note(node, &format!("the narrowing of `{name}`"), note))
            }
        }
    }

    /// Whether the read `node` of `symbol`, a rest parameter held as the base of
    /// the interface it is declared at (`calls`' `rest_base`), takes only what
    /// the base has: a member the interface does not declare, or its elements in
    /// a loop or a spread. The interface's own view would add nothing, and the
    /// pinned back end takes no method of it (row `array-base`).
    fn is_read_as_its_base(&mut self, node: Node, symbol: Option<SymbolId>) -> bool {
        let Some(symbol) = symbol.filter(|symbol| self.based_rests.contains(symbol)) else {
            return false;
        };
        let ast = self.ast;
        let mut read = node;
        let mut user = read.parent(ast);
        while user.kind(ast) == SyntaxKind::ParenthesizedExpression {
            read = user;
            user = read.parent(ast);
        }
        let declared = self.checker.get_type_of_symbol(symbol);
        let base = self.rest_base(declared);
        // (A union's members are read off its values' own types, `dispatch`,
        // and a tuple's elements and `length` run through the interface.)
        if !self.checker.is_array_type(base) {
            return false;
        }
        let name = match user.kind(ast) {
            SyntaxKind::SpreadElement => return true,
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                return user.expression(ast) == read;
            }
            SyntaxKind::PropertyAccessExpression => user.name(ast),
            SyntaxKind::ElementAccessExpression if user.expression(ast) == read => {
                let argument = user.argument_expression(ast);
                let is_name = matches!(
                    argument.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                );
                if !is_name {
                    return self.recorded_facts(argument).is_some_and(|facts| {
                        let flags = self.checker.ty(facts.ty).flags;
                        flags.intersects(TypeFlags::NUMBER_LIKE)
                    });
                }
                argument
            }
            _ => return false,
        };
        let Some(key) = ast.names.find(name.text(ast)) else {
            return false;
        };
        let mut declaration_in = |ty| {
            let member = self.checker.get_property_of_type(ty, &key);
            member
                .is_some()
                .then(|| self.checker.sym(member).value_declaration)
        };
        declaration_in(base).is_some_and(|own| declaration_in(declared) == Some(own))
    }

    /// The type of the parameter `symbol` of no written type, read as `read`
    /// before the check gave it its contextual type (a default's closure
    /// that reads a later parameter, `(read = () => value, value = 7) =>
    /// …`), which it has now: where the read is of it, whole or narrowed.
    /// `None` for any other variable, and for a type the read is not of (a
    /// failed call's candidate gave it another, I-143).
    fn declared_after(&mut self, symbol: Option<SymbolId>, read: TypeId) -> Option<TypeId> {
        let symbol = symbol?;
        let declaration = self.checker.sym(symbol).value_declaration;
        let untyped = !declaration.is_nil()
            && declaration.kind(self.ast) == SyntaxKind::Parameter
            && declaration.type_(self.ast).is_nil();
        if !untyped {
            return None;
        }
        self.checker.begin_query();
        let declared = self.checker.get_type_of_symbol(symbol);
        (declared == read || self.checker.is_type_assignable_to(read, declared)).then_some(declared)
    }

    /// The read `read` of the name `node`, of the declared type `declared`
    /// in the tree, which names the binding `root`: itself, or, where the
    /// checker narrowed the read to `narrowed`, the `Narrowed` around it
    /// (see the module documentation).
    pub(super) fn narrowed_read(
        &mut self,
        node: Node,
        read: TypedExprKind,
        declared: Type,
        narrowed: Option<TypeId>,
        root: BindingId,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(narrowed) = narrowed else {
            return Ok((read, declared));
        };
        let narrowed = self.without_key_symbol(node, narrowed);
        let narrowed_ty = self.lower_type_at(narrowed, node)?;
        self.narrowed_in_scope(node, narrowed, &narrowed_ty)?;
        // Two types of the checker that are one type of the contract (a
        // place declared `NoInfer<T>` holds a `T`: the mark is no
        // narrowing): the read is the plain one.
        if narrowed_ty == declared {
            return Ok((read, declared));
        }
        // The source and the binding's read are a level below the node.
        self.enter(node)?;
        let wrapped =
            self.wrap_narrowed(node, read, declared, narrowed_ty, ReferencePath::root(root));
        self.leave();
        wrapped
    }

    /// The type `narrowed` of the read `node`, without the `symbol` of a
    /// union where the declared type is generic (`keyof T`, a `K extends
    /// keyof T`) and lowers. It then writes no `symbol` (row `symbols`), so
    /// that one is of the constraint TypeScript reads a key at (`string |
    /// number | symbol`, in `k as string`), and no value of the program is
    /// one (D-1861).
    fn without_key_symbol(&mut self, node: Node, narrowed: TypeId) -> TypeId {
        let is_generic = self
            .expression_facts(node)
            .and_then(|facts| facts.declared)
            .is_some_and(|declared| {
                crate::type_parts::union_members(self.checker, declared)
                    .iter()
                    .any(|member| {
                        self.checker
                            .ty(*member)
                            .flags
                            .intersects(TypeFlags::INSTANTIABLE)
                    })
            });
        if !is_generic {
            return narrowed;
        }
        let TypeData::Union(union) = &self.checker.ty(narrowed).data else {
            return narrowed;
        };
        let holds_symbol = union
            .union_or_intersection
            .types
            .iter()
            .any(|member| *member == self.checker.es_symbol_type);
        if !holds_symbol {
            return narrowed;
        }
        self.checker.filter_type(narrowed, &mut |checker, member| {
            member != checker.es_symbol_type
        })
    }

    /// How the flow walk narrowed the read `node` of a property or an
    /// element, in the contract's types: the type of its plain read and
    /// the type of the read, where they differ (D-243's record). The plain
    /// read's type is the one the check asked the walk with (`declared`),
    /// or, where the walk narrowed the property a literal key names inside
    /// the indexed access (`narrowed_inside`), whose `declared` is then
    /// narrowed already, the property's own type, which TypeScript asked
    /// that walk with (`getPropertyTypeForIndexType`).
    pub(super) fn access_narrowing(&mut self, node: Node) -> Step<Option<(Type, Type)>> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        let Some(declared) = self.type_before_narrowing(node)? else {
            return Ok(None);
        };
        let declared_ty = self.lower_type_at(declared, node)?;
        let narrowed = self.without_key_symbol(node, facts.ty);
        let narrowed_ty = self.lower_type_at(narrowed, node)?;
        Ok((declared_ty != narrowed_ty).then_some((declared_ty, narrowed_ty)))
    }

    /// The checker's type of the plain read of [`Self::access_narrowing`];
    /// `None` where the walk narrowed nothing.
    pub(super) fn type_before_narrowing(&mut self, node: Node) -> Step<Option<TypeId>> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        Ok(if facts.narrowed_inside {
            match facts.symbol {
                Some(member) => Some(self.member_read_type(node, member)),
                // A key of a union of literals (`o[k]`, `k: "a" | "b"`):
                // the walk narrowed each property it names, and the plain
                // read is the indexed access of the receiver by the key,
                // which TypeScript asked each walk with a part of
                // (`getPropertyTypeForIndexType`).
                None => match self.unnarrowed_indexed_access(node) {
                    Some(declared) => Some(declared),
                    None => return Err(self.refuse_kind(node)),
                },
            }
        } else {
            facts.declared.filter(|declared| *declared != facts.ty)
        })
    }

    /// The type of the read `node` of the property `member` by a literal
    /// key, with no narrowing: the property's, or `undefined` where the
    /// receiver's values are a brand's that lacks it (row `brand-member`,
    /// O-135).
    pub(super) fn member_read_type(&mut self, node: Node, member: SymbolId) -> TypeId {
        let stated = self.checker.get_type_of_symbol(member);
        match self.accessed_member(node) {
            Some((receiver, name)) => self.checker.brand_member_read(receiver, &name, stated),
            None => stated,
        }
    }

    /// The type of the receiver of the access `node` and the port's text of
    /// the name of the property it reads: a key's by its literal type
    /// (`x[k]` of a parameter `k: "a"`), or the name TypeScript gives it;
    /// `None` where it names none.
    pub(super) fn accessed_member(&mut self, node: Node) -> Option<(TypeId, String)> {
        let ast = self.ast;
        let object = super::expressions::skip_parentheses(ast, node.expression(ast));
        let receiver = self.expression_facts(object)?.ty;
        if node.kind(ast) == SyntaxKind::ElementAccessExpression {
            let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
            let key = self.expression_facts(key)?.ty;
            if self.checker.is_type_usable_as_property_name_exported(key) {
                let name = self.checker.get_property_name_from_type_exported(key);
                return Some((receiver, name));
            }
        }
        self.checker.begin_query();
        let (name, named) = self.checker.get_accessed_property_name(node);
        named.then(|| (receiver, ast.names.text(&name).to_string()))
    }

    /// Whether the path of the access `node` goes through a member that no
    /// value of its receiver has, each a brand's that lacks it (`x.o`, or a
    /// step of it: `x.o?.p`): that step's plain read is `undefined`, of no
    /// place a `Narrowed` may read again.
    fn reads_phantom_member(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut step = node;
        loop {
            match step.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if let Some((receiver, name)) = self.accessed_member(step)
                        && self.checker.is_phantom_member(receiver, &name)
                    {
                        return true;
                    }
                }
                // (As `reference_path` steps.)
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
                _ => return false,
            }
            step = step.expression(ast);
        }
    }

    /// The type of the element access `node` with no narrowing: its
    /// receiver's type indexed by its key's (the checker's
    /// `getIndexedAccessType`, with no access node to narrow by); `None`
    /// where the check recorded either type of no expression.
    pub(super) fn unnarrowed_indexed_access(&mut self, node: Node) -> Option<TypeId> {
        let ast = self.ast;
        let object = self
            .expression_facts(super::expressions::skip_parentheses(
                ast,
                node.expression(ast),
            ))?
            .ty;
        let key = self
            .expression_facts(super::expressions::skip_parentheses(
                ast,
                node.argument_expression(ast),
            ))?
            .ty;
        self.checker.begin_query();
        let declared = self.checker.get_indexed_access_type_or_undefined(
            object,
            key,
            // (A read's: a brand's phantom member is `undefined`.)
            crate::prelude::AccessFlags::EXPRESSION_POSITION,
            Node::NIL,
            None,
        );
        (!declared.is_nil()).then_some(declared)
    }

    /// The read `node` of a property or an element, which `read` builds at
    /// the type it is given (`None`: the checker's type of the read), or,
    /// where the flow walk narrowed it, the `Narrowed` around the plain
    /// read at the type the walk was asked with, its path the reference
    /// `node` reads; the plain read is a level below the `Narrowed`.
    pub(super) fn lower_narrowable_access(
        &mut self,
        node: Node,
        read: impl FnOnce(&mut Self, Option<Type>) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let read = |lowerer: &mut Self, ty| lowerer.read_noted(node, |lowerer| read(lowerer, ty));
        let Some((declared, narrowed)) = self.access_narrowing(node)? else {
            return read(self, None);
        };
        if self.narrowing.plain_read == Some(node) {
            return read(self, Some(declared));
        }
        if let Some(recorded) = self.expression_facts(node).map(|facts| facts.ty) {
            self.narrowed_in_scope(node, recorded, &narrowed)?;
        }
        // A brand's member (`x.k` of a `string & { k?: "b" }`, tested before)
        // is `undefined`, which reads no place: held, and the held value
        // narrowed.
        if self.reads_phantom_member(node) {
            return self.narrow_held(node, declared, narrowed, None, read);
        }
        let path = self.reference_path(node);
        self.enter(node)?;
        let wrapped = self
            .reach(|lowerer| read(lowerer, Some(declared.clone())))
            .and_then(|((plain, ty), reached)| {
                self.covered_reference(&plain)?;
                // The flow walk narrows a reference only
                // (`isMatchingReference`), whose root may be no binding by
                // its syntax: a class's static field (`C.s`, a static
                // `this.s`), whose read names its global, is that global's
                // path, so that the narrowing is of the variable, which any
                // code may write, and not of a value held once.
                let path = path.or_else(|| match &plain {
                    TypedExprKind::GlobalRef { mangled, .. } => {
                        Some(ReferencePath::root(BindingId::Global(mangled.clone())))
                    }
                    _ => None,
                });
                // (A read of a value no program has names no place. One of
                // the narrowed type already, an array's `length` where the
                // utility `Array.isArray` narrows declares it optional, is
                // read as it is.)
                match path {
                    Some(_) if ty == narrowed && !self.reads_no_value(&plain)? => {
                        Ok(Ok((plain, ty)))
                    }
                    Some(path) if !self.reads_no_value(&plain)? => {
                        Ok(Ok(self.wrap_narrowed(node, plain, ty, narrowed, path)?))
                    }
                    path => Ok(Err(((plain, ty), narrowed, reached, path.is_some()))),
                }
            });
        self.leave();
        match wrapped? {
            Ok(wrapped) => Ok(wrapped),
            // The read of a reference with no binding of the tree (the
            // intrinsics' object, `JSON.parse`, I-269), or whose plain read
            // names it in a form of its own (a private name's, a member of
            // a narrowed `this`), is held and the held value narrowed
            // ([`Self::narrow_held`]), a level deeper. (A reference whose
            // root's declaration was refused has none either: the plain
            // read stops at that root, whose error is the one.)
            // So is the read of no value (`x[0]` of a `number & string[]`,
            // I-848), by no path.
            Err((plain, narrowed, reached, valueless)) => {
                self.sink(node, reached, 2)?;
                let path = if valueless {
                    None
                } else {
                    self.held_reference_path(node)
                };
                self.narrow_held(node, declared, narrowed, path, |_, _| Ok(plain))
            }
        }
    }

    /// Whether the plain read `read` is of a value no program has
    /// (`dispatch`'s [`Self::unreached_read`]), for one of its receiver's
    /// values or all of them, or goes through one; or of a method off the
    /// value's prototype, only tested (`dispatch`'s `Reading::Method`), a
    /// function no place holds (`o.toString` of a `Partial<T>`, `T extends
    /// string | number`, INT-101). The walk is
    /// [`Self::covered_reference`]'s, and one along a dispatch's branches.
    fn reads_no_value(&self, read: &TypedExprKind) -> Step<bool> {
        let mut kind = read;
        loop {
            let id = match kind {
                _ if self.is_unreached(kind)? => return Ok(true),
                TypedExprKind::Sequence { result, .. } => *result,
                TypedExprKind::Ternary { then_, else_, .. } => {
                    if self.is_unreached(&self.expression(*then_)?.kind)? {
                        return Ok(true);
                    }
                    *else_
                }
                _ => match receiver_of(kind) {
                    Some(receiver) => receiver,
                    None => return Ok(matches!(kind, TypedExprKind::Closure { .. })),
                },
            };
            kind = &self.expression(id)?.kind;
        }
    }

    /// Whether `read` is the read of a value no program has, `undefined!`.
    fn is_unreached(&self, read: &TypedExprKind) -> Step<bool> {
        Ok(match read {
            TypedExprKind::NonNullAssert { value } => {
                matches!(self.expression(*value)?.kind, TypedExprKind::Undefined)
            }
            _ => false,
        })
    }

    /// A narrowed read `read` through a value an error covers (`x.k.a` of an
    /// `x` that may be `undefined`, whose `x.k` is a placeholder) reads no
    /// place: the error covers it too (INT-026, I-854). The walk is a loop
    /// down the receivers, as the validator's of the read's path is.
    fn covered_reference(&self, read: &TypedExprKind) -> Step<()> {
        if !self.covering().has_errors() {
            return Ok(());
        }
        let mut kind = read;
        loop {
            // (So is an element by a key an error covers, I-668.)
            if let TypedExprKind::IndexAccess { index, .. } = kind {
                super::calls::covered_view(&self.expression(*index)?.ty)?;
            }
            let Some(id) = receiver_of(kind) else {
                return Ok(());
            };
            let value = self.expression(id)?;
            super::calls::covered_view(&value.ty)?;
            kind = &value.kind;
        }
    }

    /// The refusal of the read `node` narrowed to `narrowed` (the checker's
    /// `recorded`) where that names a type parameter out of scope: `#x in
    /// o` in a static member of a generic class narrows `o` to the class's
    /// declared type (the pin's `getDeclaredTypeOfSymbol`), whose own type
    /// parameters no static member has (INT-130, D-748; as D-327's type
    /// arguments).
    fn narrowed_in_scope(&mut self, node: Node, recorded: TypeId, narrowed: &Type) -> Step<()> {
        self.type_argument_in_scope(node, recorded, narrowed)
    }

    /// The `Narrowed` of the plain read `read` of `node`, of the type
    /// `declared`, to `narrowed`, whose binding reads the reference
    /// `path`: the source and the binding's read are pushed here, a level
    /// below the node, which the caller has entered.
    pub(super) fn wrap_narrowed(
        &mut self,
        node: Node,
        read: TypedExprKind,
        declared: Type,
        narrowed: Type,
        path: ReferencePath,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let binding = Ident {
            name: format!("#narrow_{}", self.narrowing.bindings),
            span,
        };
        self.narrowing.bindings = self.narrowing.bindings.saturating_add(1);
        let source = self.push_expr(read, span, declared.clone())?;
        let inner = self.push_expr(
            TypedExprKind::LocalNarrowRef {
                binding: binding.clone(),
                path: path.clone(),
            },
            span,
            narrowed.clone(),
        )?;
        Ok((
            TypedExprKind::Narrowed {
                path,
                source,
                binding,
                cast_info: cast_info_for(declared, narrowed.clone()),
                inner,
            },
            narrowed,
        ))
    }

    /// The read `node`, which `read` builds at the type `declared`, at the
    /// type `narrowed` the checker narrowed it to, where the reference has
    /// no binding of the tree to narrow (a function of the global scope,
    /// `v4` of a named import; a property of the intrinsics' object,
    /// `JSON.parse`; I-269, INT-054) or its read is a form of its own (a
    /// key of several names): the read held in a temporary of its
    /// own (`#narrowed_<n>`), whose read is narrowed, `Sequence { const
    /// #narrowed_n = read; Narrowed(#narrowed_n) }`. The value is the
    /// read's, at the checker's type, as every narrowed read's is (D-357).
    /// The narrowing is of the reference `path`, a place other code may
    /// write after the test, whose value the back end checks where it is
    /// used (PRF-034); of the temporary where there is none (`None`), a
    /// value nothing writes.
    /// The declaration and the `Narrowed` are a level below the node, the
    /// read and the binding's read two.
    pub(super) fn narrow_held(
        &mut self,
        node: Node,
        declared: Type,
        narrowed: Type,
        path: Option<ReferencePath>,
        read: impl FnOnce(&mut Self, Option<Type>) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let held = self.enter(node).and_then(|()| {
            let parts = self.held_and_narrowed(node, span, (declared, narrowed), path, read);
            self.leave();
            parts
        });
        let built = held.and_then(|(name, held_ty, value, narrowed_kind, ty)| {
            let stmt = self.push_stmt(
                TypedStmtKind::Const {
                    name,
                    ty: held_ty,
                    value,
                    doc: None,
                },
                span,
            )?;
            let result = self.push_expr(narrowed_kind, span, ty.clone())?;
            Ok((
                TypedExprKind::Sequence {
                    stmts: vec![stmt],
                    result,
                },
                ty,
            ))
        });
        self.leave();
        built
    }

    /// The parts of [`Self::narrow_held`] two levels below its node: the
    /// temporary, its type, the read it holds, and the `Narrowed` of its
    /// read.
    fn held_and_narrowed(
        &mut self,
        node: Node,
        span: Span,
        (declared, narrowed): (Type, Type),
        path: Option<ReferencePath>,
        read: impl FnOnce(&mut Self, Option<Type>) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(Ident, Type, ExprId, TypedExprKind, Type)> {
        let (kind, held_ty) = read(self, Some(declared))?;
        let value = self.push_expr(kind, span, held_ty.clone())?;
        let name = self.temporary(NARROWED_TEMPORARY, span);
        let path = path.unwrap_or_else(|| {
            ReferencePath::root(BindingId::Local {
                name: name.name.clone(),
                decl_scope: self.current_scope(),
            })
        });
        let local = TypedExprKind::LocalRef {
            ident: name.clone(),
            boxed: false,
        };
        // A read of the narrowed type already (a value of the global scope
        // or a class's static, a global of its own type, read where the
        // record's declared type is a chain's, `Math?.["PI"]`,
        // `C?.["s"]`): the held value is read as it is.
        if held_ty == narrowed {
            return Ok((name, held_ty.clone(), value, local, held_ty));
        }
        let (narrowed_kind, ty) =
            self.wrap_narrowed(node, local, held_ty.clone(), narrowed, path)?;
        Ok((name, held_ty, value, narrowed_kind, ty))
    }

    /// The path of the reference the expression `node` reads, as
    /// TypeScript matches references (`isMatchingReference`): a binding
    /// (a variable of the script, a value of the global scope; `this` of a
    /// class's member, `classes`, and O-60 rejects any other, `receivers`),
    /// through parentheses and `!`, then each property (`.p`, or a key
    /// that is a literal or an entity name of one literal type, by the
    /// property's name: a number's name is its `Index`; one of no literal
    /// type that TypeScript names, by that name), and each element by a
    /// key that is another binding (`Key`, of an element where the key is
    /// a number, else of a property); `None` for any other expression.
    /// The walk is a loop down the receivers, as long as the expression.
    pub(super) fn reference_path(&mut self, node: Node) -> Option<ReferencePath> {
        self.path_of(node, PathForm::Plain)
    }

    /// The path of the property or element `node`, whose read is held
    /// ([`Self::narrow_held`]): [`Self::reference_path`]'s, and that of a
    /// reference whose plain read is a form of its own too: a private
    /// name's, by its name (`#v`); a member of a narrowed `this`, whose
    /// root is `this`; a class's static by a key, whose root is the
    /// class's name. `None` for a reference of no steps, whose held value
    /// is the one narrowed.
    pub(super) fn held_reference_path(&mut self, node: Node) -> Option<ReferencePath> {
        self.path_of(node, PathForm::Held)
            .filter(|path| !path.chain.is_empty())
    }

    /// [`Self::reference_path`] and [`Self::held_reference_path`].
    fn path_of(&mut self, node: Node, form: PathForm) -> Option<ReferencePath> {
        let ast = self.ast;
        let mut chain = Vec::new();
        let mut node = node;
        let root = loop {
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    node = node.expression(ast);
                }
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword
                    if form == PathForm::Held
                        && let Some(class) = self.named_class(node) =>
                {
                    break BindingId::Global(class);
                }
                SyntaxKind::Identifier => break self.binding_id(node)?,
                // A class member's `this` (`classes`). A static block's or
                // a static field's initializer's names its class, whose
                // statics are paths of their globals (as `C.s`'s,
                // `lower_narrowable_access`); a narrowed `this` is held
                // itself (`receivers`), so a member of it is too.
                SyntaxKind::ThisKeyword if self.class_context.is_some() => {
                    if self.static_this_class(node).is_some()
                        || (form == PathForm::Plain && self.is_narrowed_this(node))
                    {
                        return None;
                    }
                    break BindingId::This;
                }
                // A value of a package's namespace (`kit.broad`) is a
                // binding of its own, as its read is (`members`).
                SyntaxKind::PropertyAccessExpression
                    if let Some(root) = self.namespace_value(node) =>
                {
                    break root;
                }
                SyntaxKind::PropertyAccessExpression => {
                    let name = node.name(ast);
                    if name.kind(ast) != SyntaxKind::Identifier && form == PathForm::Plain {
                        return None;
                    }
                    chain.push(PathElem::Field(crate::sources::literal_text(
                        name.text(ast),
                    )));
                    node = node.expression(ast);
                }
                SyntaxKind::ElementAccessExpression => {
                    chain.push(self.key_element(node.argument_expression(ast))?);
                    node = node.expression(ast);
                }
                _ => return None,
            }
        };
        chain.reverse();
        Some(ReferencePath { root, chain })
    }

    /// The mangled name of the class whose statics the receiver `node` (a
    /// name, or the `this` of a class's static) names.
    fn named_class(&mut self, node: Node) -> Option<submilli_front_end::MangledName> {
        if let Some(class) = self.static_this_class(node) {
            return Some(class.mangled_name.clone());
        }
        if !self.names_class(node) {
            return None;
        }
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        let symbol = self.resolved_alias(symbol);
        match self.type_declaration(symbol) {
            super::declared::TypeDeclaration::Declared(class, _) => {
                Some(class.mangled_name.clone())
            }
            _ => None,
        }
    }

    /// The step of a path that the key `key` of an element access reads:
    /// a literal, or an entity name of one literal type, by the property's
    /// name (a number's name as its number, which names the same
    /// element); an entity name of no literal type by the name TypeScript
    /// gives it; another binding as a `Key`. A key the checker typed by its
    /// error recovery, or reports an error at, is a placeholder in the
    /// tree, which names no step. (A failure to find its span is that of
    /// the key's own lowering too.)
    pub(super) fn key_element(&mut self, key: Node) -> Option<PathElem> {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, key);
        if self.is_erroneous(key).unwrap_or(true) {
            return None;
        }
        match key.kind(ast) {
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                let text = crate::sources::literal_text(key.text(ast));
                Some(if crate::prelude::is_numeric_literal_name(&text) {
                    let value = submilli_tsc_core::jsnum::from_string(&text).0;
                    PathElem::Index(LiteralValue::Number(LiteralF64(value)))
                } else {
                    PathElem::Field(text)
                })
            }
            // A number by its value.
            SyntaxKind::NumericLiteral => self.literal_step(key),
            // An entity name: the element or property it reads, by its
            // literal type (an enum's member `Ix.Zero` reads the element
            // `0`, whatever name TypeScript matches references by); one of
            // no literal type by the name TypeScript gives it
            // (`getAccessedPropertyName`, `tryGetNameFromEntityNameExpression`:
            // `const k: string = "a"` names `a`); another binding (a
            // parameter, a `let` never assigned) its `Key`. (A key that is
            // no entity name makes no reference the flow walk narrows,
            // `isMatchingReference`.)
            SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                if crate::prelude::is_entity_name_expression(ast, key)
                    && let Some(step) = self.literal_step(key)
                {
                    return Some(step);
                }
                if let Some(step) = self.entity_name_step(key) {
                    return Some(step);
                }
                if key.kind(ast) != SyntaxKind::Identifier {
                    return None;
                }
                let facts = self.expression_facts(key)?;
                // Another binding that holds one value (a parameter or a
                // `let` never assigned) is its `Key`.
                let binding = self.binding_id(key)?;
                // A key of a union of numbers (`0 | 1`, a number enum's
                // members) reads an element too.
                let number_like = |checker: &crate::prelude::Checker, ty: TypeId| {
                    checker.ty(ty).flags.intersects(TypeFlags::NUMBER_LIKE)
                };
                let numbers = match &self.checker.ty(facts.ty).data {
                    crate::prelude::TypeData::Union(union) => union
                        .union_or_intersection
                        .types
                        .iter()
                        .all(|member| number_like(self.checker, *member)),
                    _ => number_like(self.checker, facts.ty),
                };
                let kind = if numbers {
                    KeyKind::Element
                } else {
                    KeyKind::Property
                };
                Some(PathElem::Key(binding, kind))
            }
            _ => None,
        }
    }

    /// The value of the global scope that the member `node` of a
    /// namespace names (`kit.broad`, `Math.PI`): a `let` or `const` of a
    /// package, read by its mangled name.
    fn namespace_value(&mut self, node: Node) -> Option<BindingId> {
        if !crate::prelude::is_entity_name_expression(self.ast, node.expression(self.ast)) {
            return None;
        }
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        let value = self.declared_value(symbol)?;
        matches!(
            value.kind,
            submilli_front_end::ValueKind::Let { .. } | submilli_front_end::ValueKind::Const { .. }
        )
        .then(|| BindingId::Global(value.mangled_name.clone()))
    }

    /// The step the entity name `key` names by TypeScript's rule (the
    /// checker's `try_get_name_from_entity_name_expression`), a number's
    /// name as its index; `None` where it names none (a binding, or a
    /// constant declared after the key with no annotation).
    fn entity_name_step(&mut self, key: Node) -> Option<PathElem> {
        if !crate::prelude::is_entity_name_expression(self.ast, key) {
            return None;
        }
        self.checker.begin_query();
        let (name, named) = self.checker.try_get_name_from_entity_name_expression(key);
        if !named {
            return None;
        }
        let name = crate::sources::literal_text(&name);
        Some(if crate::prelude::is_numeric_literal_name(&name) {
            let value = submilli_tsc_core::jsnum::from_string(&name).0;
            PathElem::Index(LiteralValue::Number(LiteralF64(value)))
        } else {
            PathElem::Field(name)
        })
    }

    /// The step a key of one literal type names: a number as its index, a
    /// string as its property (a number's name as its index).
    fn literal_step(&mut self, key: Node) -> Option<PathElem> {
        let facts = self.expression_facts(key)?;
        match &self.checker.ty(facts.ty).data {
            crate::prelude::TypeData::Literal(literal) => match &literal.value {
                Some(crate::prelude::LiteralValue::Number(number)) => {
                    Some(PathElem::Index(LiteralValue::Number(LiteralF64(number.0))))
                }
                Some(crate::prelude::LiteralValue::String(text)) => {
                    let text = crate::sources::literal_text(text);
                    Some(if crate::prelude::is_numeric_literal_name(&text) {
                        let value = submilli_tsc_core::jsnum::from_string(&text).0;
                        PathElem::Index(LiteralValue::Number(LiteralF64(value)))
                    } else {
                        PathElem::Field(text)
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The binding the identifier `node` names: a variable of the script
    /// (a local with the scope that declares it, or a global), or a value
    /// of the global scope; `None` for a function or anything else.
    pub(super) fn binding_id(&mut self, node: Node) -> Option<BindingId> {
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        match self.bound(symbol) {
            Some(Binding::Local(_, scope)) => {
                Some(BindingId::Local {
                    // (A loop head's guarded slot has a name of its own,
                    // `guarded`.)
                    name: self
                        .guarded_slot_name(symbol)
                        .unwrap_or_else(|| crate::sources::literal_text(node.text(self.ast))),
                    decl_scope: scope,
                })
            }
            Some(Binding::Global(mangled, _)) => Some(BindingId::Global(mangled)),
            Some(Binding::Function(_)) => None,
            None => self
                .declared_value(symbol)
                .map(|value| BindingId::Global(value.mangled_name.clone())),
        }
    }
}

/// The value the read `kind` reads through or views, one step down.
fn receiver_of(kind: &TypedExprKind) -> Option<ExprId> {
    match kind {
        TypedExprKind::FieldAccess { receiver: id, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver: id, .. }
        | TypedExprKind::IndexAccess { receiver: id, .. }
        | TypedExprKind::Cast { value: id, .. }
        | TypedExprKind::NonNullAssert { value: id }
        | TypedExprKind::Narrowed { source: id, .. } => Some(*id),
        _ => None,
    }
}
