//! `instantiate_type` and its workers for object, conditional, mapped and alias
//! types, signatures, index infos and symbol tables, with the depth limit and the
//! active mapper cache. The mapper's own reads are `checker/instantiation/mapper.rs`.

use crate::checker::work::MEMBER_STEPS;
use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:21051 instantiateSignature
    pub fn instantiate_signature(&mut self, sig: SignatureId, m: MapperId) -> SignatureId {
        let erase = m == self.permissive_mapper;
        self.instantiate_signature_ex(sig, m, erase /*eraseTypeParameters*/)
    }

    // Go: checker/checker.go:21055 instantiateSignatureEx
    // PORT: the source lists are read by index instead of cloned (no call
    // below changes the lists of `sig`), and the new lists move into the
    // signature through `new_signature_owned`.
    pub fn instantiate_signature_ex(
        &mut self,
        sig: SignatureId,
        m: MapperId,
        erase_type_parameters: bool,
    ) -> SignatureId {
        let mut m = m;
        let mut fresh_type_parameters: Vec<TypeId> = Vec::new();
        let type_parameter_count = self.sig(sig).type_parameters.len();
        if type_parameter_count != 0 && !erase_type_parameters {
            // First create a fresh set of type parameters, then include a mapping from the old to the
            // new type parameters in the mapper function. Finally store this mapper in the new type
            // parameters such that we can use it when instantiating constraints.
            fresh_type_parameters.reserve_exact(type_parameter_count);
            for i in 0..type_parameter_count {
                let tp = self.sig(sig).type_parameters[i];
                let fresh = self.clone_type_parameter(tp);
                fresh_type_parameters.push(fresh);
            }
            // PORT: `new_type_mapper(sig.type_parameters, fresh)` inlined,
            // so the array form copies the source list straight from the
            // signature into the mapper (the copy `new_array_type_mapper`
            // makes) and the single form copies nothing.
            let fresh_mapper = if type_parameter_count == 1 {
                let source = self.sig(sig).type_parameters[0];
                self.new_simple_type_mapper(source, fresh_type_parameters[0])
            } else {
                let sources: SharedList<TypeId> = self.sig(sig).type_parameters.as_slice().into();
                let targets: SharedList<TypeId> = fresh_type_parameters.as_slice().into();
                self.new_array_type_mapper_shared(sources, targets)
            };
            m = self.combine_type_mappers(fresh_mapper, m);
            for &tp in &fresh_type_parameters {
                self.ty_mut(tp).as_type_parameter_mut().mapper = m;
            }
        }
        // Don't compute resolvedReturnType and resolvedTypePredicate now,
        // because using `mapper` now could trigger inferences to become fixed. (See `createInferenceContext`.)
        // See GH#17600.
        let (sig_flags, sig_declaration, sig_this_parameter, sig_min_argument_count) = {
            let s = self.sig(sig);
            (
                s.flags,
                s.declaration,
                s.this_parameter,
                s.min_argument_count,
            )
        };
        let this_parameter = self.instantiate_symbol(sig_this_parameter, m);
        // PORT: `instantiate_symbols(sig.parameters, m)`: every parameter is
        // instantiated once, in order. Go may return the input slice when
        // nothing changes; the Rust signature owns its list either way.
        let parameter_count = self.sig(sig).parameters.len();
        let mut parameters: Vec<SymbolId> = Vec::with_capacity(parameter_count);
        for i in 0..parameter_count {
            let parameter = self.sig(sig).parameters[i];
            let instantiated = self.instantiate_symbol(parameter, m);
            parameters.push(instantiated);
        }
        let result = self.new_signature_owned(
            sig_flags & SignatureFlags::PROPAGATING_FLAGS,
            sig_declaration,
            fresh_type_parameters,
            this_parameter,
            parameters,
            TypeId::NIL,          /*resolvedReturnType*/
            TypePredicateId::NIL, /*resolvedTypePredicate*/
            sig_min_argument_count,
        );
        let r = self.sig_mut(result);
        r.target = sig;
        r.mapper = m;
        result
    }

    // Go: checker/checker.go:21078 instantiateIndexInfo
    pub fn instantiate_index_info(&mut self, info: IndexInfoId, m: MapperId) -> IndexInfoId {
        let value_type = self.index_info(info).value_type;
        let new_value_type = self.instantiate_type(value_type, m);
        if new_value_type == value_type {
            return info;
        }
        let (key_type, is_readonly, declaration, components) = {
            let i = self.index_info(info);
            (
                i.key_type,
                i.is_readonly,
                i.declaration,
                i.components.clone(),
            )
        };
        self.new_index_info(
            key_type,
            new_value_type,
            is_readonly,
            declaration,
            &components,
        )
    }

    // Go: checker/checker.go:21174 createInstantiatedSymbolTable
    pub fn create_instantiated_symbol_table(
        &mut self,
        symbols: &[SymbolId],
        m: MapperId,
    ) -> SymbolTable {
        if symbols.is_empty() {
            return SymbolTable::NIL;
        }
        let result = self.symbols.new_table_with_capacity(symbols.len());
        for &symbol in symbols {
            let name = self.sym(symbol).name.clone();
            let instantiated = self.instantiate_symbol(symbol, m);
            self.symbols.set(result, &name, instantiated);
        }
        result
    }

    // Go: checker/checker.go:21185 instantiateSymbolTable
    pub fn instantiate_symbol_table(&mut self, symbols: SymbolTable, m: MapperId) -> SymbolTable {
        if self.symbols.len(symbols) == 0 {
            return SymbolTable::NIL;
        }
        let result = self
            .symbols
            .new_table_with_capacity(self.symbols.len(symbols));
        // PERF: the snapshot of the table (the loop calls `&mut self`
        // methods) goes on the stack when it is small, in place of the
        // `entries()` Vec. Same entries in the same order.
        let entries: SmallVec<[(Name, SymbolId); 16]> = self.symbols.iter(symbols).collect();
        for (id, symbol) in entries {
            if self.is_named_member(symbol, &id) {
                let instantiated = self.instantiate_symbol(symbol, m);
                self.symbols.set(result, &id, instantiated);
            }
        }
        result
    }

    // Go: checker/checker.go:21198 instantiateSymbol
    pub fn instantiate_symbol(&mut self, symbol: SymbolId, m: MapperId) -> SymbolId {
        if symbol.is_nil() {
            return SymbolId::NIL;
        }
        let mut symbol = symbol;
        let mut m = m;
        let (links_resolved_type, links_write_type, links_target, links_mapper, links_name_type) = {
            let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
            (
                links.resolved_type,
                links.write_type,
                links.target,
                links.mapper,
                links.name_type,
            )
        };
        if m.is_some() && self.mapper(m).maps_this_only() && self.is_thisless(symbol) {
            return symbol;
        }
        // If the type of the symbol is already resolved, and if that type could not possibly
        // be affected by instantiation, simply return the symbol itself.
        if links_resolved_type.is_some() && !self.could_contain_type_variables(links_resolved_type)
        {
            if !self.sym(symbol).flags.intersects(SymbolFlags::SET_ACCESSOR) {
                return symbol;
            }
            // If we're a setter, check writeType.
            if links_write_type.is_some() && !self.could_contain_type_variables(links_write_type) {
                return symbol;
            }
        }
        // Create a new transient symbol that shares the underlying data with the original symbol.
        // PERF (instfast1): the source symbol is read once for the test and
        // the copy when it is not an instantiation itself (99% of the calls).
        let source = self.sym(symbol);
        let full = if source.check_flags.intersects(CheckFlags::INSTANTIATED) {
            // If symbol being instantiated is itself a instantiation, fetch the original target and combine the
            // type mappers. This ensures that original type identities are properly preserved and that aliases
            // always reference a non-aliases.
            symbol = links_target;
            m = self.combine_type_mappers(links_mapper, m);
            instantiated_symbol_of(self.sym(symbol))
        } else {
            instantiated_symbol_of(source)
        };
        self.symbol_count += 1;
        let result = self.symbols.push_symbol(full);
        // PERF: Go `Get` and then sets three fields. `result` is new, so its
        // record is added once with every field set.
        self.value_symbol_links.insert_new_by_id(
            &self.symbols,
            result,
            ValueSymbolLinks {
                target: symbol,
                mapper: m,
                name_type: links_name_type,
                ..ValueSymbolLinks::default()
            },
        );
        result
    }
}

