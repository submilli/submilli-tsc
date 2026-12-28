//! The prelude's `Iterable<T>` as TypeScript's library types it (row
//! `named-iterator-protocol`, O-95; INT-186, D-1288), in `submilli` mode.
//!
//! TypeScript's `Iterable<T>` asks a value for `[Symbol.iterator]()`, which
//! its library declares on every array and on every iterator that a built-in
//! makes. The prelude's asks for `iterator()`: the prelude declares that on a
//! `Map`, a `Set`, a string and a `Uint8Array`, and not on an array, which
//! the runtime iterates all the same, nor on an `Iterator<T>`. So where a
//! relation or an inference looks for the prelude's `Iterable#iterator` in a
//! value that has no such member, this module names the member that stands
//! for it.
//!
//! The entries that a `Map`'s, a `Set`'s or an array's iterator gives are made
//! at each step, unless a subclass gives its own that does not: this module
//! knows whether the program has one ([`Checker::gives_made_entries`]), and
//! tells of a value's place what it gives so ([`Checker::as_given_by`], I-1704).
//!
//! What it does not own: how a value is iterated (`hook_named_iterator_protocol`),
//! and the strict relation of what it gives
//! ([`Checker::hook_readonly_container_view`]).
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

use super::relations::Undecided;
use crate::prelude::*;

/// The prelude's iteration protocol interface, `Iterable<T>`, whose one
/// member is `iterator(): Iterator<T>`.
pub(super) const ITERABLE: &str = "Iterable";

/// The member of [`ITERABLE`].
pub(super) const ITERATOR_METHOD: &str = "iterator";

/// The prelude's interface of what [`ITERATOR_METHOD`] returns.
const ITERATOR: &str = "Iterator";

/// The prelude's containers that a class may extend and whose iterators give
/// entries.
const CONTAINERS: [&str; 3] = ["Map", "Set", super::member_variance::ARRAY];

/// The methods of [`CONTAINERS`] that return an iterator of entries.
const ENTRIES_METHODS: [&str; 2] = ["entries", ITERATOR_METHOD];

/// The bases of a class that are followed to a container of the prelude's.
const MAX_BASES: usize = 64;

/// A container of [`CONTAINERS`] and a method of [`ENTRIES_METHODS`].
type EntriesOf = (&'static str, &'static str);

/// The forms that the classes of the program may give the methods of the
/// containers they may extend.
#[derive(Default)]
pub(super) struct Redeclared {
    /// Each method declared; none for a member that is no method with a body,
    /// or whose name may be computed.
    forms: FxHashMap<EntriesOf, Vec<Option<Node>>>,
    /// Whether each form makes the entries it gives, where that was asked; so
    /// it is taken while it is asked.
    made: FxHashMap<EntriesOf, bool>,
}

