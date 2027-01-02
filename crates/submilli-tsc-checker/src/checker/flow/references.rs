//! Whether two references match, flow cache keys and accessed property names.

use crate::prelude::*;
use std::borrow::Cow;
use std::sync::LazyLock;

impl<'a> Checker<'a> {
    /// Go `c.getResolvedSymbol(source)`, from the memo when it holds
    /// `source`.
    fn memo_resolved_symbol(&mut self, source: Node) -> SymbolId {
        let memo = &self.matching_reference_memo;
        if memo.node == source && memo.resolved.is_some() {
            return memo.resolved;
        }
        let resolved = self.get_resolved_symbol(source);
        // The first resolution can check other code, which can put another
        // identifier in the memo. Then the answer is not stored.
        let memo = &mut self.matching_reference_memo;
        if memo.node == source {
            memo.resolved = resolved;
        }
        resolved
    }

    /// Go `c.getExportSymbolOfValueSymbolIfExported(c.getResolvedSymbol(source))`,
    /// from the memo when it holds `source` and no merge came after it.
    fn memo_export_symbol(&mut self, source: Node) -> SymbolId {
        let memo = &self.matching_reference_memo;
        if memo.node == source
            && memo.export.is_some()
            && memo.export_merge_version == self.merge_version
        {
            return memo.export;
        }
        let resolved = self.memo_resolved_symbol(source);
        let export = self.get_export_symbol_of_value_symbol_if_exported(resolved);
        let merge_version = self.merge_version;
        let memo = &mut self.matching_reference_memo;
        if memo.node == source {
            memo.export = export;
            memo.export_merge_version = merge_version;
        }
        export
    }

    // Go: checker/flow.go:1597 isMatchingReference
    // PERF: the kind of `target` is read once (`target_kind`). This runs
    // about 2.2M times on effect, mostly with an identifier `source`.
    pub fn is_matching_reference(&mut self, source: Node, target: Node) -> bool {
        self.is_matching_reference_kind(source, target, target.kind(self.ast))
    }

    /// True when the memo already shows that `is_matching_reference(source,
    /// target)` is false for a variable or binding declaration `target` (see
    /// the declaration test in `is_matching_reference_kind`): the memo holds
    /// `source` with its export symbol, and `target` is not one of that
    /// symbol's declarations. It only reads; any other case is false, and the
    /// caller makes the full call.
    // PERF: chkA. `get_type_at_flow_assignment` tests each assignment of a
    // walk against one reference, so after the first call the memo holds it.
    #[inline]
    pub fn matching_reference_memo_says_no(
        &self,
        source: Node,
        target: Node,
        target_kind: SyntaxKind,
    ) -> bool {
        let memo = &self.matching_reference_memo;
        let says_no = matches!(
            target_kind,
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
        ) && memo.node == source
            && source.is_some()
            && !memo.this_in_type_query
            && memo.export.is_some()
            && memo.export_merge_version == self.merge_version
            && !self.sym(memo.export).declarations.contains(&target);
        debug_assert!(!says_no || self.merge_rule_holds(memo.export, target));
        says_no
    }

    /// True when the access memo already shows that `is_matching_reference(
    /// source, target)` is false: `source` is the synthetic property access in
    /// the memo (`SyntheticAccessMemo`), `target` is a property access, and the
    /// two names differ. It only reads; any other case is false, and the
    /// caller makes the full call.
    // PERF: this8000. The same answer as the two-property-access arm of
    // `is_matching_reference_kinds` (Go checker/flow.go:1621-1625: a
    // PropertyAccessExpression name is `Name().Text()`, flow.go:1728-1729,
    // and different names give false before the expressions are compared),
    // without the call. A constructor walk compares its one synthetic
    // `this.<name>` with each assignment. Whether PGO inlines that call
    // changed with unrelated code (int103: +16.6% st instructions on
    // js-this-8000 and ts-this-8000).
    #[inline(always)]
    pub fn synthetic_access_memo_says_no(
        &self,
        source: Node,
        source_kind: SyntaxKind,
        target: Node,
        target_kind: SyntaxKind,
    ) -> bool {
        let memo = &self.matching_reference_memo.access;
        let says_no = source_kind == SyntaxKind::PropertyAccessExpression
            && target_kind == SyntaxKind::PropertyAccessExpression
            && memo.node == source
            && memo.name != target.name(self.ast).text_name(self.ast);
        debug_assert!(!says_no || is_synthetic_node(source));
        debug_assert!(!says_no || memo.name == source.name(self.ast).text_name(self.ast));
        says_no
    }

    /// The merge rule that the chkA early returns depend on (the declaration
    /// test in `is_matching_reference_kind` and
    /// `matching_reference_memo_says_no`): when `export_symbol` is the merged
    /// symbol of `target` (Go `getMergedSymbol(target.Symbol())`), `target`
    /// is one of the declarations of `export_symbol`. Only `debug_assert!`
    /// calls it.
    fn merge_rule_holds(&self, export_symbol: SymbolId, target: Node) -> bool {
        let symbol = target.symbol(self.ast);
        symbol.is_nil()
            || self.get_merged_symbol(symbol) != export_symbol
            || self.sym(export_symbol).declarations.contains(&target)
    }

