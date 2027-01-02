//! The effective arguments of a call (`EffectiveArgs`), with spreads and synthetic
//! expressions.

use crate::prelude::*;

/// The arguments of a call up to which one is looked for among them all.
const FEW_ARGUMENTS: usize = 32;

/// The result of `get_effective_call_arguments`: Go `[]*ast.Node`.
// PERF: callcopy1. Go returns the call's own argument list without a copy.
// `Slice` is that list; it is `Copy`, so a caller that needs only a length
// or a position reads it in place. The other cases build a new list.
#[derive(Debug)]
pub enum EffectiveArgs<'a> {
    /// The call's arguments, with no spread (`node.arguments()`).
    Slice(NodeSlice<'a>),
    /// Synthetic arguments: spreads of tuple types, tagged templates and
    /// `instanceof`.
    Owned(Vec<Node>),
}

impl<'a> EffectiveArgs<'a> {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Slice(args) => args.len(),
            Self::Owned(args) => args.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Go `args[i]`. Panics when `i` is out of range, like Go.
    #[must_use]
    pub fn get(&self, i: usize) -> Node {
        match self {
            Self::Slice(args) => args.get(i),
            Self::Owned(args) => args[i],
        }
    }

    #[must_use]
    pub fn iter(&self) -> EffectiveArgsIter<'_> {
        match self {
            Self::Slice(args) => EffectiveArgsIter::Slice(args.iter()),
            Self::Owned(args) => EffectiveArgsIter::Owned(args.iter()),
        }
    }
}

/// Iterator over `EffectiveArgs`. Yields `Node` by value.
pub enum EffectiveArgsIter<'a> {
    Slice(NodeSliceIter<'a>),
    Owned(std::slice::Iter<'a, Node>),
}

impl Iterator for EffectiveArgsIter<'_> {
    type Item = Node;

    #[inline]
    fn next(&mut self) -> Option<Node> {
        match self {
            Self::Slice(iter) => iter.next(),
            Self::Owned(iter) => iter.next().copied(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Slice(iter) => iter.size_hint(),
            Self::Owned(iter) => iter.size_hint(),
        }
    }
}

impl ExactSizeIterator for EffectiveArgsIter<'_> {}

impl<'a> Checker<'a> {
    // Returns the effective arguments for an expression that works like a function invocation.
    // Go: checker/checker.go:30686 getEffectiveCallArguments
    // PERF: portonly1 item 5. Go tests the kind with `ast.IsX(node)`, a field
    // read each. Here each test was a store read, so the kind is read once.
    pub fn get_effective_call_arguments(&mut self, node: Node) -> EffectiveArgs<'a> {
        let kind = node.kind(self.ast);
        if kind == SyntaxKind::TaggedTemplateExpression {
            let template = node.template(self.ast);
            let get_global_template_strings_array_type =
                self.get_global_template_strings_array_type.clone();
            let template_strings_array_type = get_global_template_strings_array_type(self);
            let first_arg = self.create_synthetic_expression(
                template,
                template_strings_array_type,
                false,
                Node::NIL,
            );
            if !is_template_expression(self.ast, template) {
                return EffectiveArgs::Owned(vec![first_arg]);
            }
            let spans = template.template_spans(self.ast).nodes(self.ast);
            let mut args = Vec::with_capacity(spans.len() + 1);
            args.push(first_arg);
            for span in spans.iter() {
                args.push(span.expression(self.ast));
            }
            return EffectiveArgs::Owned(args);
        } else if kind == SyntaxKind::BinaryExpression {
            // Handles instanceof operator
            return EffectiveArgs::Owned(vec![node.left(self.ast)]);
        }
        // PERF: callcopy1. Without a spread the result is the argument list
        // itself (`NodeSlice` is program data), like Go, which returns
        // `node.Arguments()` without a copy. The spread search is
        // `get_spread_argument_index` on the slice.
        let args = node.arguments(self.ast);
        if let Some(spread_index) = args.iter().position(|n| is_spread_argument(self.ast, n)) {
            // Create synthetic arguments from spreads of tuple types.
            let mut effective_args: Vec<Node> = args.iter().take(spread_index).collect();
            for arg in args.iter().skip(spread_index) {
                let mut spread_type = TypeId::NIL;
                // We can call checkExpressionCached because spread expressions never have a contextual type.
                if is_spread_element(self.ast, arg) {
                    if !self.flow_loop_stack.is_empty() {
                        spread_type = self.check_expression(arg.expression(self.ast));
                    } else {
                        spread_type = self.check_expression_cached(arg.expression(self.ast));
                    }
                }
                if spread_type.is_some() && self.is_tuple_type(spread_type) {
                    let element_types = self.get_element_types(spread_type);
                    for (i, t) in element_types.into_iter().enumerate() {
                        let flags = self.target_tuple_type(spread_type).element_infos[i].flags;
                        let labeled_declaration = self.target_tuple_type(spread_type).element_infos
                            [i]
                            .labeled_declaration;
                        let mut synthetic_type = t;
                        if flags.intersects(ElementFlags::REST) {
                            synthetic_type = self.create_array_type(t);
                        }
                        let synthetic_arg = self.create_synthetic_expression(
                            arg,
                            synthetic_type,
                            flags.intersects(ElementFlags::VARIABLE),
                            labeled_declaration,
                        );
                        effective_args.push(synthetic_arg);
                    }
                } else {
                    effective_args.push(arg);
                }
            }
            return EffectiveArgs::Owned(effective_args);
        }
        EffectiveArgs::Slice(args)
    }

    /// PORT: perf. The index of `arg` among the arguments of a call of more than
    /// [`FEW_ARGUMENTS`], none a spread: the arguments stand in the order of
    /// their positions, so it is searched for by its own. `None` where it is to
    /// be looked for among the effective arguments (D-2113).
    pub(crate) fn argument_of_many(&self, call: Node, arg: Node) -> Option<i32> {
        if !matches!(
            call.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return None;
        }
        let args = call.arguments(self.ast);
        if args.len() <= FEW_ARGUMENTS {
            return None;
        }
        let has_spread = match self.call_with_a_spread.get() {
            Some((known, has_spread)) if known == call => has_spread,
            _ => {
                let has_spread = args.iter().any(|arg| is_spread_argument(self.ast, arg));
                self.call_with_a_spread.set(Some((call, has_spread)));
                has_spread
            }
        };
        if has_spread {
            return None;
        }
        let at = arg.pos(self.ast);
        let (mut low, mut high) = (0, args.len());
        while low < high {
            let middle = low.midpoint(high);
            if args.get(middle).pos(self.ast) < at {
                low = middle.saturating_add(1);
            } else {
                high = middle;
            }
        }
        (low < args.len() && args.get(low) == arg)
            .then(|| i32::try_from(low).ok())
            .flatten()
    }

    // Go: checker/checker.go:30752 getSpreadArgumentIndex
    pub fn get_spread_argument_index(&self, args: &[Node]) -> i32 {
        match args
            .iter()
            .position(|&arg| is_spread_argument(self.ast, arg))
        {
            Some(i) => i as i32,
            None => -1,
        }
    }
}