impl Checker<'_> {
    /// Row `named-iterator-protocol` (O-95): the member of `source` that
    /// stands for `asked`, a member of a type it is related to or inferred
    /// from, where `found` is the pin's (none: it has none of the name).
    ///
    /// Where `asked` is the prelude's `Iterable#iterator`, an array, a tuple
    /// or an interface over one gives its `[Symbol.iterator]`, and an
    /// `Iterator<T>` the member of an `Iterable<T>`: the iterators of
    /// TypeScript's library iterate themselves. A walk of the layer that pairs
    /// the members of two related types asks it as the relation does.
    #[inline]
    pub fn hook_iterable_member(
        &mut self,
        source: TypeId,
        found: SymbolId,
        asked: SymbolId,
    ) -> SymbolId {
        if found.is_some() || !self.is_the_iterables_member(asked) {
            return found;
        }
        let name = self.get_property_name_for_known_symbol_name(ITERATOR_METHOD);
        let own = self.get_property_of_type(source, &self.ast.names.intern(&name));
        if own.is_some() {
            return if self.sym(own).flags.intersects(SymbolFlags::OPTIONAL) {
                found
            } else {
                own
            };
        }
        self.iterable_of_iterator(source).map_or(found, |iterable| {
            self.get_property_of_type(iterable, &self.ast.names.intern(ITERATOR_METHOD))
        })
    }

    /// Row `named-iterator-protocol` (O-95): whether `source`, which has no
    /// member of the weak type `target`'s names, has by
    /// [`Self::hook_iterable_member`] the member that `target` asks for
    /// (`const p: Partial<Iterable<number>> = [1]`).
    #[inline]
    pub(crate) fn hook_common_iterable_member(&mut self, source: TypeId, target: TypeId) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let name = self.ast.names.intern(ITERATOR_METHOD);
        let asked = self.get_property_of_type(target, &name);
        asked.is_some()
            && self
                .hook_iterable_member(source, SymbolId::NIL, asked)
                .is_some()
    }

    /// Row `named-iterator-protocol` (O-95): [`Self::hook_iterable_member`]
    /// where the pin infers from `source` to a type whose member is `asked`,
    /// and the other way round: the prelude's `Iterable#iterator` stands for
    /// the `[Symbol.iterator]` of an array. By it the context `Iterable<T>` of
    /// a call that makes a `U[]` says what `U` is, as in TypeScript
    /// (`const e: Iterable<[string, number]> = xs.map((x) => [x, 1])`).
    #[inline]
    pub(crate) fn hook_iterable_inferred_member(
        &mut self,
        source: TypeId,
        found: SymbolId,
        asked: SymbolId,
    ) -> SymbolId {
        if found.is_some() || self.compiler_options.submilli_scope().is_none() {
            return found;
        }
        let ast = self.ast;
        let asked_name = ast.names.text(&self.sym(asked).name);
        if !asked_name.starts_with(INTERNAL_SYMBOL_NAME_PREFIX) {
            return self.hook_iterable_member(source, found, asked);
        }
        if asked_name != self.get_property_name_for_known_symbol_name(ITERATOR_METHOD) {
            return found;
        }
        let own = self.get_property_of_type(source, &ast.names.intern(ITERATOR_METHOD));
        if own.is_some() && self.is_the_iterables_member(own) {
            own
        } else {
            found
        }
    }

    /// The `T` of the prelude's `Iterable<T>` whose member `iterator` the type
    /// `ty` has: that interface, one that extends it, or a mapped type of it;
    /// none for any other type.
    pub fn iterated_of_iterable(&mut self, ty: TypeId) -> Option<TypeId> {
        let member = self.get_property_of_type(ty, &self.ast.names.intern(ITERATOR_METHOD));
        if member.is_nil() || !self.is_the_iterables_member(member) {
            return None;
        }
        let method = self.get_type_of_symbol(member);
        let signatures = self.get_signatures_of_type(method, SignatureKind::CALL);
        let [signature] = &*signatures else {
            return None;
        };
        let iterator = self.get_return_type_of_signature(*signature);
        let generic = self.get_global_type(ITERATOR, 1, false);
        if generic == self.empty_generic_type || !self.is_reference_to_type(iterator, generic) {
            return None;
        }
        self.get_type_arguments(iterator).first().copied()
    }

    /// Whether `member` is the prelude's `Iterable#iterator`, an instance's
    /// or one an interface inherits.
    fn is_the_iterables_member(&mut self, member: SymbolId) -> bool {
        if self.compiler_options.submilli_scope().is_none()
            || self.ast.names.text(&self.sym(member).name) != ITERATOR_METHOD
        {
            return false;
        }
        let ast = self.ast;
        let Some(&declaration) = self.sym(member).declarations.first() else {
            return false;
        };
        let owner = declaration.parent(ast);
        if owner.is_nil()
            || owner.kind(ast) != SyntaxKind::InterfaceDeclaration
            || !self.is_prelude_declaration(declaration)
        {
            return false;
        }
        let iterable = self.get_global_symbol(ITERABLE, SymbolFlags::TYPE, None);
        iterable.is_some() && self.sym(iterable).declarations.contains(&owner)
    }

    /// The `Iterable<T>` that the prelude's `Iterator<T>` `source` is taken
    /// as; none for any other type (a class that implements the interface is
    /// iterated by no `for…of` either, D-797).
    fn iterable_of_iterator(&mut self, source: TypeId) -> Option<TypeId> {
        if !self.is_the_iterator(source) {
            return None;
        }
        let iterated = self.get_type_arguments(source).first().copied()?;
        let iterable = self.get_global_symbol(ITERABLE, SymbolFlags::TYPE, None);
        if iterable.is_nil() {
            return None;
        }
        let iterable = self.get_declared_type_of_symbol(iterable);
        // (The two type parameters the pin's protocol adds are unused.)
        let parameters = self
            .ty(iterable)
            .data
            .as_interface_type()?
            .type_parameters()
            .len();
        let mut arguments = vec![iterated];
        arguments.resize(parameters, self.unknown_type);
        Some(self.create_type_reference(iterable, &arguments))
    }

    /// Whether the method `method` of a value of the prelude's container
    /// `container` (or of the one it is the read-only view of) makes each entry
    /// it gives: the library's does; so must each form of it that a class of
    /// the program, or a package's, declares where the class may extend the
    /// container, for the value may be one of the class. The classes are read
    /// once; what a form gives is told where the file is checked. A program of
    /// several files is not asked: a form of a file that is not checked yet tells
    /// nothing, and the answer would be the files' order's (I-1856).
    pub(super) fn gives_made_entries(
        &mut self,
        container: &str,
        method: &str,
    ) -> Result<bool, Undecided> {
        if self.strict_check.redeclared.is_none() {
            self.strict_check.redeclared = Some(self.redeclared_entries());
        }
        let container = container.strip_prefix("Readonly").unwrap_or(container);
        let Some(redeclared) = &self.strict_check.redeclared else {
            return Ok(false);
        };
        let declared = redeclared
            .forms
            .iter()
            .find(|&(&(of, name), _)| of == container && name == method);
        let Some((&asked, forms)) = declared else {
            return Ok(true);
        };
        if let Some(&known) = redeclared.made.get(&asked) {
            return Ok(known);
        }
        let Some(forms) = forms.iter().copied().collect::<Option<Vec<Node>>>() else {
            return Ok(false);
        };
        let ast = self.ast;
        let written = self
            .files
            .iter()
            .filter(|&&file| !with_source_file_info(ast, file, |info| info.is_declaration_file));
        if written.count() > 1 {
            return Ok(false);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        // (A form may call the method of another value, `new Map(this)
        // .entries()`: a call that ends, whose entries are made if every form
        // makes them. So that is assumed, and where it does not hold, all that
        // was told by it is asked again: an answer it was told by is
        // dropped but where it is that none are made.)
        self.note_made_entries(asked, true);
        let made = forms.into_iter().all(|form| self.makes_its_entries(form));
        if !made {
            self.build_types_again();
            if let Some(redeclared) = &mut self.strict_check.redeclared {
                redeclared.made.retain(|_, made| !*made);
            }
            self.note_made_entries(asked, false);
        }
        Ok(made)
    }

    fn note_made_entries(&mut self, asked: EntriesOf, made: bool) {
        if let Some(redeclared) = &mut self.strict_check.redeclared {
            redeclared.made.insert(asked, made);
        }
    }

    /// The type `place` of a place that holds the value `value`, of the type
    /// `source`, as the value gives it: where the place is the prelude's
    /// `Iterable` or `Iterator` and the value makes each entry it gives, a
    /// `Map` or an iterator of the library's, those entries are held where they
    /// are given and not at the place; else `place` itself.
    pub(super) fn as_given_by(
        &mut self,
        value: Node,
        source: TypeId,
        place: TypeId,
    ) -> Result<TypeId, Undecided> {
        let Some((view, entry)) = self.entries_view(place) else {
            return Ok(place);
        };
        for member in self.union_members(source) {
            let made = if self.map_like(member).is_some() {
                self.gives_made_entries("Map", ITERATOR_METHOD)?
            } else {
                self.is_the_iterator(member) && self.is_iterator_of_made(value)?
            };
            if !made {
                return Ok(place);
            }
        }
        let held = self.with_tuples_held(entry);
        let mut arguments = self.get_type_arguments(place).to_vec();
        if let Some(first) = arguments.first_mut() {
            *first = held;
        }
        Ok(self.create_type_reference(view, &arguments))
    }

    /// The generic type and the `T` of the type `place`, the prelude's
    /// `Iterable<T>` or `Iterator<T>` whose `T` may be a tuple; none for any
    /// other.
    fn entries_view(&mut self, place: TypeId) -> Option<(TypeId, TypeId)> {
        let view = self.reference_target(place)?;
        let symbol = self.ty(view).symbol;
        if symbol.is_nil() {
            return None;
        }
        let name = [ITERABLE, ITERATOR]
            .into_iter()
            .find(|&name| self.ast.names.text(&self.sym(symbol).name) == name)?;
        if self.get_global_symbol(name, SymbolFlags::TYPE, None) != symbol
            || !self.declared_by_the_prelude(symbol)
        {
            return None;
        }
        let entry = self.get_type_arguments(place).first().copied()?;
        self.union_members(entry)
            .into_iter()
            .any(|member| self.is_tuple_type(member))
            .then_some((view, entry))
    }

    /// The reference to the prelude's `Map` or `ReadonlyMap` whose entries a
    /// value of the type `ty` gives.
    pub(super) fn map_like(&mut self, ty: TypeId) -> Option<TypeId> {
        self.prelude_container_base(ty, "Map")
            .or_else(|| self.readonly_map(ty))
    }

    /// Whether `ty` is the prelude's `Iterator<T>`.
    pub(super) fn is_the_iterator(&mut self, ty: TypeId) -> bool {
        let iterator = self.get_global_type(ITERATOR, 1, false);
        iterator != self.empty_generic_type && self.is_reference_to_type(ty, iterator)
    }

    /// What the classes of the program with a base redeclare.
    fn redeclared_entries(&mut self) -> Redeclared {
        let ast = self.ast;
        let mut redeclared = Redeclared::default();
        for class in classes_with_a_base(ast, &self.files) {
            let computed = class.members(ast).iter().any(|member| {
                let name = member.name(ast);
                name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName
            });
            let symbol = self.get_symbol_of_declaration(class);
            let mut forms: Vec<(&'static str, Option<Node>)> = Vec::new();
            for method in ENTRIES_METHODS {
                let name = ast.names.intern(method);
                let member = if symbol.is_some() {
                    self.symbols.get(self.sym(symbol).members, &name)
                } else {
                    SymbolId::NIL
                };
                if computed {
                    forms.push((method, None));
                } else if member.is_some() {
                    let form = self.sym(member).value_declaration;
                    let is_method = form.is_some()
                        && form.kind(ast) == SyntaxKind::MethodDeclaration
                        && form.body(ast).is_some();
                    forms.push((method, is_method.then_some(form)));
                }
            }
            if forms.is_empty() {
                continue;
            }
            for container in self.containers_it_may_extend(class) {
                for &(method, form) in &forms {
                    let declared = redeclared.forms.entry((*container, method));
                    declared.or_default().push(form);
                }
            }
        }
        redeclared
    }

    /// Whether the class that holds `node`, a `super`, extends the prelude's
    /// container `container` by its name, so that what `super` has is the
    /// library's, whatever the program's classes declare.
    pub(super) fn is_the_librarys_super(&mut self, node: Node, container: &str) -> bool {
        let ast = self.ast;
        let class = get_containing_class(ast, node);
        if class.is_nil() {
            return false;
        }
        let heritage = get_class_extends_heritage_element(ast, class);
        if heritage.is_nil() {
            return false;
        }
        let base = skip_parentheses(ast, heritage.expression(ast));
        if !is_entity_name_expression(ast, base) {
            return false;
        }
        let symbol = self.resolve_entity_name(base, SymbolFlags::VALUE, true, false, Node::NIL);
        symbol.is_some()
            && self.declared_by_the_prelude(symbol)
            && ast.names.text(&self.sym(symbol).name) == container
    }

    /// The containers of the prelude's that the class `class` may extend, by
    /// the names its bases are written by: every one where a base is another
    /// expression than a class or its name (a mixin's parameter), for no type
    /// is resolved here, as the relation that asks may be a part of the class.
    fn containers_it_may_extend(&mut self, class: Node) -> &'static [&'static str] {
        let ast = self.ast;
        let mut class = class;
        for _ in 0..MAX_BASES {
            let heritage = get_class_extends_heritage_element(ast, class);
            if heritage.is_nil() {
                return &[];
            }
            let base = skip_parentheses(ast, heritage.expression(ast));
            if is_class_like(ast, base) {
                class = base;
                continue;
            }
            if !is_entity_name_expression(ast, base) {
                return &CONTAINERS;
            }
            let symbol = self.resolve_entity_name(base, SymbolFlags::VALUE, true, false, Node::NIL);
            if symbol.is_nil() {
                return &CONTAINERS;
            }
            if self.declared_by_the_prelude(symbol) {
                let name = ast.names.text(&self.sym(symbol).name);
                let extended = CONTAINERS.iter().position(|&container| container == name);
                return extended
                    .and_then(|at| CONTAINERS.get(at..=at))
                    .unwrap_or_default();
            }
            let declaration = self.sym(symbol).value_declaration;
            if declaration.is_nil() || !is_class_like(ast, declaration) {
                return &CONTAINERS;
            }
            class = declaration;
        }
        &CONTAINERS
    }

    /// The type of what the prelude's `Iterable` gives of the array, the
    /// tuple or the interface over one `source`, held where the array holds
    /// it; none for any other type.
    pub(super) fn iterated_of_array(&mut self, source: TypeId) -> Option<TypeId> {
        let array = if self.is_array_type(source) || self.is_tuple_type(source) {
            source
        } else {
            self.prelude_container_base(source, super::member_variance::ARRAY)?
        };
        let number = self.number_type;
        Some(self.get_index_type_of_type(array, number)).filter(|element| element.is_some())
    }
}

/// The classes of `files` that extend another, by one walk of them; an
/// interface and a type hold none.
fn classes_with_a_base(ast: &Ast, files: &[Node]) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = files.to_vec();
    while let Some(node) = pending.pop() {
        // (A base is an expression, which may hold a class.)
        let is_type =
            is_type_node(ast, node) && node.kind(ast) != SyntaxKind::ExpressionWithTypeArguments;
        if is_type || node.kind(ast) == SyntaxKind::InterfaceDeclaration {
            continue;
        }
        if is_class_like(ast, node) && get_class_extends_heritage_element(ast, node).is_some() {
            found.push(node);
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    found
}