/// The new symbol of Go `instantiateSymbol` for source `s`: its flags with
/// TRANSIENT, the check flags it keeps with INSTANTIATED, and the data that
/// Go `newSharedDataSymbol` (checker.go:14346, #64691) shares with `s`: name,
/// declarations, value declaration, parent, members, exports and export
/// symbol. Go calls newSharedDataSymbol and then sets the check flags; the
/// port builds the full symbol and pushes it once.
/// PORT: Go shares one `symbolData`, so a later set on either symbol writes
/// both. Here the instance gets a copy (a `SymbolTable` is an id, so the
/// tables themselves are shared). The copy reads the same as the shared data
/// because no Go setter writes these fields of a symbol after it can be
/// instantiated: every setter writes a symbol that its own function made,
/// or a merge or late-bind target before its members are resolved (the
/// #64691 setter audit, bump E lane L3 report).
#[inline(always)]
pub(crate) fn instantiated_symbol_of(s: &Symbol) -> Symbol {
    Symbol {
        flags: s.flags | SymbolFlags::TRANSIENT,
        check_flags: CheckFlags::INSTANTIATED
            | s.check_flags
                & (CheckFlags::READONLY
                    | CheckFlags::LATE
                    | CheckFlags::OPTIONAL_PARAMETER
                    | CheckFlags::REST_PARAMETER),
        name: s.name.clone(),
        declarations: s.declarations.clone(),
        value_declaration: s.value_declaration,
        members: s.members,
        exports: s.exports,
        parent: s.parent,
        export_symbol: s.export_symbol,
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:22597 instantiateType
    // PERF (instfast1): a copy of `instantiate_type_with_alias` with no
    // alias (all but a few hundred calls on T3 server), so it has no alias
    // tests and no alias drop.
    #[inline(never)]
    pub fn instantiate_type(&mut self, t: TypeId, m: MapperId) -> TypeId {
        self.instantiate_type_with_alias_impl(t, m, None /*alias*/)
    }

    // Go: checker/checker.go:22601 instantiateTypeWithAlias
    #[inline(never)]
    pub fn instantiate_type_with_alias(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        self.instantiate_type_with_alias_impl(t, m, alias.as_ref())
    }

    /// The body of `instantiate_type` and `instantiate_type_with_alias`.
    /// The alias is borrowed (a plain pointer, so the no-alias copy folds
    /// it away), and the worker gets its own `Rc`.
    #[inline(always)]
    fn instantiate_type_with_alias_impl(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<&Rc<TypeAlias>>,
    ) -> TypeId {
        // Check for type variables in the alias, so things like `type Brand<T> = number & {}` can potentially be copied with new alias type args, despite them being unreferenced.
        // This is the behavior most people using aliases expect, and prevents the cache from leaking type parameters outside their scope of validity.
        // tests/cases/compiler/declarationEmitArrowFunctionNoRenaming.ts contains an example of this, which previously only worked in strada via some input node reuse logic instead.
        if t.is_nil() || m.is_nil() {
            return t;
        }
        // PERF: read before the `could_contain_type_variables` call, so the
        // type parameter test below needs no second read (a type's flags
        // never change).
        let is_type_parameter = self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER);
        let could_contain = self.could_contain_type_variables(t) || {
            // PORT: the alias list does not change after the type is made, so
            // it is read by index instead of copied.
            let count = self.ty(t).alias.type_arguments().len();
            (0..count).any(|i| {
                let a = self.ty(t).alias.type_arguments()[i];
                self.could_contain_type_variables(a)
            })
        };
        if !could_contain {
            return t;
        }
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        if self.instantiation_stack.len() == 100 || self.instantiation_count >= 5_000_000 {
            return self.instantiation_depth_limit(t);
        }
        let index = self.find_active_mapper(m);
        if index == -1 {
            self.push_active_mapper(m);
        }
        // PERF: a key with no alias is `t` itself, in the `plain` map
        // (`ActiveMapperCache`). `None` here means that key. A key with an
        // alias is made in Go's place even when no lookup follows: it gives
        // the alias symbol its id (`get_symbol_id`).
        let alias_key = alias.map(|alias| {
            let mut b = KeyBuilder::default();
            b.write_type(t);
            b.write_alias(&self.symbols, Some(alias));
            b.hash()
        });
        // PERF (instfast1): a mapper that was not active got a new cache at
        // the top, and the caches past the active length are always empty
        // (`pop_active_mapper`), so Go's lookup in it always misses and is
        // skipped. Only an active mapper's cache gets the result.
        let mut cache_key: Option<(usize, Option<CacheHashKey>)> = None;
        if index == -1 {
            debug_assert!(
                self.active_type_mappers_caches[self.active_mappers.len() - 1].is_empty()
            );
        } else {
            let cache_index = index as usize;
            let cache = &self.active_type_mappers_caches[cache_index];
            let cached = match &alias_key {
                None => cache.get_plain(t),
                Some(key) => cache.aliased.get(key),
            };
            if let Some(&cached_type) = cached {
                return cached_type;
            }
            cache_key = Some((cache_index, alias_key));
        }
        self.total_instantiation_count += 1;
        self.instantiation_count += 1;
        self.instantiation_stack.push(t);
        // PERF (instfast1): a type parameter (about 43% of the misses on T3
        // server) is the first case of `instantiate_type_worker`, done here
        // without its frame. The alias is not used there either.
        let result = if is_type_parameter {
            self.get_mapped_type(t, m)
        } else {
            self.instantiate_type_worker(t, m, alias.cloned())
        };
        match cache_key {
            None => self.pop_active_mapper(),
            Some((cache_index, alias_key)) => {
                let cache = &mut self.active_type_mappers_caches[cache_index];
                match alias_key {
                    None => cache.insert_plain(t, result),
                    Some(key) => {
                        cache.aliased.insert(key, result);
                    }
                }
            }
        }
        self.instantiation_stack.pop();
        result
    }

    /// The depth and count limit of Go `instantiateTypeWithAlias`: reports
    /// the circular types (or the depth) and gives the error type.
    // PERF: out of line, so `instantiate_type_with_alias` keeps a small
    // frame.
    #[cold]
    #[inline(never)]
    fn instantiation_depth_limit(&mut self, t: TypeId) -> TypeId {
        // We have reached 100 recursive type instantiations, or 5M type instantiations caused by the same statement
        // or expression. There is a very high likelihood we're dealing with a combination of infinite generic types
        // that perpetually generate new type identities, so we stop the recursion here by yielding the error type.
        // constvar1: `ConstTypeVariableMemo` (a guard that Go's model does not need).
        self.const_type_variable_memo.mark += 1;
        let circular_type_names = self.get_circular_type_names();
        let current_node = self.current_node;
        // SUBMILLI INTERVENTION (D-907): the reported error is kept for the
        // lowering (`note_instantiation_limit`, I-108); the branches report
        // as before.
        let reported = if circular_type_names.len() == 1 {
            self.error(
                current_node,
                diag::Instantiations_of_type_0_appear_infinitely_circular,
                args![circular_type_names[0].clone()],
            )
        } else if circular_type_names.len() > 1 {
            self.error(
                current_node,
                diag::Instantiations_of_the_following_types_appear_infinitely_circular_Colon_0,
                args![quoted_and_comma_separated(&circular_type_names)],
            )
        } else {
            self.error(
                current_node,
                diag::Type_instantiation_is_excessively_deep_and_possibly_infinite,
                args![],
            )
        };
        self.note_instantiation_limit(&reported);
        self.error_type
    }

    // Go: checker/checker.go:22652 getCircularTypeNames
    pub fn get_circular_type_names(&mut self) -> Vec<String> {
        let mut type_counts: FxHashMap<TypeId, i32> = FxHashMap::default();
        let mut circular_type_names: Vec<String> = Vec::new();
        let instantiation_stack = self.instantiation_stack.clone();
        for t in instantiation_stack {
            let count = type_counts.entry(t).or_insert(0);
            *count += 1;
            if *count == 3 {
                let mut symbol = self.ty(t).symbol;
                if let Some(alias) = &self.ty(t).alias {
                    symbol = alias.symbol;
                }
                if symbol.is_some() && {
                    let name = &self.sym(symbol).name;
                    !name.is_empty() && !name.is_internal()
                } {
                    let name = self.symbol_to_string_exported(symbol);
                    if !circular_type_names.contains(&name) {
                        circular_type_names.push(name);
                    }
                }
            }
        }
        circular_type_names
    }

    // Go: checker/checker.go:22672 pushActiveMapper
    // PORT: like Go, cleared maps stay in `active_type_mappers_caches` past
    // the active length for reuse. The active length is
    // `active_mappers.len()`; maps past it are always empty.
    pub fn push_active_mapper(&mut self, mapper: MapperId) {
        let last_index = self.active_mappers.len();
        self.active_mappers.push(mapper);
        if last_index >= self.active_type_mappers_caches.len() {
            self.active_type_mappers_caches
                .push(ActiveMapperCache::default());
        }
    }

    // Go: checker/checker.go:22687 popActiveMapper
    pub fn pop_active_mapper(&mut self) {
        // PORT: clearing costs time in the map capacity, so a mostly empty
        // large map is dropped instead. Both maps of the cache get this rule.
        fn drop_or_clear<K, V, S: Default>(map: &mut std::collections::HashMap<K, V, S>) {
            if map.capacity() > 256 && map.len() < map.capacity() / 8 {
                *map = std::collections::HashMap::default();
            } else if !map.is_empty() {
                map.clear();
            }
        }
        self.active_mappers.pop();
        // Clear the map, but leave it in the list for later reuse.
        let cache = &mut self.active_type_mappers_caches[self.active_mappers.len()];
        // The same rule on `plain`, when it has keys that were not recorded.
        cache.clear_plain(true);
        drop_or_clear(&mut cache.aliased);
    }

    // Go: checker/checker.go:22697 findActiveMapper
    pub fn find_active_mapper(&self, mapper: MapperId) -> i32 {
        match self.active_mappers.iter().rposition(|&m| m == mapper) {
            Some(i) => i as i32,
            None => -1,
        }
    }

    // Go: checker/checker.go:22701 clearActiveMapperCaches
    // PORT: Go `popActiveMapper` reslices `activeTypeMappersCaches` to the
    // active length, so Go clears only the active caches. Here the caches
    // past `active_mappers.len()` stay in the list for reuse and are always
    // empty (`pop_active_mapper` clears them), so they are skipped too.
    pub fn clear_active_mapper_caches(&mut self) {
        let active = self.active_mappers.len();
        debug_assert!(
            self.active_type_mappers_caches[active..]
                .iter()
                .all(ActiveMapperCache::is_empty)
        );
        for cache in &mut self.active_type_mappers_caches[..active] {
            cache.clear_plain(false);
            if !cache.aliased.is_empty() {
                cache.aliased.clear();
            }
        }
    }

    // Return true if the given type could possibly reference a type parameter for which
    // we perform type inference (i.e. a type parameter of a generic function). We cache
    // results for union and intersection types for performance reasons.
    // Go: checker/checker.go:22710 couldContainTypeVariablesWorker
    pub fn could_contain_type_variables_worker(&mut self, t: TypeId) -> bool {
        let flags = self.ty(t).flags;
        if !flags.intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE) {
            return false;
        }
        let object_flags = self.ty(t).object_flags;
        if object_flags.intersects(ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED) {
            return object_flags.intersects(ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES);
        }
        let result = flags.intersects(TypeFlags::INSTANTIABLE)
            || flags.intersects(TypeFlags::OBJECT)
                && !self.is_non_generic_top_level_type(t)
                && (object_flags.intersects(ObjectFlags::REFERENCE)
                    && (self.ty(t).as_type_reference().node.is_some() || {
                        let type_arguments = self.get_type_arguments(t);
                        type_arguments
                            .iter()
                            .any(|&a| self.could_contain_type_variables(a))
                    })
                    || object_flags.intersects(ObjectFlags::ANONYMOUS) && {
                        let symbol = self.ty(t).symbol;
                        // PORT: Go `t.symbol.Declarations != nil`; a nil
                        // declaration list is empty here.
                        symbol.is_some()
                            && self.sym(symbol).flags.intersects(
                                SymbolFlags::FUNCTION
                                    | SymbolFlags::METHOD
                                    | SymbolFlags::CLASS
                                    | SymbolFlags::TYPE_LITERAL
                                    | SymbolFlags::OBJECT_LITERAL,
                            )
                            && !self.sym(symbol).declarations.is_empty()
                    }
                    || object_flags.intersects(
                        ObjectFlags::MAPPED
                            | ObjectFlags::REVERSE_MAPPED
                            | ObjectFlags::OBJECT_REST_TYPE
                            | ObjectFlags::INSTANTIATION_EXPRESSION_TYPE,
                    ))
            || flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
                && !flags.intersects(TypeFlags::ENUM_LITERAL)
                && !self.is_non_generic_top_level_type(t)
                && {
                    (0..self.ty(t).types().len()).any(|i| {
                        let u = self.type_at(t, i);
                        self.could_contain_type_variables(u)
                    })
                };
        self.ty_mut(t).object_flags |= ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED
            | if result {
                ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES
            } else {
                ObjectFlags::NONE
            };
        result
    }

    // Go: checker/checker.go:22727 isNonGenericTopLevelType
    pub fn is_non_generic_top_level_type(&self, t: TypeId) -> bool {
        if let Some(alias) = self.ty(t).alias.as_deref() {
            if alias.type_arguments.is_empty() {
                let declaration = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    alias.symbol,
                    SyntaxKind::TypeAliasDeclaration,
                );
                return declaration.is_some()
                    && find_ancestor_or_quit(self.ast, declaration.parent(self.ast), |n: Node| {
                        match n.kind(self.ast) {
                            SyntaxKind::SourceFile => FindAncestorResult::FIND_ANCESTOR_TRUE,
                            SyntaxKind::ModuleDeclaration => {
                                FindAncestorResult::FIND_ANCESTOR_FALSE
                            }
                            _ => FindAncestorResult::FIND_ANCESTOR_QUIT,
                        }
                    })
                    .is_some();
            }
        }
        false
    }

    // Go: checker/checker.go:22746 instantiateTypeWorker
    pub fn instantiate_type_worker(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let mut alias = alias;
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return self.get_mapped_type(t, m);
        } else if flags.intersects(TypeFlags::OBJECT) {
            let object_flags = self.ty(t).object_flags;
            if object_flags
                .intersects(ObjectFlags::REFERENCE | ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
            {
                if object_flags.intersects(ObjectFlags::REFERENCE)
                    && self.ty(t).as_type_reference().node.is_nil()
                {
                    // PORT: Go `core.Same` on the `instantiateTypes` result
                    // is "no element changed" (`None`) here.
                    // PERF (instfast1): the stored list never changes, so it
                    // is detached once (`instantiate_types_if_changed`). An
                    // owned list is read in place.
                    let mut buf = SharedListBuf::<TypeId>::default();
                    let changed = match self
                        .ty(t)
                        .as_type_reference()
                        .resolved_type_arguments
                        .detach(&mut buf)
                    {
                        Some(list) => self.instantiate_types_if_changed(list, m),
                        None => {
                            let count =
                                self.ty(t).as_type_reference().resolved_type_arguments.len();
                            self.map_stored_types_if_changed(
                                t,
                                count,
                                |c, t, i| c.ty(t).as_type_reference().resolved_type_arguments[i],
                                &mut |c, a| c.instantiate_type(a, m),
                            )
                        }
                    };
                    let Some(new_type_arguments) = changed else {
                        return t;
                    };
                    let target = self.ty(t).target();
                    return self.create_normalized_type_reference(target, &new_type_arguments);
                }
                if object_flags.intersects(ObjectFlags::REVERSE_MAPPED) {
                    return self.instantiate_reverse_mapped_type(t, m);
                }
                return self.get_object_type_instantiation(t, m, alias);
            }
            return t;
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let mut source = t;
            if self.ty(t).flags.intersects(TypeFlags::UNION) {
                let origin = self.ty(t).as_union_type().origin;
                if origin.is_some()
                    && self
                        .ty(origin)
                        .flags
                        .intersects(TypeFlags::UNION_OR_INTERSECTION)
                {
                    source = origin;
                }
            }
            // PERF (instfast1): the constituents never change, so the list
            // is detached once (`instantiate_types_if_changed`). An owned
            // list is read in place.
            let mut buf = SharedListBuf::<TypeId>::default();
            let detached = self
                .ty(source)
                .as_union_or_intersection_type()
                .types
                .detach(&mut buf);
            let changed = match detached {
                Some(list) => self.instantiate_types_if_changed(list, m),
                None => {
                    let count = self.ty(source).types().len();
                    self.map_stored_types_if_changed(
                        source,
                        count,
                        Checker::type_at,
                        &mut |c, u| c.instantiate_type(u, m),
                    )
                }
            };
            if changed.is_none() && alias.symbol() == self.ty(t).alias.symbol() {
                return t;
            }
            let unchanged;
            let new_types: &[TypeId] = if let Some(types) = &changed {
                types
            } else if let Some(list) = detached {
                list
            } else {
                unchanged = self.ty(source).types_list();
                &unchanged
            };
            if alias.is_none() {
                let t_alias = self.ty(t).alias.clone();
                alias = self.instantiate_type_alias(t_alias, m);
            }
            if self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
                return self.get_intersection_type_ex(new_types, IntersectionFlags::NONE, alias);
            }
            return self.get_union_type_ex(
                new_types,
                UnionReduction::LITERAL,
                alias,
                TypeId::NIL, /*origin*/
            );
        } else if flags.intersects(TypeFlags::INDEX) {
            let target = self.ty(t).target();
            let instantiated = self.instantiate_type(target, m);
            return self.get_index_type(instantiated);
        } else if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            if alias.is_none() {
                let t_alias = self.ty(t).alias.clone();
                alias = self.instantiate_type_alias(t_alias, m);
            }
            let (object_type, index_type, access_flags) = {
                let d = self.ty(t).as_indexed_access_type();
                (d.object_type, d.index_type, d.access_flags)
            };
            let new_object_type = self.instantiate_type(object_type, m);
            let new_index_type = self.instantiate_type(index_type, m);
            return self.get_indexed_access_type_ex(
                new_object_type,
                new_index_type,
                access_flags,
                Node::NIL, /*accessNode*/
                alias,
            );
        } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let (texts, types) = {
                let d = self.ty(t).as_template_literal_type();
                (d.texts.clone(), d.types.clone())
            };
            let new_types = self.instantiate_types(&types, m);
            return self.get_template_literal_type(&texts, &new_types);
        } else if flags.intersects(TypeFlags::STRING_MAPPING) {
            let symbol = self.ty(t).symbol;
            let target = self.ty(t).as_string_mapping_type().target;
            let instantiated = self.instantiate_type(target, m);
            return self.get_string_mapping_type(symbol, instantiated);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            let conditional_mapper = self.ty(t).as_conditional_type().mapper;
            return self.get_conditional_type_instantiation_combined(
                t,
                conditional_mapper,
                m,
                false, /*forConstraint*/
                alias,
            );
        } else if flags.intersects(TypeFlags::SUBSTITUTION) {
            let (base_type, constraint) = {
                let d = self.ty(t).as_substitution_type();
                (d.base_type, d.constraint)
            };
            let new_base_type = self.instantiate_type(base_type, m);
            if self.is_no_infer_type(t) {
                return self.get_no_infer_type(new_base_type);
            }
            let new_constraint = self.instantiate_type(constraint, m);
            // A substitution type originates in the true branch of a conditional type and can be resolved
            // to just the base type in the same cases as the conditional type resolves to its true branch
            // (because the base type is then known to satisfy the constraint).
            if self
                .ty(new_base_type)
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
                && self.is_generic_type(new_constraint)
            {
                return self.get_substitution_type(new_base_type, new_constraint);
            }
            if self
                .ty(new_constraint)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN)
                || {
                    let restrictive_base = self.get_restrictive_instantiation(new_base_type);
                    let restrictive_constraint = self.get_restrictive_instantiation(new_constraint);
                    self.is_type_assignable_to(restrictive_base, restrictive_constraint)
                }
            {
                return new_base_type;
            }
            if self
                .ty(new_base_type)
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
            {
                return self.get_substitution_type(new_base_type, new_constraint);
            }
            return self.get_intersection_type(&[new_constraint, new_base_type]);
        }
        t
    }
}

