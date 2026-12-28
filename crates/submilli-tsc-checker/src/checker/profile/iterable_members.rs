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
//! at each step, unless a subclass gives its own: this module knows whether
//! the program has one ([`Checker::subclass_redeclares`]).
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

/// The container of [`CONTAINERS`] and the method of [`ENTRIES_METHODS`] that a
/// class of the program may give its own form of, each pair once.
#[derive(Default)]
pub(super) struct Redeclared(FxHashSet<(&'static str, &'static str)>);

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
        let iterator = self.get_global_type(ITERATOR, 1, false);
        if iterator == self.empty_generic_type || !self.is_reference_to_type(source, iterator) {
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

    /// Whether a class of the program, or a package's, that may extend the
    /// prelude's container `container` (or the one it is the read-only view
    /// of) may declare a member `method`: a value of the container's type may
    /// then be one whose entries something else holds. The classes are read
    /// once.
    pub(super) fn subclass_redeclares(&mut self, container: &str, method: &str) -> bool {
        if self.strict_check.redeclared.is_none() {
            self.strict_check.redeclared = Some(self.redeclared_entries());
        }
        let container = container.strip_prefix("Readonly").unwrap_or(container);
        self.strict_check
            .redeclared
            .as_ref()
            .is_some_and(|Redeclared(pairs)| {
                pairs
                    .iter()
                    .any(|&(of, name)| of == container && name == method)
            })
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
            let methods: Vec<&'static str> = ENTRIES_METHODS
                .into_iter()
                .filter(|method| {
                    let method = ast.names.intern(method);
                    computed
                        || symbol.is_some()
                            && self
                                .symbols
                                .iter(self.sym(symbol).members)
                                .any(|(name, _)| name == method)
                })
                .collect();
            if methods.is_empty() {
                continue;
            }
            for container in self.containers_it_may_extend(class) {
                redeclared
                    .0
                    .extend(methods.iter().map(|&method| (*container, method)));
            }
        }
        redeclared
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
