#!/usr/bin/env python3
"""ARC-010 seed: the hand-written part of the context. Run on a base export.
The macros, `Ast`, `file_block`, `NodeSlice<'a>`. Everything else is the codemod."""
import re, sys
SRC = sys.argv[1] + '/crates/ts_goport/src/'
TY = '&crate::ast::Ast'
def edit(f, pairs):
    p = SRC + f; s = open(p, encoding='utf8').read()
    for a, b, *n in pairs:
        c = s.count(a)
        assert c == (n[0] if n else 1), (f, a, c)
        s = s.replace(a, b)
    open(p, 'w', encoding='utf8').write(s)

# ── macro definitions ────────────────────────────────────────────────
edit('ast/node.rs', [
 ('''    ($n:expr, [$($v:ident),+]) => {
        match frozen_store_kind($n) {''', '''    ($ast:expr, $n:expr, [$($v:ident),+]) => {
        match frozen_store_kind($ast, $n) {'''),
 ('''pub(crate) fn read_data_miss<R>(n: Node, read: impl FnOnce(NodeData<'_>) -> R) -> R {
    assert!(n.is_some(), "nil node dereference");
    crate::ast::synthetic::read_ast_node_miss(n, read)
}''', '''pub(crate) fn read_data_miss<R>(__cx: &crate::ast::Ast, n: Node, read: impl FnOnce(NodeData<'_>) -> R) -> R {
    assert!(n.is_some(), "nil node dereference");
    crate::ast::synthetic::read_ast_node_miss(__cx, n, read)
}'''),
 ('''macro_rules! by_data {
    ($n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$file:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node(node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                debug_assert!(!with_data!(node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)));
                $def
            }
            _ => match frozen.and_then(FrozenNode::data) {
                Some(d) => match_data!(node.file_index(), d, $def, $([$($v),+] => |$file, $d| $e),+),
                None => read_data_miss(node, |d| {''', '''macro_rules! by_data {
    ($ast:expr, $n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$file:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                debug_assert!(!with_data!($ast, node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)));
                $def
            }
            _ => match frozen.and_then(FrozenNode::data) {
                Some(d) => match_data!(node.file_index(), d, $def, $([$($v),+] => |$file, $d| $e),+),
                None => read_data_miss($ast, node, |d| {'''),
 ('''macro_rules! by_child_ids {
    ($n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$ids:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node(node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                debug_assert!(!with_data!(node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)));
                $def
            }''', '''macro_rules! by_child_ids {
    ($ast:expr, $n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$ids:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                debug_assert!(!with_data!($ast, node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)));
                $def
            }'''),
 ('''                None => read_data_miss(node, |d| {
                    let ids = ChildIds::File(node.file_index());''', '''                None => read_data_miss($ast, node, |d| {
                    let ids = ChildIds::File(node.file_index());'''),
 ('''macro_rules! list_by_data {
    ($n:expr, $of:ident, $def:expr, $([$($v:ident),+ $(,)?] => $how:ident $field:ident),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node(node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => $def,
            _ => frozen_list_of!($of, node, frozen, |d| match d {''', '''macro_rules! list_by_data {
    ($ast:expr, $n:expr, $of:ident, $def:expr, $([$($v:ident),+ $(,)?] => $how:ident $field:ident),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => $def,
            _ => frozen_list_of!($of, $ast, node, frozen, |d| match d {'''),
 ('''    (list_of, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read list_of, $n, $frozen, |$d| $body, NodeList, nodes)
    };
    (modifiers_of, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read modifiers_of, $n, $frozen, |$d| $body, ModifierList, modifiers)
    };
    (@read $of:ident, $n:expr, $frozen:expr, |$d:ident| $body:expr, $list:ident, $as:ident) => {{''',
  '''    (list_of, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read list_of, $ast, $n, $frozen, |$d| $body, NodeList, nodes)
    };
    (modifiers_of, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read modifiers_of, $ast, $n, $frozen, |$d| $body, ModifierList, modifiers)
    };
    (@read $of:ident, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr, $list:ident, $as:ident) => {{'''),
 ('''            None => $of!(n__, |$d| $body),''', '''            None => $of!($ast, n__, |$d| $body),'''),
 ('''macro_rules! with_child_ids {
    ($n:expr, |$d:ident, $ids:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::frozen_store_node(n__).and_then(|f| Some((f.data()?, f.ids()))) {''',
  '''macro_rules! with_child_ids {
    ($ast:expr, $n:expr, |$d:ident, $ids:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::frozen_store_node($ast, n__).and_then(|f| Some((f.data()?, f.ids()))) {'''),
 ('''            None => $crate::ast::read_data_miss(n__, |data__| {
                let $d: $crate::astdata::NodeData<'_> = data__;
                let $ids =''', '''            None => $crate::ast::read_data_miss($ast, n__, |data__| {
                let $d: $crate::astdata::NodeData<'_> = data__;
                let $ids ='''),
 ('''        $vis:vis fn $name:ident, $name_in:ident($n:ident) -> $ty:ty {''',
  '''        $vis:vis fn $name:ident, $name_in:ident($ast:ident, $n:ident) -> $ty:ty {'''),
 ('''        $vis fn $name(self) -> $ty {
            let $n: Node = self;
            by_data!($n, $def, $([$($v),+] => |$file, $d| $e),+)
        }''', '''        $vis fn $name(self, $ast: &crate::ast::Ast) -> $ty {
            let $n: Node = self;
            by_data!($ast, $n, $def, $([$($v),+] => |$file, $d| $e),+)
        }'''),
 ('''        $vis fn $name_in(self, d: LoadedData) -> $ty {
            let Some(d) = d else {
                return self.$name();
            };
            let $n: Node = self;
            debug_assert!(is_data_of(d, $n), "data of another node");''',
  '''        $vis fn $name_in(self, $ast: &crate::ast::Ast, d: LoadedData) -> $ty {
            let Some(d) = d else {
                return self.$name($ast);
            };
            let $n: Node = self;
            debug_assert!(is_data_of($ast, d, $n), "data of another node");'''),
 ('''        pub fn modifiers(self) -> ModifierList {
            list_by_data!(self, modifiers_of, ModifierList::NIL, [$($v),+] => mods modifiers)
        }''', '''        pub fn modifiers(self, __cx: &crate::ast::Ast) -> ModifierList {
            list_by_data!(__cx, self, modifiers_of, ModifierList::NIL, [$($v),+] => mods modifiers)
        }'''),
 ('''        pub fn modifiers_in(self, d: LoadedData) -> ModifierList {
            let Some(d) = d else {
                return self.modifiers();
            };
            debug_assert!(is_data_of(d, self), "data of another node");''',
  '''        pub fn modifiers_in(self, __cx: &crate::ast::Ast, d: LoadedData) -> ModifierList {
            let Some(d) = d else {
                return self.modifiers(__cx);
            };
            debug_assert!(is_data_of(__cx, d, self), "data of another node");'''),
 ('''|_f, d| d.modifiers.map_or(ModifierList::NIL, |m| data_modifiers(self, m))''',
  '''|_f, d| d.modifiers.map_or(ModifierList::NIL, |m| data_modifiers(__cx, self, m))'''),
 # the arm macros pass `$cx` to their callables
 ('''macro_rules! name_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident, $req:ident) => {''', '''macro_rules! name_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {'''),
 ('''macro_rules! expression_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident, $req:ident) => {''', '''macro_rules! expression_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {'''),
 ('''macro_rules! question_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident, $req:ident) => {''', '''macro_rules! question_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {'''),
 ('''macro_rules! type_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident, $req:ident) => {''', '''macro_rules! type_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {'''),
 ('''macro_rules! initializer_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident, $req:ident) => {''', '''macro_rules! initializer_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {'''),
 ('''macro_rules! postfix_arms {
    ($mac:ident!($($pre:tt)*), $opt:ident) => {''', '''macro_rules! postfix_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident) => {'''),
 # the accessor macros take the name their arms use
 ('''macro_rules! initializer_data_accessor {
    ($($arms:tt)*) => {
        data_accessor! {
            fn initializer_data, initializer_data_in(n) -> Node {''',
  '''macro_rules! initializer_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn initializer_data, initializer_data_in($ast, n) -> Node {'''),
 ('''macro_rules! name_data_accessor {
    ($($arms:tt)*) => {
        data_accessor! {
            #[inline(never)]
            fn name_data, name_data_in(n) -> Node {
                Node::NIL,
                // PORT: a QualifiedName that Go parses as a PropertyAccessExpression.
                [QualifiedName] => |f, d| if n.kind() == SyntaxKind::PropertyAccessExpression {
                    req(f, d.right)''', '''macro_rules! name_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            #[inline(never)]
            fn name_data, name_data_in($ast, n) -> Node {
                Node::NIL,
                // PORT: a QualifiedName that Go parses as a PropertyAccessExpression.
                [QualifiedName] => |f, d| if n.kind($ast) == SyntaxKind::PropertyAccessExpression {
                    req($ast, f, d.right)'''),
 ('''macro_rules! postfix_token_data_accessor {
    ($($arms:tt)*) => {
        data_accessor! {
            fn postfix_token_data, postfix_token_data_in(n) -> Node {''',
  '''macro_rules! postfix_token_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn postfix_token_data, postfix_token_data_in($ast, n) -> Node {'''),
 ('''macro_rules! own_question_token_accessor {
    ($($arms:tt)*) => {
        data_accessor! {
            fn own_question_token, own_question_token_in(n) -> Option<Node> {''',
  '''macro_rules! own_question_token_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn own_question_token, own_question_token_in($ast, n) -> Option<Node> {'''),
 # invocations of the arm macros
 ('name_arms!(name_data_accessor!(), opt, req);', 'name_arms!(name_data_accessor!(__cx;), __cx, opt, req);'),
 ('initializer_arms!(initializer_data_accessor!(), opt, req);', 'initializer_arms!(initializer_data_accessor!(__cx;), __cx, opt, req);'),
 ('postfix_arms!(postfix_token_data_accessor!(), opt);', 'postfix_arms!(postfix_token_data_accessor!(__cx;), __cx, opt);'),
 ('question_arms!(own_question_token_accessor!(), some_opt, some_req);', 'question_arms!(own_question_token_accessor!(__cx;), __cx, some_opt, some_req);'),
 ('type_arms!(by_data!(self, Node::NIL,), opt, req)', 'type_arms!(by_data!(__cx, self, Node::NIL,), __cx, opt, req)'),
 # the store column has no context: its callables ignore `()`
 ('''    let id_opt = |_: usize, id: Option<crate::astdata::NodeId>| Some(column_opt_id(id));
    let id_req = |_: usize, id: crate::astdata::NodeId| Some(column_req_id(id));
    let name = name_arms!(
        match_data!(0, data, Some(0), [QualifiedName] => |_f, _d| None,),
        id_opt,
        id_req
    );''', '''    let id_opt = |_: (), _: usize, id: Option<crate::astdata::NodeId>| Some(column_opt_id(id));
    let id_req = |_: (), _: usize, id: crate::astdata::NodeId| Some(column_req_id(id));
    let name = name_arms!(
        match_data!(0, data, Some(0), [QualifiedName] => |_f, _d| None,),
        (),
        id_opt,
        id_req
    );'''),
 ('''        move |_: usize, id: Option<crate::astdata::NodeId>| Some((tag, column_opt_id(id)))''',
  '''        move |_: (), _: usize, id: Option<crate::astdata::NodeId>| Some((tag, column_opt_id(id)))'''),
 ('''        |tag: u32| move |_: usize, id: crate::astdata::NodeId| Some((tag, column_req_id(id)));''',
  '''        |tag: u32| move |_: (), _: usize, id: crate::astdata::NodeId| Some((tag, column_req_id(id)));'''),
 ('let type_id = type_arms!(match_data!(0, data, None,), id_opt, id_req);', 'let type_id = type_arms!(match_data!(0, data, None,), (), id_opt, id_req);'),
 ('let initializer_id = initializer_arms!(match_data!(0, data, None,), id_opt, id_req);', 'let initializer_id = initializer_arms!(match_data!(0, data, None,), (), id_opt, id_req);'),
 ('''        expression_arms!(
            other_column_match!(@postfix $data, $postfix, $q_opt, $q_req,),
            $expr_opt,''', '''        expression_arms!(
            other_column_match!(@postfix $data, $postfix, $q_opt, $q_req,),
            (),
            $expr_opt,'''),
 ('''postfix_arms!(other_column_match!(@question $data, $q_opt, $q_req, $($arms)*), $postfix)''',
  '''postfix_arms!(other_column_match!(@question $data, $q_opt, $q_req, $($arms)*), (), $postfix)'''),
 ('''question_arms!(other_column_match!(@match $data, $($arms)*), $q_opt, $q_req)''',
  '''question_arms!(other_column_match!(@match $data, $($arms)*), (), $q_opt, $q_req)'''),
 ('''fn opt(file: usize, id: Option<crate::astdata::NodeId>) -> Node {''', '''fn opt(__cx: &crate::ast::Ast, file: usize, id: Option<crate::astdata::NodeId>) -> Node {'''),
 ('''fn req(file: usize, id: crate::astdata::NodeId) -> Node {''', '''fn req(__cx: &crate::ast::Ast, file: usize, id: crate::astdata::NodeId) -> Node {'''),
 ('''fn some_opt(file: usize, id: Option<crate::astdata::NodeId>) -> Option<Node> {
    Some(opt(file, id))''', '''fn some_opt(__cx: &crate::ast::Ast, file: usize, id: Option<crate::astdata::NodeId>) -> Option<Node> {
    Some(opt(__cx, file, id))'''),
 ('''fn some_req(file: usize, id: crate::astdata::NodeId) -> Option<Node> {
    Some(req(file, id))''', '''fn some_req(__cx: &crate::ast::Ast, file: usize, id: crate::astdata::NodeId) -> Option<Node> {
    Some(req(__cx, file, id))'''),
])
# `$opt(f, ...)` in the arm macros
p = SRC + 'ast/node.rs'; s = open(p, encoding='utf8').read()
for o in ['$opt', '$req', '$postfix']:
    s, n = re.subn(re.escape(o) + r'\(f, ', o + '($cx, f, ', s)