    /// `is_matching_reference` for a caller that has read `target_kind`
    /// (`target.kind()`).
    #[inline]
    pub fn is_matching_reference_kind(
        &mut self,
        source: Node,
        target: Node,
        target_kind: SyntaxKind,
    ) -> bool {
        self.is_matching_reference_kinds(source, source.kind(self.ast), target, target_kind)
    }

    /// Go `c.isMatchingReference(f.reference, target)` with the reference
    /// kind that the walk has read (`FlowState::reference_kind`).
    #[inline]
    pub fn is_matching_flow_reference(&mut self, f: &FlowState<'a>, target: Node) -> bool {
        self.is_matching_reference_kinds(
            f.reference,
            f.reference_kind,
            target,
            target.kind(self.ast),
        )
    }

    /// `is_matching_reference` for a caller that has read `source_kind`
    /// (`source.kind()`) and `target_kind` (`target.kind()`).
    // PERF: flowcost1. A flow walk compares its one reference with each
    // flow node on its path; the walk reads the reference kind once.
    pub fn is_matching_reference_kinds(
        &mut self,
        source: Node,
        source_kind: SyntaxKind,
        target: Node,
        target_kind: SyntaxKind,
    ) -> bool {
        debug_assert_eq!(source_kind, source.kind(self.ast));
        match target_kind {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                return self.is_matching_reference(source, target.expression(self.ast));
            }
            // SUBMILLI INTERVENTION (O-43): a member read through a cast in
            // place is the value's (`Checker::proves_members`, row
            // `user-predicates`); Go: checker/flow.go:isMatchingReference
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
                if self.proves_members =>
            {
                return self.is_matching_reference(source, target.expression(self.ast));
            }
            SyntaxKind::BinaryExpression => {
                return is_assignment_expression(self.ast, target, false)
                    && self.is_matching_reference(source, target.left(self.ast))
                    || is_binary_expression(self.ast, target)
                        && target.operator_token(self.ast).kind(self.ast)
                            == SyntaxKind::CommaToken
                        && self.is_matching_reference(source, target.right(self.ast));
            }
            _ => {}
        }
        match source_kind {
            SyntaxKind::MetaProperty => {
                return is_meta_property(self.ast, target)
                    && source.keyword_token(self.ast) == target.keyword_token(self.ast)
                    && source.name(self.ast).text(self.ast)
                        == target.name(self.ast).text(self.ast);
            }
            SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => {
                // PERF: every answer below is false for a target of another
                // kind, and `is_this_in_type_query` only reads the tree, so
                // such a target returns before it.
                if !matches!(
                    target_kind,
                    SyntaxKind::ThisKeyword
                        | SyntaxKind::Identifier
                        | SyntaxKind::VariableDeclaration
                        | SyntaxKind::BindingElement
                ) {
                    return false;
                }
                // PERF: the reads of `source` come from the memo (see
                // `MatchingReferenceMemo`). Each one is made at the same
                // point as in Go the first time.
                if self.matching_reference_memo.node != source {
                    let memo = &mut self.matching_reference_memo;
                    memo.node = source;
                    memo.this_in_type_query = is_this_in_type_query(self.ast, source);
                    memo.resolved = SymbolId::NIL;
                    memo.export = SymbolId::NIL;
                    memo.export_merge_version = 0;
                }
                if self.matching_reference_memo.this_in_type_query {
                    return target_kind == SyntaxKind::ThisKeyword;
                }
                if target_kind == SyntaxKind::Identifier {
                    let source_symbol = self.memo_resolved_symbol(source);
                    if source_symbol == self.get_resolved_symbol(target) {
                        return true;
                    }
                }
                if target_kind == SyntaxKind::VariableDeclaration
                    || target_kind == SyntaxKind::BindingElement
                {
                    let export_symbol = self.memo_export_symbol(source);
                    // PERF: chkA. Go compares `export_symbol` with
                    // `getMergedSymbol(target.Symbol())`. The binder puts
                    // `target` in the declarations of its symbol, and only a
                    // merge (`merge_symbol`, `clone_symbol`) gives a symbol
                    // another merged symbol. Both copy the declarations of
                    // their source into the merged symbol, which only grows.
                    // So the two are equal only when `target` is one of the
                    // declarations of `export_symbol`. Any other target gives
                    // false with no read of its symbol and no merge lookup.
                    // Debug builds check the rule (`merge_rule_holds`).
                    if export_symbol.is_some()
                        && !self.sym(export_symbol).declarations.contains(&target)
                    {
                        debug_assert!(self.merge_rule_holds(export_symbol, target));
                        return false;
                    }
                    // PERF: Go `getSymbolOfDeclaration(target)` without its
                    // `getLateBoundSymbol` step, which returns its argument
                    // here: the binder symbol of a variable or binding
                    // element has an identifier name, never the internal
                    // computed name. So the symbol is not read.
                    let symbol = target.symbol(self.ast);
                    debug_assert_eq!(
                        symbol,
                        if symbol.is_some() {
                            self.get_late_bound_symbol(symbol)
                        } else {
                            symbol
                        }
                    );
                    let declared = if symbol.is_some() {
                        self.get_merged_symbol(symbol)
                    } else {
                        SymbolId::NIL
                    };
                    return export_symbol == declared;
                }
                return false;
            }
            SyntaxKind::ThisKeyword => {
                return target_kind == SyntaxKind::ThisKeyword;
            }
            SyntaxKind::SuperKeyword => {
                return target_kind == SyntaxKind::SuperKeyword;
            }
            SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression => {
                return self.is_matching_reference(source.expression(self.ast), target);
            }
            // SUBMILLI INTERVENTION (O-43): as of `target` above; Go:
            // checker/flow.go:isMatchingReference
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if self.proves_members =>
            {
                return self.is_matching_reference(source.expression(self.ast), target);
            }
            // PERF: for a property access `source` and a target that is not
            // an access expression, every Go test below is false, and the
            // Go `getAccessedPropertyName(source)` only reads the name. An
            // element access `source` keeps the Go path: its name lookup can
            // resolve symbols and types.
            SyntaxKind::PropertyAccessExpression
                if !matches!(
                    target_kind,
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) =>
            {
                return false;
            }
            // PERF: flowcost1. Two property accesses: Go compares the two
            // `getAccessedPropertyName` texts (`Name().Text()` of each), and
            // equal texts are equal interned names, so the name ids are
            // compared (`Node::text_name`) without reading either text.
            SyntaxKind::PropertyAccessExpression
                if target_kind == SyntaxKind::PropertyAccessExpression =>
            {
                debug_assert_eq!(
                    source.name(self.ast).text_name(self.ast)
                        == target.name(self.ast).text_name(self.ast),
                    source.name(self.ast).text(self.ast) == target.name(self.ast).text(self.ast)
                );
                // PERF: synthref1. A synthetic `source` (Go
                // `getFlowTypeInConstructor` and
                // `isPropertyInitializedInConstructor`) reads its name and
                // expression from the memo (`SyntheticAccessMemo`).
                if is_synthetic_node(source) {
                    self.fill_synthetic_access_memo(source);
                    let memo = &self.matching_reference_memo.access;
                    if memo.name != target.name(self.ast).text_name(self.ast) {
                        return false;
                    }
                    let (expression, expression_kind) = (memo.expression, memo.expression_kind);
                    let target_expression = target.expression(self.ast);
                    return self.is_matching_reference_kinds(
                        expression,
                        expression_kind,
                        target_expression,
                        target_expression.kind(self.ast),
                    );
                }
                return source.name(self.ast).text_name(self.ast)
                    == target.name(self.ast).text_name(self.ast)
                    && self.is_matching_reference(
                        source.expression(self.ast),
                        target.expression(self.ast),
                    );
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let (source_property_name, ok) = self.get_accessed_property_name(source);
                if ok {
                    if is_access_expression(self.ast, target) {
                        let (target_property_name, ok) = self.get_accessed_property_name(target);
                        if ok {
                            return target_property_name == source_property_name
                                && self.is_matching_reference(
                                    source.expression(self.ast),
                                    target.expression(self.ast),
                                );
                        }
                    }
                }
                if is_element_access_expression(self.ast, source)
                    && is_element_access_expression(self.ast, target)
                {
                    let source_arg = source.argument_expression(self.ast);
                    let target_arg = target.argument_expression(self.ast);
                    if is_identifier(self.ast, source_arg) && is_identifier(self.ast, target_arg) {
                        let symbol = self.get_resolved_symbol(source_arg);
                        // SUBMILLI INTERVENTION (O-43): in a walk of the rule
                        // for a member, an element is the same by an index
                        // that is assigned, as the walk is within one turn of
                        // its loop (`Checker::proves_members`, row
                        // `user-predicates`); Go:
                        // checker/flow.go:isMatchingReference
                        if symbol == self.get_resolved_symbol(target_arg)
                            && (self.is_constant_variable(symbol)
                                || self.is_parameter_or_mutable_local_variable(symbol)
                                    && (self.proves_members || !self.is_symbol_assigned(symbol)))
                        {
                            return self.is_matching_reference(
                                source.expression(self.ast),
                                target.expression(self.ast),
                            );
                        }
                    }
                }
            }
            SyntaxKind::QualifiedName => {
                if is_access_expression(self.ast, target) {
                    let (target_property_name, ok) = self.get_accessed_property_name(target);
                    if ok {
                        return source
                            .right(self.ast)
                            .text_is(self.ast, &target_property_name)
                            && self.is_matching_reference(
                                source.left(self.ast),
                                target.expression(self.ast),
                            );
                    }
                }
            }
            SyntaxKind::BinaryExpression => {
                return is_binary_expression(self.ast, source)
                    && source.operator_token(self.ast).kind(self.ast) == SyntaxKind::CommaToken
                    && self.is_matching_reference(source.right(self.ast), target);
            }
            _ => {}
        }
        false
    }
}