// PORT: cross-file decisions of instantiation.
// - Go `*TypeAlias` parameters and returns that store or create an alias are
//   `Option<Rc<TypeAlias>>` (the `Type::alias` field type).
// - The cache key functions `getTypeInstantiationKey` and
//   `getConditionalTypeKey` only read the alias, so they take
//   `Option<&TypeAlias>` (pass `alias.as_deref()`). They are free functions
//   because they only hash ids.
// - Go `*ConditionalRoot` is `Rc<RefCell<ConditionalRoot>>` (see `checker/types/model.rs`), so
//   `get_conditional_type` takes it by value (a cloned `Rc`).

impl<'a> Checker<'a> {
    /// Go `t.AsObjectType().instantiations` (nil is `None`). An interface or
    /// tuple keeps the map in `InterfaceType`, any other object type in
    /// `object_type_instantiations` (see `ObjectType`).
    pub fn object_instantiations(&self, t: TypeId) -> Option<&InstantiationMap> {
        let data = &self.ty(t).data;
        if let Some(d) = data.as_interface_type() {
            return d.instantiations.as_ref();
        }
        match data.as_object_type()?.instantiations {
            InstantiationMapId::NIL => None,
            id => Some(&self.object_type_instantiations[id.0 as usize]),
        }
    }