s = re.sub(r'kind_lacks_data! \{ self, \}', 'kind_lacks_data! { __cx, self, }', s)
s = re.sub(r'data_is_variant! \{ d, \}', 'data_is_variant! { d, }', s)
# fn name, name_in(n) of data_accessor! invocations
s, n = re.subn(r'(fn \w+, \w+_in\()(\w+)\)( -> )', r'\1__cx, \2)\3', s); print('accessors', n)
open(p, 'w', encoding='utf8').write(s)
edit('ast/synthetic.rs', [
 ('''macro_rules! with_data {
    ($n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node(n__) {''', '''macro_rules! with_data {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node($ast, n__) {'''),
 ('''            None => $crate::ast::synthetic::read_ast_node_miss(n__, |data__| {''',
  '''            None => $crate::ast::synthetic::read_ast_node_miss($ast, n__, |data__| {'''),
 ('''macro_rules! list_of {
    ($n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node_lists(n__) {''', '''macro_rules! list_of {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node_lists($ast, n__) {'''),
 ('''$crate::ast::synthetic::scoped_node_list_of(n__, &SITE, |$d| $body)''', '''$crate::ast::synthetic::scoped_node_list_of($ast, n__, &SITE, |$d| $body)'''),
 ('''macro_rules! modifiers_of {
    ($n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node_lists(n__) {''', '''macro_rules! modifiers_of {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::static_tier_ast_node_lists($ast, n__) {'''),
 ('''$crate::ast::synthetic::scoped_modifiers_of(n__, &SITE, |$d| $body)''', '''$crate::ast::synthetic::scoped_modifiers_of($ast, n__, &SITE, |$d| $body)'''),
])
# invocations of the read macros: the context is the first argument
INV = re.compile(r'(?<![\w$!])(by_data|by_child_ids|list_by_data|with_child_ids|with_data|list_of|modifiers_of|kind_lacks_data)!\((?!\$ast)')
import glob, os
n = 0
for p in glob.glob(SRC + '**/*.rs', recursive=True):
    s = open(p, encoding='utf8').read(); out = []
    for l in s.split('\n'):
        t = l.lstrip()
        if not t.startswith('//') and INV.search(l) and 'macro_rules' not in l:
            l, c = INV.subn(lambda m: m.group(1) + '!(__cx, ', l); n += c
        out.append(l)
    open(p, 'w', encoding='utf8').write('\n'.join(out))