/// PERF: not in Go. What `is_matching_reference` read about its last
/// identifier `source`, and (in `access`) about its last synthetic property
/// access `source`. Flow analysis compares one reference with each flow
/// node on its path, so the same `source` comes again and again.
///
/// Each value is stable once read: `is_this_in_type_query` only reads the
/// tree, and `get_resolved_symbol` stores its answer in the node links, which
/// nothing overwrites later. The export symbol depends on the merged symbol
/// table and on the flags a merge can add, so it is read again after any
/// merge (`Checker::merge_version`). A nested `is_matching_reference` call
/// (during the first resolution of `node`) can replace the memo, so a value
/// is stored only while the memo still holds its node.
#[derive(Clone, Debug, Default)]
pub struct MatchingReferenceMemo {
    /// The identifier; nil when the memo is empty.
    pub node: Node,
    /// Go `ast.IsThisInTypeQuery(node)`.
    pub this_in_type_query: bool,
    /// Go `c.getResolvedSymbol(node)`; nil until read.
    pub resolved: SymbolId,
    /// Go `c.getExportSymbolOfValueSymbolIfExported(resolved)`; nil until read.
    pub export: SymbolId,
    /// `Checker::merge_version` when `export` was read.
    pub export_merge_version: u64,
    /// The last synthetic property access `source`. A new identifier
    /// `source` keeps it.
    pub access: SyntheticAccessMemo,
}