// Go: checker/checker.go:30756 isSpreadArgument
// PERF: portonly1 item 5. Go reads `arg.Kind` twice as a field; here the
// kind is one store read.
pub fn is_spread_argument(ast: &Ast, arg: Node) -> bool {
    match arg.kind(ast) {
        SyntaxKind::SpreadElement => true,
        SyntaxKind::SyntheticExpression => arg.is_spread(ast),
        _ => false,
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:30760 createSyntheticExpression
    pub fn create_synthetic_expression(
        &mut self,
        parent: Node,
        t: TypeId,
        is_spread: bool,
        tuple_name_source: Node,
    ) -> Node {
        let result = self
            .factory
            .new_synthetic_expression(t, is_spread, tuple_name_source);
        set_node_loc(self.ast, result, parent.loc(self.ast));
        set_node_parent(self.ast, result, parent);
        result
    }

    // Go: checker/checker.go:30767 getSpreadIndices
    pub fn get_spread_indices(&mut self, node: Node) -> (i32, i32) {
        if !self.array_literal_links.get(node).indices_computed {
            let (mut first, mut last) = (-1i32, -1i32);
            for (i, element) in node.elements(self.ast).iter().enumerate() {
                if is_spread_element(self.ast, element) {
                    if first < 0 {
                        first = i as i32;
                    }
                    last = i as i32;
                }
            }
            let links = self.array_literal_links.get(node);
            links.first_spread_index = first;
            links.last_spread_index = last;
            links.indices_computed = true;
        }
        let links = self.array_literal_links.get(node);
        (links.first_spread_index, links.last_spread_index)
    }
}