print('invocations', n)

# ── Ast and the registry ─────────────────────────────────────────────
edit('ast/store.rs', [
 ('''/// The next unused file id. Only `publish_file_stores` changes it.
static PUBLISHED: AtomicUsize''', '''/// Everything a node read needs (`docs/architecture.md`). Every read takes it,
/// as the first parameter after the receiver. Until ARC-003 moves the node
/// store here, it is a handle on the process registry; the fields keep a read
/// loading the context first, as a read of an owned table will.
pub struct Ast {
    low_blocks: &'static [BlockEntry; LOW_BLOCKS],
    high_blocks: &'static [OnceLock<Box<[BlockEntry; HIGH_CHUNK]>>;
                 (FILE_ID_LIMIT - LOW_BLOCKS) / HIGH_CHUNK],
}

static REGISTRY: Ast = Ast {
    low_blocks: &FILE_BLOCKS,
    high_blocks: &HIGH_BLOCKS,
};

impl Ast {
    /// The one context of the process, for the callers at the top of a
    /// compilation (`docs/work-items/ARC-010.md` lists them). ARC-002 gives
    /// them an owned `Ast` instead.
    #[must_use]
    pub fn registry() -> &'static Ast {
        &REGISTRY
    }
}

/// The next unused file id. Only `publish_file_stores` changes it.
static PUBLISHED: AtomicUsize'''),
 ('''fn file_block(file: usize) -> Option<&'static FileBlock> {
    #[cfg(debug_assertions)]
    if let Some(b) = registry_block(file)
        && !block_is_owned(b, file)
    {
        super::file_version::released(file);
    }
    if let Some(entry) = FILE_BLOCKS.get(file) {
        return entry.0.get();
    }''', '''fn file_block(__cx: &Ast, file: usize) -> Option<&'static FileBlock> {
    #[cfg(debug_assertions)]
    if let Some(b) = registry_block(__cx, file)
        && !block_is_owned(b, file)
    {
        super::file_version::released(file);
    }
    if let Some(entry) = __cx.low_blocks.get(file) {
        return entry.0.get();
    }'''),
 ('''    high_block_path();
    high_file_block(file)''', '''    high_block_path();
    high_file_block(__cx, file)'''),
 ('''fn registry_block(file: usize) -> Option<&'static FileBlock> {
    match FILE_BLOCKS.get(file) {
        Some(entry) => entry.0.get(),
        None if file >= FILE_ID_LIMIT => None,
        None => high_file_block(file),''', '''fn registry_block(__cx: &Ast, file: usize) -> Option<&'static FileBlock> {
    match __cx.low_blocks.get(file) {
        Some(entry) => entry.0.get(),
        None if file >= FILE_ID_LIMIT => None,
        None => high_file_block(__cx, file),'''),
 ('''fn high_file_block(file: usize) -> Option<&'static FileBlock> {
    let i = file - LOW_BLOCKS;
    HIGH_BLOCKS.get(i / HIGH_CHUNK)?.get()?[i % HIGH_CHUNK]''', '''fn high_file_block(__cx: &Ast, file: usize) -> Option<&'static FileBlock> {
    let i = file - LOW_BLOCKS;
    __cx.high_blocks.get(i / HIGH_CHUNK)?.get()?[i % HIGH_CHUNK]'''),
 ('''fn set_file_block(file: usize, block: FileBlock) {
    debug_assert!(block_is_owned(&block, file), "the block of file {file}");
    let entry = match FILE_BLOCKS.get(file) {''', '''fn set_file_block(__cx: &Ast, file: usize, block: FileBlock) {
    debug_assert!(block_is_owned(&block, file), "the block of file {file}");
    let entry = match __cx.low_blocks.get(file) {'''),
 ('''            &HIGH_BLOCKS[i / HIGH_CHUNK].get_or_init(new_high_chunk)[i % HIGH_CHUNK]''',
  '''            &__cx.high_blocks[i / HIGH_CHUNK].get_or_init(new_high_chunk)[i % HIGH_CHUNK]'''),
])