/// PERF: synthref1, not in Go. What `is_matching_reference` and
/// `contains_matching_reference` read about their last synthetic property
/// access `source`: the `this.<name>` reference of a constructor or static
/// block walk (Go `getFlowTypeInConstructor`, `getFlowTypeInStaticBlocks`,
/// `isPropertyInitializedInConstructor` and
/// `isPropertyInitializedInStaticBlocks`). The walk compares it with each
/// assignment of the constructor or the static blocks, and each read of a
/// synthetic node goes through the synthetic arena (its name text is also
/// interned again), where Go reads a field.
///
/// The values are tree reads, so they are stable: the checker does not
/// change the data of its own reference nodes, and a synthetic handle never
/// names another node while the checker lives (`ast::synthetic`: a freed
/// chunk leaves a hole that is never used again, and the checker borrows the
/// `Ast` that holds the arena). All 4 creators pass a `this` expression, so
/// `expression` is never nil (with a nil expression Go's walk returns false, and
/// `fill_synthetic_access_memo` would panic on the kind read).
#[derive(Clone, Debug)]
pub struct SyntheticAccessMemo {
    /// The synthetic property access (so its kind is
    /// `PropertyAccessExpression`); nil when the memo is empty.
    pub node: Node,
    /// Go `node.Name().Text()`, interned.
    pub name: Name,
    /// Go `node.Expression()`.
    pub expression: Node,
    /// The kind of `expression`.
    pub expression_kind: SyntaxKind,
}

impl Default for SyntheticAccessMemo {
    fn default() -> Self {
        SyntheticAccessMemo {
            node: Node::NIL,
            name: Name::default(),
            expression: Node::NIL,
            expression_kind: SyntaxKind::Unknown,
        }
    }
}

// Go: checker/flow.go:1651 nonDottedNameCacheKey
// PORT: Go package var `CacheHashKey(xxh3.HashString128("?"))`, computed through
// `KeyBuilder` like `SIGNATURE_KEY_*` in `checker/state.rs`. Read with `*NON_DOTTED_NAME_CACHE_KEY`.
pub static NON_DOTTED_NAME_CACHE_KEY: LazyLock<CacheHashKey> = LazyLock::new(|| {
    let mut b = KeyBuilder::default();
    b.write_string("?");
    b.hash()
});

