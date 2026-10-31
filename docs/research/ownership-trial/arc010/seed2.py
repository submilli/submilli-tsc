import re, sys
SRC = sys.argv[1] + '/crates/ts_goport/src/'
def edit(f, pairs):
    p = SRC + f; s = open(p, encoding='utf8').read()
    for a, b, *n in pairs:
        c = s.count(a)
        assert c == (n[0] if n else 1), (f, a, c)
        s = s.replace(a, b)
    open(p, 'w', encoding='utf8').write(s)
edit('ast/node.rs', [
 ('''#[derive(Clone, Copy, Debug)]
pub struct NodeSlice(SliceRepr);

#[derive(Clone, Copy, Debug)]
enum SliceRepr {
    /// Ts_ast ids in `file`.
    Ids {
        file: u32,
''', '''#[derive(Clone, Copy, Debug)]
pub struct NodeSlice<'a>(SliceRepr<'a>);

/// The variants that read a store or an arena at each use carry the context:
/// an iterator's `next` has no parameter to take it from.
#[derive(Clone, Copy, Debug)]
enum SliceRepr<'a> {
    /// Ts_ast ids in `file`.
    Ids {
        ast: &'a Ast,
        file: u32,
'''),
 ('''    Synthetic { list: SyntheticList, len: u32 },''', '''    Synthetic {
        ast: &'a Ast,
        list: SyntheticList,
        len: u32,
    },'''),
 ('''    FileList { file: u32, len: u32, host: Node },''', '''    FileList {
        ast: &'a Ast,
        file: u32,
        len: u32,
        host: Node,
    },'''),
 ('''    Store { list: StoreList, len: u32 },
}

impl Default for NodeSlice {
    fn default() -> Self {
        Self::NIL
    }
}

impl NodeSlice {''', '''    Store {
        ast: &'a Ast,
        list: StoreList,
        len: u32,
    },
}

impl Default for NodeSlice<'_> {
    fn default() -> Self {
        Self::NIL
    }
}

impl<'a> NodeSlice<'a> {'''),
 ('''    pub fn from_ids(file: usize, ids: &'static [crate::astdata::NodeId]) -> Self {
        Self(SliceRepr::Ids {
            file: file as u32,''', '''    pub fn from_ids(ast: &'a Ast, file: usize, ids: &'static [crate::astdata::NodeId]) -> Self {
        Self(SliceRepr::Ids {
            ast,
            file: file as u32,'''),
 ('''    pub fn from_file_imports(file: usize) -> Self {
        Self::from_file_list(file, Node::NIL)''', '''    pub fn from_file_imports(ast: &'a Ast, file: usize) -> Self {
        Self::from_file_list(ast, file, Node::NIL)'''),
 ('''    pub fn from_file_js_doc(file: usize, host: Node) -> Self {
        debug_assert!(host.is_some());
        Self::from_file_list(file, host)''', '''    pub fn from_file_js_doc(ast: &'a Ast, file: usize, host: Node) -> Self {
        debug_assert!(host.is_some());
        Self::from_file_list(ast, file, host)'''),
 ('''    fn from_file_list(file: usize, host: Node) -> Self {
        Self(SliceRepr::FileList {
            file: file as u32,
            len: file_list_len(file, host) as u32,''', '''    fn from_file_list(ast: &'a Ast, file: usize, host: Node) -> Self {
        Self(SliceRepr::FileList {
            ast,
            file: file as u32,
            len: file_list_len(ast, file, host) as u32,'''),
 ('''    pub fn from_store(list: StoreList) -> Self {
        Self(SliceRepr::Store {
            list,
            len: list.len() as u32,''', '''    pub fn from_store(ast: &'a Ast, list: StoreList) -> Self {
        Self(SliceRepr::Store {
            ast,
            list,
            len: list.len(ast) as u32,'''),
 ('''    pub fn from_synthetic(list: SyntheticList) -> Self {
        Self(SliceRepr::Synthetic {
            list,
            len: synthetic_list_len(list) as u32,''', '''    pub fn from_synthetic(ast: &'a Ast, list: SyntheticList) -> Self {
        Self(SliceRepr::Synthetic {
            ast,
            list,
            len: synthetic_list_len(ast, list) as u32,'''),
 ('''            SliceRepr::Ids { file, ids } => Node::new(file as usize, ids[i]),''',
  '''            SliceRepr::Ids { ast, file, ids } => Node::new(ast, file as usize, ids[i]),'''),
 ('''            SliceRepr::Synthetic { list, len } => {
                assert!(
                    i < len as usize,
                    "index {i} out of range for a slice of {len}"
                );
                synthetic_list_node(list, i)
            }
            SliceRepr::FileList { file, host, .. } => file_list_node(file as usize, host, i),
            SliceRepr::Store { list, .. } => store_list_node(list, i),''', '''            SliceRepr::Synthetic { ast, list, len } => {
                assert!(
                    i < len as usize,
                    "index {i} out of range for a slice of {len}"
                );
                synthetic_list_node(ast, list, i)
            }
            SliceRepr::FileList {
                ast, file, host, ..
            } => file_list_node(ast, file as usize, host, i),
            SliceRepr::Store { ast, list, .. } => store_list_node(ast, list, i),'''),
 ('''    pub fn iter(self) -> NodeSliceIter {
        let ids = match self.0 {''', '''    pub fn iter(self) -> NodeSliceIter<'a> {
        let ids = match self.0 {'''),
 ('''            SliceRepr::Ids { file, ids } => match frozen_store_ids(file as usize) {''',
  '''            SliceRepr::Ids { ast, file, ids } => match frozen_store_ids(ast, file as usize) {'''),
 ('''            SliceRepr::Store { list, len } if len as usize <= INLINE_NODES => {
                SliceIds::Inline(store_list_first_nodes(list))
            }
            SliceRepr::Store { list, .. } => SliceIds::Store(list),''', '''            SliceRepr::Store { ast, list, len } if len as usize <= INLINE_NODES => {
                SliceIds::Inline(store_list_first_nodes(ast, list))
            }
            SliceRepr::Store { ast, list, .. } => SliceIds::Store(ast, list),'''),
 ('''// PERF: 24 bytes. The synthetic list is a variant of `SyntheticList`, whose
// tag and index fit next to the length.
const _: () = assert!(std::mem::size_of::<NodeSlice>() == 24);''',
  '''// PERF: 32 bytes with the context, and 24 without it. The synthetic list is a
// variant of `SyntheticList`, whose tag and index fit next to the length.
const _: () = assert!(std::mem::size_of::<NodeSlice<'static>>() == 32);'''),
 ('''#[derive(Clone, Copy, Debug)]
enum SliceIds {''', '''#[derive(Clone, Copy, Debug)]
enum SliceIds<'a> {'''),
 ('''    Store(StoreList),
    /// The nodes of a short list''', '''    Store(&'a Ast, StoreList),
    /// The nodes of a short list'''),
 ('''pub struct NodeSliceIter {
    slice: NodeSlice,
    ids: SliceIds,''', '''pub struct NodeSliceIter<'a> {
    slice: NodeSlice<'a>,
    ids: SliceIds<'a>,'''),
 ('''impl NodeSliceIter {''', '''impl NodeSliceIter<'_> {'''),
 ('''            &SliceIds::Store(list) => store_list_node(list, i),''', '''            &SliceIds::Store(ast, list) => store_list_node(ast, list, i),'''),
 ('''impl Iterator for NodeSliceIter {''', '''impl Iterator for NodeSliceIter<'_> {'''),
 ('''impl DoubleEndedIterator for NodeSliceIter {''', '''impl DoubleEndedIterator for NodeSliceIter<'_> {'''),
 ('''impl ExactSizeIterator for NodeSliceIter {}''', '''impl ExactSizeIterator for NodeSliceIter<'_> {}'''),
 ('''impl IntoIterator for NodeSlice {
    type Item = Node;
    type IntoIter = NodeSliceIter;

    fn into_iter(self) -> NodeSliceIter {''', '''impl<'a> IntoIterator for NodeSlice<'a> {
    type Item = Node;
    type IntoIter = NodeSliceIter<'a>;

    fn into_iter(self) -> NodeSliceIter<'a> {'''),
 ('''impl IntoIterator for &NodeSlice {
    type Item = Node;
    type IntoIter = NodeSliceIter;

    fn into_iter(self) -> NodeSliceIter {''', '''impl<'a> IntoIterator for &NodeSlice<'a> {
    type Item = Node;
    type IntoIter = NodeSliceIter<'a>;

    fn into_iter(self) -> NodeSliceIter<'a> {'''),
])
edit('ast/store.rs', [
 ('''static REGISTRY: Ast = Ast {''', '''impl std::fmt::Debug for Ast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ast")
    }
}

static REGISTRY: Ast = Ast {'''),
])