    /// Go `t.AsObjectType().instantiations`, made first when it is nil.
    pub fn object_instantiations_mut(&mut self, t: TypeId) -> &mut InstantiationMap {
        if self.ty(t).data.as_interface_type().is_some() {
            return self
                .ty_mut(t)
                .as_interface_type_mut()
                .instantiations
                .get_or_insert_with(InstantiationMap::default);
        }
        let mut id = self.ty(t).as_object_type().instantiations;
        if id == InstantiationMapId::NIL {
            id = InstantiationMapId(
                u32::try_from(self.object_type_instantiations.len())
                    .expect("instantiation map overflow"),
            );
            self.object_type_instantiations
                .push(InstantiationMap::default());
            self.ty_mut(t).as_object_type_mut().instantiations = id;
        }
        &mut self.object_type_instantiations[id.0 as usize]
    }

    // Go: checker/checker.go:22830 getObjectTypeInstantiation
    pub fn get_object_type_instantiation(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let (t_object_flags, declaration) = {
            let ty = self.ty(t);
            let t_object_flags = ty.object_flags;
            let declaration = if t_object_flags.intersects(ObjectFlags::REFERENCE) {
                // Deferred type reference
                Some(ty.as_type_reference().node)
            } else if t_object_flags.intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE) {
                Some(ty.as_instantiation_expression_type().node)
            } else {
                self.sym(ty.symbol).declarations.first().copied()
            };
            (t_object_flags, declaration)
        };
        // PORT: Go indexes the list, and panics where the symbol has no
        // declaration (the rest of a value whose type's symbol has none,
        // I-3512). No type parameter is in the scope of none, so the type
        // is its own instantiation.
        let Some(declaration) = declaration else {
            return t;
        };
        let links = self.type_node_links.get(declaration);
        let resolved_type = links.resolved_type;
        // PORT: Go tells a nil `outerTypeParameters` (not computed) from an
        // empty one (computed, none in scope). `None` is Go nil, so an empty
        // list is also cached and the scope and reference walk runs once per
        // declaration, as in Go.
        // PERF (instfast1): the cached list is read in place. An empty list
        // (about 65% of the calls on T3 server) returns at once. Another list
        // is copied (an inline list) into `buf`, so no `SharedList` copy moves
        // through the stack. An owned list is cloned. Go computes the target
        // first; that is only reads, so here it waits until the list is known.
        let mut buf = SharedListBuf::<TypeId>::default();
        let owned: SharedList<TypeId>;
        let outer_type_parameters: &[TypeId] = match &links.outer_type_parameters {
            Some(list) if list.is_empty() => return t,
            Some(list) => match list.detach(&mut buf) {
                Some(items) => items,
                None => {
                    owned = list.clone();
                    &owned
                }
            },
            None => {
                let target = self.object_instantiation_target(t, t_object_flags, resolved_type);
                // The first time an anonymous type is instantiated we compute and store a list of the type
                // parameters that are in scope (and therefore potentially referenced). For type literals that
                // aren't the right hand side of a generic type alias declaration we optimize by reducing the
                // set of type parameters to those that are possibly referenced in the literal.
                let mut type_parameters =
                    self.get_outer_type_parameters(declaration, true /*includeThisTypes*/);
                if self.ty(target).alias.type_arguments().is_empty() {
                    if t_object_flags.intersects(
                        ObjectFlags::REFERENCE | ObjectFlags::INSTANTIATION_EXPRESSION_TYPE,
                    ) {
                        type_parameters = type_parameters
                            .into_iter()
                            .filter(|&tp| {
                                self.is_type_parameter_possibly_referenced(tp, declaration)
                            })
                            .collect();
                    } else {
                        let target_symbol = self.ty(target).symbol;
                        if self
                            .sym(target_symbol)
                            .flags
                            .intersects(SymbolFlags::METHOD | SymbolFlags::TYPE_LITERAL)
                        {
                            let t_symbol = self.ty(t).symbol;
                            let declarations = self.sym(t_symbol).declarations.clone();
                            type_parameters = type_parameters
                                .into_iter()
                                .filter(|&tp| {
                                    declarations
                                        .iter()
                                        .any(|&d| self.is_type_parameter_possibly_referenced(tp, d))
                                })
                                .collect();
                        }
                    }
                }
                let list: SharedList<TypeId> = type_parameters.into();
                self.type_node_links.get(declaration).outer_type_parameters = Some(list.clone());
                if list.is_empty() {
                    return t;
                }
                owned = list;
                &owned
            }
        };
        let target = self.object_instantiation_target(t, t_object_flags, resolved_type);
        // We are instantiating an anonymous type that has one or more type parameters in scope. Apply the
        // mapper to the type parameters to produce the effective list of type arguments, and compute the
        // instantiation cache key from the type IDs of the type arguments.
        // PORT: the type arguments stay on the stack, because a cache hit only
        // hashes them. `t` is an object type (the one caller,
        // `instantiate_type_worker`, tests it), so Go `t.Mapper()` is its
        // object mapper.
        let t_mapper = self.ty(t).as_object_type().mapper;
        let mut type_arguments: SmallVec<[TypeId; 8]> =
            SmallVec::with_capacity(outer_type_parameters.len());
        for &tp in outer_type_parameters {
            type_arguments.push(self.map_type_with_composite_mapper(tp, t_mapper, m));
        }
        // PORT: Go `c.instantiateTypeAlias(t.alias, m)` when `alias` is nil.
        // PERF: the instantiated alias type arguments go into a stack list,
        // and the key hashes the alias symbol and that list. The owned `Vec`
        // and the `Rc<TypeAlias>` are made only on a cache miss, because a
        // hit never uses them. `instantiate_types_into` makes the same
        // `instantiate_type` calls in the same order as `instantiate_types`.
        let mut instantiated_alias_type_arguments: SmallVec<[TypeId; 8]> = SmallVec::new();
        let instantiated_alias_symbol: Option<SymbolId> = if alias.is_none() {
            self.ty(t).alias.clone().map(|t_alias| {
                self.instantiate_types_into(
                    &t_alias.type_arguments,
                    m,
                    &mut instantiated_alias_type_arguments,
                );
                t_alias.symbol
            })
        } else {
            None
        };
        let key_alias = match &alias {
            Some(a) => Some((a.symbol, a.type_arguments.as_slice())),
            None => instantiated_alias_symbol
                .map(|symbol| (symbol, instantiated_alias_type_arguments.as_slice())),
        };
        let key = type_instantiation_key_parts(
            &self.symbols,
            &type_arguments,
            key_alias,
            t_object_flags.intersects(ObjectFlags::SINGLE_SIGNATURE_TYPE),
        );
        let mut result = match self.object_instantiations(target) {
            Some(instantiations) => instantiations.get(&key).copied().unwrap_or_default(),
            None => {
                let target_alias = self.ty(target).alias.clone();
                let target_key = get_type_instantiation_key(
                    &self.symbols,
                    outer_type_parameters,
                    target_alias.as_deref(),
                    false,
                );
                let instantiations = self.object_instantiations_mut(target);
                instantiations.insert(target_key, target);
                instantiations.get(&key).copied().unwrap_or_default()
            }
        };
        if result.is_nil() {
            let new_alias = alias.or_else(|| {
                instantiated_alias_symbol.map(|symbol| {
                    Rc::new(TypeAlias {
                        symbol,
                        type_arguments: instantiated_alias_type_arguments.into_vec(),
                    })
                })
            });
            let type_arguments = SharedList::from(&type_arguments[..]);
            // The mapper keeps the cached list itself (no copy), as Go keeps
            // the slice. A detached list is read again from the links.
            let sources = match self
                .type_node_links
                .get(declaration)
                .outer_type_parameters
                .clone()
            {
                Some(list) => list,
                None => unreachable!("outer type parameters are cached above"),
            };
            let mut new_mapper = self.new_type_mapper_shared(sources, type_arguments.clone());
            let target_object_flags = self.ty(target).object_flags;
            if target_object_flags.intersects(ObjectFlags::SINGLE_SIGNATURE_TYPE) && m.is_some() {
                new_mapper = self.combine_type_mappers(new_mapper, m);
            }
            if target_object_flags.intersects(ObjectFlags::REFERENCE) {
                let t_target = self.ty(t).target();
                let t_node = self.ty(t).as_type_reference().node;
                result =
                    self.create_deferred_type_reference(t_target, t_node, new_mapper, new_alias);
            } else if target_object_flags.intersects(ObjectFlags::MAPPED) {
                result = self.instantiate_mapped_type(target, new_mapper, new_alias);
            } else {
                result = self.instantiate_anonymous_type(target, new_mapper, new_alias);
            }
            self.object_instantiations_mut(target).insert(key, result);
            if self
                .ty(result)
                .flags
                .intersects(TypeFlags::OBJECT_FLAGS_TYPE)
                && !self
                    .ty(result)
                    .object_flags
                    .intersects(ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED)
            {
                // if `result` is one of the object types we tried to make (it may not be, due to how `instantiateMappedType` works), we can carry forward the type variable containment check from the input type arguments
                let result_could_contain_object_flags = type_arguments
                    .iter()
                    .any(|&a| self.could_contain_type_variables(a));
                if !self
                    .ty(result)
                    .object_flags
                    .intersects(ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED)
                {
                    if self.ty(result).object_flags.intersects(
                        ObjectFlags::MAPPED | ObjectFlags::ANONYMOUS | ObjectFlags::REFERENCE,
                    ) {
                        let extra = if result_could_contain_object_flags {
                            ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES
                        } else {
                            ObjectFlags::NONE
                        };
                        self.ty_mut(result).object_flags |=
                            ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED | extra;
                    } else {
                        // If none of the type arguments for the outer type parameters contain type variables, it follows
                        // that the instantiated type doesn't reference type variables.
                        // Intrinsics have `CouldContainTypeVariablesComputed` pre-set, so this should only cover unions and intersections resulting from `instantiateMappedType`
                        let extra = if !result_could_contain_object_flags {
                            ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED
                        } else {
                            ObjectFlags::NONE
                        };
                        self.ty_mut(result).object_flags |= extra;
                    }
                }
            }
        }
        result
    }

    /// The `target` of Go `getObjectTypeInstantiation`: the resolved type
    /// of a deferred type reference's node, the target of an instantiated
    /// type, else `t` itself.
    #[inline(always)]
    fn object_instantiation_target(
        &self,
        t: TypeId,
        t_object_flags: ObjectFlags,
        resolved_type: TypeId,
    ) -> TypeId {
        if t_object_flags.intersects(ObjectFlags::REFERENCE) {
            // Deferred type reference
            resolved_type
        } else if t_object_flags.intersects(ObjectFlags::INSTANTIATED) {
            self.ty(t).target()
        } else {
            t
        }
    }

    // Go: checker/checker.go:22929 isTypeParameterPossiblyReferenced
    pub fn is_type_parameter_possibly_referenced(&mut self, tp: TypeId, node: Node) -> bool {
        // If the type parameter doesn't have exactly one declaration, if there are intervening statement blocks
        // between the node and the type parameter declaration, if the node contains actual references to the
        // type parameter, or if the node contains type queries that we can't prove couldn't contain references to the type parameter,
        // we consider the type parameter possibly referenced.
        let tp_symbol = self.ty(tp).symbol;
        if tp_symbol.is_some() && self.sym(tp_symbol).declarations.len() == 1 {
            let container = self.sym(tp_symbol).declarations[0].parent(self.ast);
            let mut n = node;
            while n != container {
                if n.is_nil()
                    || is_block(self.ast, n)
                    || is_conditional_type_node(self.ast, n)
                        && self.contains_reference(tp, n.extends_type(self.ast))
                {
                    return true;
                }
                n = n.parent(self.ast);
            }
            return self.contains_reference(tp, node);
        }
        true
    }

    // PORT: Go `containsReference`, the recursive closure inside
    // `isTypeParameterPossiblyReferenced`. It captures `tp`.
    fn contains_reference(&mut self, tp: TypeId, node: Node) -> bool {
        // PORT: (`checker::work`, D-2112).
        self.spend(MEMBER_STEPS);
        match node.kind(self.ast) {
            SyntaxKind::ThisType => {
                return self.ty(tp).as_type_parameter().is_this_type;
            }
            SyntaxKind::TypeReference => {
                // use worker because we're looking for === equality
                if !self.ty(tp).as_type_parameter().is_this_type
                    && node.type_arguments(self.ast).is_empty()
                    && self.get_symbol_from_type_reference(node) == self.ty(tp).symbol
                {
                    return true;
                }
            }
            SyntaxKind::TypeQuery => {
                let entity_name = node.expr_name(self.ast);
                let first_identifier = get_first_identifier(self.ast, entity_name);
                if !is_this_identifier(self.ast, first_identifier) {
                    let first_identifier_symbol = self.get_resolved_symbol(first_identifier);
                    let tp_symbol = self.ty(tp).symbol;
                    let tp_declaration = self.sym(tp_symbol).declarations[0]; // There is exactly one declaration, otherwise `containsReference` is not called
                    let tp_scope = if is_type_parameter_declaration(self.ast, tp_declaration) {
                        tp_declaration.parent(self.ast) // Type parameter is a regular type parameter, e.g. foo<T>
                    } else if self.ty(tp).as_type_parameter().is_this_type {
                        tp_declaration // Type parameter is the this type, and its declaration is the class declaration.
                    } else {
                        Node::NIL
                    };
                    if tp_scope.is_some() {
                        let declarations = self.sym(first_identifier_symbol).declarations.clone();
                        return declarations
                            .iter()
                            .any(|&d| is_node_descendant_of(self.ast, d, tp_scope))
                            || node
                                .type_arguments(self.ast)
                                .iter()
                                .any(|a| self.contains_reference(tp, a));
                    }
                }
                return true;
            }
            SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature => {
                let return_type = node.type_(self.ast);
                return return_type.is_nil() && node.body(self.ast).is_some()
                    || node
                        .type_parameters(self.ast)
                        .iter()
                        .any(|p| self.contains_reference(tp, p))
                    || node
                        .parameters(self.ast)
                        .iter()
                        .any(|p| self.contains_reference(tp, p))
                    || return_type.is_some() && self.contains_reference(tp, return_type);
            }
            _ => {}
        }
        node.for_each_child(self.ast, &mut |child: Node| {
            self.contains_reference(tp, child)
        })
    }

    // Go: checker/checker.go:22984 instantiateAnonymousType
    pub fn instantiate_anonymous_type(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let ast = self.ast;
        let mut m = m;
        let mut alias = alias;
        let t_object_flags = self.ty(t).object_flags;
        let t_symbol = self.ty(t).symbol;
        let result = self.new_object_type(
            t_object_flags.without(
                ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED
                    | ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES,
            ) | ObjectFlags::INSTANTIATED,
            t_symbol,
        );
        if t_object_flags.intersects(ObjectFlags::MAPPED) {
            // Go: checker/checker.go:22988
            let declaration = self.ty(t).as_mapped_type().declaration();
            self.ty_mut(result)
                .as_mapped_type_mut()
                .set_declaration(ast, declaration);
            // C.f. instantiateSignature
            let orig_type_parameter = self.get_type_parameter_from_mapped_type(t);
            let fresh_type_parameter = self.clone_type_parameter(orig_type_parameter);
            self.ty_mut(result).as_mapped_type_mut().type_parameter = fresh_type_parameter;
            let simple = self.new_simple_type_mapper(orig_type_parameter, fresh_type_parameter);
            m = self.combine_type_mappers(simple, m);
            self.ty_mut(fresh_type_parameter)
                .as_type_parameter_mut()
                .mapper = m;
        } else if t_object_flags.intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE) {
            let node = self.ty(t).as_instantiation_expression_type().node;
            self.ty_mut(result)
                .as_instantiation_expression_type_mut()
                .node = node;
        }
        if alias.is_none() {
            let t_alias = self.ty(t).alias.clone();
            alias = self.instantiate_type_alias(t_alias, m);
        }
        self.ty_mut(result).alias = alias.clone();
        if let Some(a) = &alias {
            if !a.type_arguments.is_empty() {
                let flags = self.get_propagating_flags_of_types(&a.type_arguments, TypeFlags::NONE);
                self.ty_mut(result).object_flags |= flags;
            }
        }
        let d = self.ty_mut(result).as_object_type_mut();
        d.target = t;
        d.mapper = m;
        result
    }

    // Go: checker/checker.go:23011 getConditionalTypeInstantiation
    pub fn get_conditional_type_instantiation(
        &mut self,
        t: TypeId,
        mapper: MapperId,
        for_constraint: bool,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        self.get_conditional_type_instantiation_combined(
            t,
            MapperId::NIL,
            mapper,
            for_constraint,
            alias,
        )
    }

    /// Go `getConditionalTypeInstantiation(t, c.combineTypeMappers(m1, m2), ...)`.
    /// PORT: the mapper is only used to map the outer type parameters, so
    /// the combined mapper is applied without adding it to the arena.
    pub fn get_conditional_type_instantiation_combined(
        &mut self,
        t: TypeId,
        m1: MapperId,
        m2: MapperId,
        for_constraint: bool,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let root = self.ty(t).as_conditional_type().root.clone();
        // PORT: the root's outer type parameters never change after it is
        // created. The shared list clone copies no elements, and the mapping
        // can reenter this root, so no borrow is held across it.
        let outer_type_parameters = root.borrow().outer_type_parameters.clone();
        if !outer_type_parameters.is_empty() {
            // We are instantiating a conditional type that has one or more type parameters in scope. Apply the
            // mapper to the type parameters to produce the effective list of type arguments, and compute the
            // instantiation cache key from the type IDs of the type arguments.
            // PORT: the type arguments stay on the stack, because a cache hit
            // only hashes them.
            let mut type_arguments: SmallVec<[TypeId; 8]> =
                SmallVec::with_capacity(outer_type_parameters.len());
            for &tp in outer_type_parameters.iter() {
                type_arguments.push(self.map_type_with_composite_mapper(tp, m1, m2));
            }
            let key = get_conditional_type_key(
                &self.symbols,
                &type_arguments,
                alias.as_deref(),
                for_constraint,
            );
            let mut result = root
                .borrow()
                .instantiations
                .as_ref()
                .and_then(|instantiations| instantiations.get(&key).copied())
                .unwrap_or_default();
            if result.is_nil() {
                // PORT: the mapper keeps the root's list, so a miss copies
                // only the type arguments.
                let new_mapper = self.new_type_mapper_shared(
                    outer_type_parameters,
                    SharedList::from(&type_arguments[..]),
                );
                let check_type = root.borrow().check_type;
                let is_distributive = root.borrow().is_distributive;
                let mut distribution_type = TypeId::NIL;
                if is_distributive {
                    let mapped = self.get_mapped_type(check_type, new_mapper);
                    distribution_type = self.get_reduced_type(mapped);
                }
                // Distributive conditional types are distributed over union types. For example, when the
                // distributive conditional type T extends U ? X : Y is instantiated with A | B for T, the
                // result is (A extends U ? X : Y) | (B extends U ? X : Y).
                if distribution_type.is_some()
                    && check_type != distribution_type
                    && self
                        .ty(distribution_type)
                        .flags
                        .intersects(TypeFlags::UNION | TypeFlags::NEVER)
                {
                    result = self.map_type_with_alias(
                        distribution_type,
                        &mut |c: &mut Checker, t: TypeId| -> TypeId {
                            let prepended = c.prepend_type_mapping(check_type, t, new_mapper);
                            c.get_conditional_type(root.clone(), prepended, for_constraint, None)
                        },
                        alias,
                    );
                } else {
                    result =
                        self.get_conditional_type(root.clone(), new_mapper, for_constraint, alias);
                }
                root.borrow_mut()
                    .instantiations
                    .get_or_insert_with(InstantiationMap::default)
                    .insert(key, result);
            }
            return result;
        }
        t
    }

    // Go: checker/checker.go:23044 cloneTypeParameter
    pub fn clone_type_parameter(&mut self, tp: TypeId) -> TypeId {
        let symbol = self.ty(tp).symbol;
        let result = self.new_type_parameter(symbol);
        self.ty_mut(result).as_type_parameter_mut().target = tp;
        result
    }

    // Go: checker/checker.go:23268 instantiateReverseMappedType
    pub fn instantiate_reverse_mapped_type(&mut self, t: TypeId, m: MapperId) -> TypeId {
        let r_mapped_type = self.ty(t).as_reverse_mapped_type().mapped_type;
        let r_constraint_type = self.ty(t).as_reverse_mapped_type().constraint_type;
        let r_source = self.ty(t).as_reverse_mapped_type().source;
        let inner_mapped_type = self.instantiate_type(r_mapped_type, m);
        if !self
            .ty(inner_mapped_type)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
        {
            return t;
        }
        let inner_index_type = self.instantiate_type(r_constraint_type, m);
        if !self.ty(inner_index_type).flags.intersects(TypeFlags::INDEX) {
            return t;
        }
        let source = self.instantiate_type(r_source, m);
        let instantiated = self.infer_type_for_homomorphic_mapped_type(
            source,
            inner_mapped_type,
            inner_index_type,
        );
        if instantiated.is_some() {
            return instantiated;
        }
        t
        // Nested invocation of `inferTypeForHomomorphicMappedType` or the `source` instantiated into something unmappable
    }

    // Go: checker/checker.go:23286 instantiateTypeAlias
    pub fn instantiate_type_alias(
        &mut self,
        alias: Option<Rc<TypeAlias>>,
        m: MapperId,
    ) -> Option<Rc<TypeAlias>> {
        let alias = alias?;
        let type_arguments = self.instantiate_types(&alias.type_arguments, m);
        Some(Rc::new(TypeAlias {
            symbol: alias.symbol,
            type_arguments,
        }))
    }

    // Go: checker/checker.go:23293 instantiateTypes
    pub fn instantiate_types(&mut self, types: &[TypeId], m: MapperId) -> Vec<TypeId> {
        self.instantiate_list(types, m, Checker::instantiate_type)
    }

    /// Go `instantiateTypes` into a scratch list: `out` is cleared, then gets
    /// `instantiate_type(t, m)` for each `t` of `types`. Same calls in the
    /// same order as `instantiate_types`, with no heap list for up to 8.
    pub fn instantiate_types_into(
        &mut self,
        types: &[TypeId],
        m: MapperId,
        out: &mut SmallVec<[TypeId; 8]>,
    ) {
        out.clear();
        out.reserve(types.len());
        for &t in types {
            let instantiated = self.instantiate_type(t, m);
            out.push(instantiated);
        }
    }

    // Go: checker/checker.go:23297 instantiateSymbols
    pub fn instantiate_symbols(&mut self, symbols: &[SymbolId], m: MapperId) -> Vec<SymbolId> {
        self.instantiate_list(symbols, m, Checker::instantiate_symbol)
    }

    // Go: checker/checker.go:23301 instantiateSignatures
    pub fn instantiate_signatures(
        &mut self,
        signatures: &[SignatureId],
        m: MapperId,
    ) -> Vec<SignatureId> {
        self.instantiate_list(signatures, m, Checker::instantiate_signature)
    }

    // Go: checker/checker.go:23305 instantiateIndexInfos
    pub fn instantiate_index_infos(
        &mut self,
        index_infos: &[IndexInfoId],
        m: MapperId,
    ) -> Vec<IndexInfoId> {
        self.instantiate_list(index_infos, m, Checker::instantiate_index_info)
    }

    // Go: checker/checker.go:23309 instantiateList
    // PORT: Go returns the input slice itself when nothing changes. Rust
    // returns an owned copy in that case.
    pub fn instantiate_list<T: Copy + PartialEq>(
        &mut self,
        values: &[T],
        m: MapperId,
        instantiator: fn(&mut Checker<'a>, T, MapperId) -> T,
    ) -> Vec<T> {
        for (i, &value) in values.iter().enumerate() {
            let mapped = instantiator(self, value, m);
            if mapped != value {
                let mut result: Vec<T> = Vec::with_capacity(values.len());
                result.extend_from_slice(&values[..i]);
                result.push(mapped);
                for j in i + 1..values.len() {
                    result.push(instantiator(self, values[j], m));
                }
                return result;
            }
        }
        values.to_vec()
    }

    /// Go `instantiateList` for callers that only test `core.Same` on the
    /// result: `None` when no element changes (Go returns the input slice).
    pub fn instantiate_list_if_changed<T: Copy + PartialEq>(
        &mut self,
        values: &[T],
        m: MapperId,
        instantiator: fn(&mut Checker<'a>, T, MapperId) -> T,
    ) -> Option<Vec<T>> {
        for (i, &value) in values.iter().enumerate() {
            let mapped = instantiator(self, value, m);
            if mapped != value {
                let mut result: Vec<T> = Vec::with_capacity(values.len());
                result.extend_from_slice(&values[..i]);
                result.push(mapped);
                for &rest in &values[i + 1..] {
                    result.push(instantiator(self, rest, m));
                }
                return Some(result);
            }
        }
        None
    }

    // Go: checker/checker.go:25051 getPermissiveInstantiation
    pub fn get_permissive_instantiation(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NEVER)
        {
            return t;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::PERMISSIVE_INSTANTIATION,
            type_id: t,
        };
        let cached = self.cached_types.get(&key).copied().unwrap_or_default();
        if cached.is_some() {
            return cached;
        }
        let permissive_mapper = self.permissive_mapper;
        let result = self.instantiate_type(t, permissive_mapper);
        self.cached_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:25064 getRestrictiveInstantiation
    pub fn get_restrictive_instantiation(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NEVER)
        {
            return t;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::RESTRICTIVE_INSTANTIATION,
            type_id: t,
        };
        let cached = self.cached_types.get(&key).copied().unwrap_or_default();
        if cached.is_some() {
            return cached;
        }
        let restrictive_mapper = self.restrictive_mapper;
        let result = self.instantiate_type(t, restrictive_mapper);
        self.cached_types.insert(key, result);
        // We set the following so we don't attempt to set the restrictive instance of a restrictive instance
        // which is redundant - we'll produce new type identities, but all type params have already been mapped.
        // This also gives us a way to detect restrictive instances upon comparisons and _disable_ the "distributeive constraint"
        // assignability check for them, which is distinctly unsafe, as once you have a restrctive instance, all the type parameters
        // are constrained to `unknown` and produce tons of false positives/negatives!
        let result_id = result;
        self.cached_types.insert(
            CachedTypeKey {
                kind: CachedTypeKind::RESTRICTIVE_INSTANTIATION,
                type_id: result_id,
            },
            result,
        );
        result
    }

    // Go: checker/checker.go:25083 getRestrictiveTypeParameter
    pub fn get_restrictive_type_parameter(&mut self, t: TypeId) -> TypeId {
        let constraint = self.ty(t).as_type_parameter().constraint;
        if constraint.is_nil() && self.get_constraint_declaration(t).is_nil()
            || constraint == self.no_constraint_type
        {
            return t;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::RESTRICTIVE_TYPE_PARAMETER,
            type_id: t,
        };
        let cached = self.cached_types.get(&key).copied().unwrap_or_default();
        if cached.is_some() {
            return cached;
        }
        let symbol = self.ty(t).symbol;
        let result = self.new_type_parameter(symbol);
        let no_constraint_type = self.no_constraint_type;
        self.ty_mut(result).as_type_parameter_mut().constraint = no_constraint_type;
        self.cached_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:25097 restrictiveMapperWorker
    pub fn restrictive_mapper_worker(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return self.get_restrictive_type_parameter(t);
        }
        t
    }

    // Go: checker/checker.go:25104 permissiveMapperWorker
    pub fn permissive_mapper_worker(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return self.wildcard_type;
        }
        t
    }
}