impl<'a> Checker<'a> {
    // Return the flow cache key for a "dotted name" (i.e. a sequence of identifiers
    // separated by dots). The key consists of the id of the symbol referenced by the
    // leftmost identifier followed by zero or more property names separated by dots.
    // The result is nonDottedNameCacheKey if the reference isn't a dotted name.
    // Go: checker/flow.go:1657 getFlowReferenceKey
    pub fn get_flow_reference_key(&mut self, f: &mut FlowState<'a>) -> CacheHashKey {
        let (reference, declared_type, initial_type, flow_container) = (
            f.reference,
            f.declared_type,
            f.initial_type,
            f.flow_container,
        );
        let mut b = KeyBuilder::default();
        if self.write_flow_cache_key(
            &mut b,
            reference,
            declared_type,
            initial_type,
            flow_container,
        ) {
            // SUBMILLI INTERVENTION (O-132): a walk that ends at the
            // reading function's own calls (`FlowState::call_ends`) types
            // a loop otherwise than one that does not, of the same
            // reference and container (a closure's read whose walk the
            // pin extends into the function): its loops' cache entries are
            // its own (row `narrowing-across-own-calls`); Go:
            // checker/flow.go:getFlowReferenceKey
            if let Some((reader, _)) = &f.call_ends {
                b.write_byte(b'!');
                b.write_node(self.ast, *reader);
            }
            // SUBMILLI INTERVENTION (O-43): so does a walk that leaves out
            // some tests (`swap_left_out_tests`, row
            // `user-predicates`), none in `pin` mode; Go:
            // checker/flow.go:getFlowReferenceKey
            if let Some(CacheHashKey { hi, lo }) = self.left_out_tests.key() {
                b.write_byte(b'~');
                b.write_uint64(hi);
                b.write_uint64(lo);
            }
            return b.hash();
        }
        *NON_DOTTED_NAME_CACHE_KEY // Reference isn't a dotted name
    }

    // Go: checker/flow.go:1665 writeFlowCacheKey
    pub fn write_flow_cache_key(
        &mut self,
        b: &mut KeyBuilder,
        node: Node,
        declared_type: TypeId,
        initial_type: TypeId,
        flow_container: Node,
    ) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                // PORT: Go `case KindIdentifier: ... fallthrough` into `case KindThisKeyword`.
                if node.kind(self.ast) == SyntaxKind::Identifier
                    && !is_this_in_type_query(self.ast, node)
                {
                    let symbol = self.get_resolved_symbol(node);
                    if symbol == self.unknown_symbol {
                        return false;
                    }
                    b.write_symbol(&self.symbols, symbol);
                }
                b.write_byte(b':');
                b.write_type(declared_type);
                if initial_type != declared_type {
                    b.write_byte(b'=');
                    b.write_type(initial_type);
                }
                if flow_container.is_some() {
                    b.write_byte(b'@');
                    b.write_node(self.ast, flow_container);
                }
                return true;
            }
            SyntaxKind::NonNullExpression | SyntaxKind::ParenthesizedExpression => {
                return self.write_flow_cache_key(
                    b,
                    node.expression(self.ast),
                    declared_type,
                    initial_type,
                    flow_container,
                );
            }
            // SUBMILLI INTERVENTION (O-43): a member read through a cast in
            // place has the key of the same without it
            // (`Checker::proves_members`, row `user-predicates`); Go:
            // checker/flow.go:writeFlowCacheKey
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
                if self.proves_members =>
            {
                return self.write_flow_cache_key(
                    b,
                    node.expression(self.ast),
                    declared_type,
                    initial_type,
                    flow_container,
                );
            }
            SyntaxKind::QualifiedName => {
                if !self.write_flow_cache_key(
                    b,
                    node.left(self.ast),
                    declared_type,
                    initial_type,
                    flow_container,
                ) {
                    return false;
                }
                b.write_byte(b'.');
                b.write_string(node.right(self.ast).text(self.ast));
                return true;
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let (prop_name, ok) = self.get_accessed_property_name(node);
                if ok {
                    if !self.write_flow_cache_key(
                        b,
                        node.expression(self.ast),
                        declared_type,
                        initial_type,
                        flow_container,
                    ) {
                        return false;
                    }
                    b.write_byte(b'.');
                    b.write_string(self.ast.names.text(&prop_name));
                    return true;
                }
                if is_element_access_expression(self.ast, node)
                    && is_identifier(self.ast, node.argument_expression(self.ast))
                {
                    let symbol = self.get_resolved_symbol(node.argument_expression(self.ast));
                    // SUBMILLI INTERVENTION (O-43): an element by an index that
                    // is assigned has a key too, as `is_matching_reference_kinds`
                    // has it; Go: checker/flow.go:writeFlowCacheKey
                    if self.is_constant_variable(symbol)
                        || self.is_parameter_or_mutable_local_variable(symbol)
                            && (self.proves_members || !self.is_symbol_assigned(symbol))
                    {
                        if !self.write_flow_cache_key(
                            b,
                            node.expression(self.ast),
                            declared_type,
                            initial_type,
                            flow_container,
                        ) {
                            return false;
                        }
                        b.write_string(".@");
                        b.write_symbol(&self.symbols, symbol);
                        return true;
                    }
                }
            }
            SyntaxKind::ObjectBindingPattern
            | SyntaxKind::ArrayBindingPattern
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration => {
                b.write_node(self.ast, node);
                b.write_byte(b'#');
                b.write_type(declared_type);
                return true;
            }
            _ => {}
        }
        false
    }

    // Go: checker/flow.go:1727 getAccessedPropertyName
    // PERF: namekeys1. Returns the interned `Name` of Go's string, so the
    // callers look properties up by id and compare names by id. A property
    // access reads the name that its store node keeps (`text_name`); other
    // names are interned here.
    pub fn get_accessed_property_name(&mut self, access: Node) -> (Name, bool) {
        if is_property_access_expression(self.ast, access) {
            return (access.name(self.ast).text_name(self.ast), true);
        }
        if is_element_access_expression(self.ast, access) {
            let (name, ok) = self.try_get_element_access_expression_name(access);
            return (self.ast.names.intern(name.as_ref()), ok);
        }
        if is_binding_element(self.ast, access) {
            let (name, ok) = self.get_destructuring_property_name(access);
            return (self.ast.names.intern(name.as_ref()), ok);
        }
        if is_parameter_declaration(self.ast, access) {
            let index = access
                .parent(self.ast)
                .parameters(self.ast)
                .to_vec()
                .iter()
                .position(|&p| p == access)
                .map_or(-1, |i| i as i32);
            return (self.ast.names.intern(&index.to_string()), true);
        }
        (Name::default(), false)
    }

    // Go: checker/flow.go:1743 tryGetElementAccessExpressionName
    // PORT: Go `*ast.ElementAccessExpression` is the element access `Node`.
    pub fn try_get_element_access_expression_name(&mut self, node: Node) -> (Cow<'a, str>, bool) {
        let argument_expression = node.argument_expression(self.ast);
        if is_string_or_numeric_literal_like(self.ast, argument_expression) {
            return (Cow::Borrowed(argument_expression.text(self.ast)), true);
        }
        if is_entity_name_expression(self.ast, argument_expression) {
            return self.try_get_name_from_entity_name_expression(argument_expression);
        }
        (Cow::Borrowed(""), false)
    }

    // Go: checker/flow.go:1753 tryGetNameFromEntityNameExpression
    pub fn try_get_name_from_entity_name_expression(&mut self, node: Node) -> (Cow<'a, str>, bool) {
        let symbol = self.resolve_entity_name(
            node,
            SymbolFlags::VALUE,
            true, /*ignoreErrors*/
            false,
            Node::NIL,
        );
        if symbol.is_nil()
            || !(self.is_constant_variable(symbol)
                || self.sym(symbol).flags.intersects(SymbolFlags::ENUM_MEMBER))
        {
            return (Cow::Borrowed(""), false);
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return (Cow::Borrowed(""), false);
        }
        let t = self.try_get_type_from_type_node(declaration);
        if t.is_some() {
            let (name, ok) = try_get_name_from_type(self, t);
            if ok {
                return (Cow::Owned(name), true);
            }
        }
        // We exclude binding elements because their initializers don't solely determine their types and resolving
        // full types can cause circularities (see https://github.com/microsoft/TypeScript/issues/63192).
        if has_only_expression_initializer(self.ast, declaration)
            && !is_binding_element(self.ast, declaration)
            && self.is_block_scoped_name_declared_before_use(declaration, node)
        {
            let initializer = declaration.initializer(self.ast);
            if initializer.is_some() {
                let initializer_type = self.get_type_of_expression(initializer);
                if initializer_type.is_some() {
                    let (name, ok) = try_get_name_from_type(self, initializer_type);
                    return (Cow::Owned(name), ok);
                }
            } else if is_enum_member(self.ast, declaration) {
                let (name, ok) =
                    try_get_text_of_property_name(self.ast, declaration.name(self.ast));
                return (Cow::Owned(name), ok);
            }
        }
        (Cow::Borrowed(""), false)
    }
}

// Go: checker/flow.go:1782 tryGetNameFromType
// PORT: Go package function that reads type data. The contract makes such
// functions `Checker` methods, but `Checker::try_get_name_from_type` already
// exists (Go method `(*Checker).tryGetNameFromType`, checker.go:19158, which
// behaves differently). This stays a free function that takes the checker.
pub fn try_get_name_from_type(c: &Checker, t: TypeId) -> (String, bool) {
    let flags = c.ty(t).flags;
    if flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
        return (c.ty(t).as_unique_es_symbol_type().name.clone(), true);
    }
    if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL) {
        // PORT: Go passes the `any` value; a nil value panics in `AnyToString`.
        let value = c
            .ty(t)
            .as_literal_type()
            .value
            .as_ref()
            .expect("Unhandled case in AnyToString");
        return (any_to_string(value), true);
    }
    (String::new(), false)
}

impl<'a> Checker<'a> {
    // Go: checker/flow.go:1792 getDestructuringPropertyName
    pub fn get_destructuring_property_name(&mut self, node: Node) -> (Cow<'a, str>, bool) {
        let parent = node.parent(self.ast);
        if is_binding_element(self.ast, node) && is_object_binding_pattern(self.ast, parent) {
            return self
                .get_literal_property_name_text(get_binding_element_property_name(self.ast, node));
        }
        if is_property_assignment(self.ast, node)
            || is_shorthand_property_assignment(self.ast, node)
        {
            return self.get_literal_property_name_text(node.name(self.ast));
        }
        if is_array_literal_expression(self.ast, parent)
            || is_array_binding_pattern(self.ast, parent)
        {
            // PORT: the search is work of the program's (D-2112).
            self.spend(parent.elements(self.ast).len());
            let index = parent
                .elements(self.ast)
                .to_vec()
                .iter()
                .position(|&e| e == node)
                .map_or(-1, |i| i as i32);
            return (Cow::Owned(index.to_string()), true);
        }
        (Cow::Borrowed(""), false)
    }

    // Go: checker/flow.go:1806 getLiteralPropertyNameText
    pub fn get_literal_property_name_text(&mut self, name: Node) -> (Cow<'a, str>, bool) {
        let t = self.get_literal_type_from_property_name(name);
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
        {
            let value = self
                .ty(t)
                .as_literal_type()
                .value
                .as_ref()
                .expect("Unhandled case in AnyToString");
            // PERF: an identifier or string literal name gives a string literal
            // type of its own text. When the value is that text, borrow the node
            // text (it lives for the program) instead of copying the value.
            if let LiteralValue::String(value) = value
                && matches!(
                    name.kind(self.ast),
                    SyntaxKind::Identifier
                        | SyntaxKind::StringLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                )
                && name.text(self.ast) == value.as_str()
            {
                return (Cow::Borrowed(name.text(self.ast)), true);
            }
            return (Cow::Owned(any_to_string(value)), true);
        }
        (Cow::Borrowed(""), false)
    }

    // Go: checker/flow.go:1814 isConstantReference
    pub fn is_constant_reference(&mut self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::ThisKeyword => {
                return true;
            }
            SyntaxKind::Identifier => {
                if !is_this_in_type_query(self.ast, node) {
                    let symbol = self.get_resolved_symbol(node);
                    return self.is_constant_variable(symbol)
                        || self.is_parameter_or_mutable_local_variable(symbol)
                            && !self.is_symbol_assigned(symbol)
                        || {
                            let value_declaration = self.sym(symbol).value_declaration;
                            value_declaration.is_some()
                                && is_function_expression(self.ast, value_declaration)
                        };
                }
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                // The resolvedSymbol property is initialized by checkPropertyAccess or checkElementAccess before we get here.
                if self.is_constant_reference(node.expression(self.ast)) {
                    let symbol = self.get_resolved_symbol_or_nil(node);
                    if symbol.is_some() {
                        return self.is_readonly_symbol(symbol);
                    }
                }
            }
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                let root_declaration = get_root_declaration(self.ast, node.parent(self.ast));
                if is_parameter_declaration(self.ast, root_declaration)
                    || is_variable_declaration(self.ast, root_declaration)
                        && is_catch_clause(self.ast, root_declaration.parent(self.ast))
                {
                    return !self.is_some_symbol_assigned(root_declaration);
                }
                return is_variable_declaration(self.ast, root_declaration)
                    && self.is_var_const_like(root_declaration);
            }
            _ => {}
        }
        false
    }

    // Go: checker/flow.go:1841 containsMatchingReference
    // PERF: synthref1. The first step of a synthetic property access
    // `source` reads its kind and expression from the memo
    // (`SyntheticAccessMemo`), and the kind of each `source` is read once.
    pub fn contains_matching_reference(&mut self, mut source: Node, target: Node) -> bool {
        let mut source_kind =
            if is_synthetic_node(source) && self.matching_reference_memo.access.node == source {
                debug_assert_eq!(source.kind(self.ast), SyntaxKind::PropertyAccessExpression);
                SyntaxKind::PropertyAccessExpression
            } else {
                source.kind(self.ast)
            };
        while matches!(
            source_kind,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            if source_kind == SyntaxKind::PropertyAccessExpression && is_synthetic_node(source) {
                self.fill_synthetic_access_memo(source);
                let memo = &self.matching_reference_memo.access;
                (source, source_kind) = (memo.expression, memo.expression_kind);
            } else {
                source = source.expression(self.ast);
                source_kind = source.kind(self.ast);
            }
            // SUBMILLI INTERVENTION (O-1087): a `!` and parentheses are no end
            // of the path (`t = …` of `t[0]!.q`), as they are none of the
            // comparison of each step; in `pin` mode the walk ends there (row
            // `asserted-path-narrowing`); Go:
            // checker/flow.go:containsMatchingReference
            while matches!(
                source_kind,
                SyntaxKind::NonNullExpression | SyntaxKind::ParenthesizedExpression
            ) && self.compiler_options.submilli_scope().is_some()
            {
                source = source.expression(self.ast);
                source_kind = source.kind(self.ast);
            }
            if self.is_matching_reference_kinds(source, source_kind, target, target.kind(self.ast))
            {
                return true;
            }
        }
        false
    }

    /// Puts the synthetic property access `source` in the access memo
    /// (`SyntheticAccessMemo`) unless it is there.
    fn fill_synthetic_access_memo(&mut self, source: Node) {
        debug_assert!(is_synthetic_node(source));
        debug_assert_eq!(source.kind(self.ast), SyntaxKind::PropertyAccessExpression);
        if self.matching_reference_memo.access.node == source {
            debug_assert_eq!(
                self.matching_reference_memo.access.name,
                source.name(self.ast).text_name(self.ast)
            );
            debug_assert_eq!(
                self.matching_reference_memo.access.expression,
                source.expression(self.ast)
            );
            return;
        }
        let expression = source.expression(self.ast);
        self.matching_reference_memo.access = SyntheticAccessMemo {
            node: source,
            name: source.name(self.ast).text_name(self.ast),
            expression,
            expression_kind: expression.kind(self.ast),
        };
    }

    // Go: checker/flow.go:1851 optionalChainContainsReference
    pub fn optional_chain_contains_reference(&mut self, mut source: Node, target: Node) -> bool {
        while is_optional_chain(self.ast, source) {
            source = source.expression(self.ast);
            if self.is_matching_reference(source, target) {
                return true;
            }
        }
        false
    }

    // Go: checker/flow.go:1861 getReferenceCandidate
    pub fn get_reference_candidate(&mut self, node: Node) -> Node {
        match node.kind(self.ast) {
            SyntaxKind::ParenthesizedExpression => {
                return self.get_reference_candidate(node.expression(self.ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(self.ast).kind(self.ast) {
                SyntaxKind::EqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    return self.get_reference_candidate(node.left(self.ast));
                }
                SyntaxKind::CommaToken => {
                    return self.get_reference_candidate(node.right(self.ast));
                }
                _ => {}
            },
            _ => {}
        }
        node
    }
    // Go: checker/flow.go:1876 getReferenceRoot
    // PERF: chkA. The parent, its kind and its operator are read once
    // (`node_parent_and_kind`).
    pub fn get_reference_root(&mut self, node: Node) -> Node {
        let (parent, parent_kind) = node_parent_and_kind(self.ast, node);
        if parent_kind == SyntaxKind::ParenthesizedExpression
            || parent_kind == SyntaxKind::BinaryExpression && {
                let operator = parent.operator_token(self.ast).kind(self.ast);
                operator == SyntaxKind::EqualsToken && parent.left(self.ast) == node
                    || operator == SyntaxKind::CommaToken && parent.right(self.ast) == node
            }
        {
            return self.get_reference_root(parent);
        }
        node
    }

    // Go: checker/flow.go:1886 hasMatchingArgument
    pub fn has_matching_argument(&mut self, expression: Node, reference: Node) -> bool {
        // PERF: the argument list is program data (`NodeSlice` is `Copy`), so
        // the loop reads it in place with no copy.
        // PERF: portonly1 item 5. Go `isOrContainsMatchingReference(reference,
        // argument)` (flow.go:1898) walks the access chain of `reference`
        // again for each argument (`containsMatchingReference`, flow.go:1841;
        // `optionalChainContainsReference`, flow.go:1851).
        // Go reads `Kind` and `Expression()` as fields; here each is a store
        // read, so the chain is read once, before the loop. The calls of
        // `is_matching_reference` are the same and in the same order.
        let mut reference_chain: smallvec::SmallVec<[Node; 4]> = smallvec::SmallVec::new();
        let mut source = reference;
        while is_access_expression(self.ast, source) {
            source = source.expression(self.ast);
            reference_chain.push(source);
        }
        for argument in expression.arguments(self.ast) {
            // Go `isOrContainsMatchingReference(reference, argument)`.
            let argument_kind = argument.kind(self.ast);
            if self.is_matching_reference_kind(reference, argument, argument_kind)
                || reference_chain.iter().any(|&source| {
                    self.is_matching_reference_kind(source, argument, argument_kind)
                })
                // `optionalChainContainsReference` is false at once unless the
                // argument is an optional chain (`is_optional_chain` tests
                // these kinds first).
                || matches!(
                    argument_kind,
                    SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                        | SyntaxKind::CallExpression
                        | SyntaxKind::NonNullExpression
                ) && self.optional_chain_contains_reference(argument, reference)
            {
                return true;
            }
        }
        if is_property_access_expression(self.ast, expression.expression(self.ast))
            && self.is_or_contains_matching_reference(
                reference,
                expression.expression(self.ast).expression(self.ast),
            )
        {
            return true;
        }
        false
    }

    // Go: checker/flow.go:1898 isOrContainsMatchingReference
    pub fn is_or_contains_matching_reference(&mut self, source: Node, target: Node) -> bool {
        self.is_matching_reference(source, target)
            || self.contains_matching_reference(source, target)
    }
}
