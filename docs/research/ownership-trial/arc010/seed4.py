import re, sys
SRC = '/tmp/arc010/work/crates/ts_goport/src/'
def edit(f, pairs):
    p = SRC + f; s = open(p, encoding='utf8').read()
    for a, b, *n in pairs:
        c = s.count(a)
        assert c == (n[0] if n else 1), (f, a, c)
        s = s.replace(a, b)
    open(p, 'w', encoding='utf8').write(s)
def fields(f, head):
    s = open(SRC + f, encoding='utf8').read(); i = s.index(head); j = s.index('\n}\n', i)
    return [m.group(1) for m in re.finditer(r'^    (?:pub(?:\(\w+\))? )?(\w+):', s[i:j], re.M) if m.group(1) != '__cx']
def ctor(fs, ty='Self'):
    return 'Self {\n            __cx,\n' + ''.join(f'            {x}: Default::default(),\n' for x in fs) + '        }'
edit('ast/factory.rs', [
 ('''#[derive(Debug, Default)]
pub struct NodeFactory {''', '''#[derive(Debug)]
pub struct NodeFactory {'''),
 ('''    pub fn new() -> Self {
        Self::default()
    }''', '''    pub fn new(__cx: &'static crate::ast::Ast) -> Self {
        Self {
            __cx,
            hooks: NodeFactoryHooks::default(),
            node_count: std::cell::Cell::default(),
            text_count: std::cell::Cell::default(),
            target: NodeFactoryTarget::default(),
            print_owned: std::cell::Cell::default(),
        }
    }'''),
 ('''    pub fn for_file(store: usize) -> Self {
        Self {
            target: NodeFactoryTarget::File(store),
            ..Self::default()
        }''', '''    pub fn for_file(__cx: &'static crate::ast::Ast, store: usize) -> Self {
        Self {
            target: NodeFactoryTarget::File(store),
            ..Self::new(__cx)
        }'''),
])
s = open(SRC + 'ast/factory.rs', encoding='utf8').read()
print(re.findall(r'.*Self::default\(\).*', s)[:5], re.findall(r'.*fn new_with_hooks.*\n.*\n.*\n.*', s)[:2])
edit('ast/visitor.rs', [('default_factory: NodeFactory::default(),', 'default_factory: NodeFactory::new(__cx),', 2),
 ("pub fn new_node_visitor<'a, C>(__cx: &crate::ast::Ast,", "pub fn new_node_visitor<'a, C>(__cx: &'static crate::ast::Ast,"),
 ("pub fn new_node_visitor_ref<'a, C>(__cx: &crate::ast::Ast,", "pub fn new_node_visitor_ref<'a, C>(__cx: &'static crate::ast::Ast,")])
edit('printer/printer_p5.rs', [('static COMMENT_RANGE_FACTORY: NodeFactory = NodeFactory::default();', 'static COMMENT_RANGE_FACTORY: NodeFactory = NodeFactory::new(crate::ast::Ast::registry());')])
bf = fields('binder/binder_p1.rs', 'pub struct Binder {')
edit('binder/binder_p1.rs', [
 ('''#[derive(Default)]
pub struct Binder {''', '''pub struct Binder {'''),
 ('''        ..Binder::default()
    };''', '''        ..Binder::new(__cx)
    };'''),
])
s = open(SRC + 'binder/binder_p1.rs', encoding='utf8').read()
i = s.index('impl Binder {'); s = s[:i] + '''impl Binder {
    /// A binder with every field at its zero value.
    fn new(__cx: &'static crate::ast::Ast) -> Self {
        ''' + ctor(bf) + '''
    }
}

''' + s[i:]
open(SRC + 'binder/binder_p1.rs', 'w', encoding='utf8').write(s)
ef = fields('printer/emit_context.rs', 'pub struct EmitContext {')
edit('printer/emit_context.rs', [
 ('''#[derive(Default)]
pub struct EmitContext {''', '''pub struct EmitContext {'''),
 ('''pub fn new_emit_context() -> Rc<EmitContext> {
    let c = Rc::new(EmitContext::default());''', '''pub fn new_emit_context(__cx: &'static crate::ast::Ast) -> Rc<EmitContext> {
    let c = Rc::new(EmitContext::new(__cx));'''),
 ('''impl EmitContext {
    /// Go `c.Factory`.''', '''impl EmitContext {
    /// A context with every field at its zero value.
    fn new(__cx: &'static crate::ast::Ast) -> Self {
        ''' + ctor(ef) + '''
    }

    /// Go `c.Factory`.'''),
])
nf = fields('printer/name_generator.rs', 'pub struct NameGenerator {')
edit('printer/name_generator.rs', [
 ('''#[derive(Default)]
pub struct NameGenerator {''', '''pub struct NameGenerator {'''),
 ('''impl NameGenerator {''', '''impl NameGenerator {
    /// A generator with every field at its zero value.
    #[must_use]
    pub fn new(__cx: &'static crate::ast::Ast) -> Self {
        ''' + ctor(nf) + '''
    }
'''),
])
edit('printer/printer_p1.rs', [('name_generator: NameGenerator::default(),', 'name_generator: NameGenerator::new(__cx),')])
edit('pseudochecker/mod.rs', [
 ('''#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PseudoChecker {''', '''#[derive(Clone, Copy, Debug)]
pub struct PseudoChecker {'''),
 ('''pub fn new_pseudo_checker(__cx: &crate::ast::Ast,''', '''pub fn new_pseudo_checker(__cx: &'static crate::ast::Ast,'''),
])
# fn pointer parameters take the context first
edit('ast/node.rs', [('propagate: fn(Node) -> SubtreeFacts', 'propagate: fn(&crate::ast::Ast, Node) -> SubtreeFacts')])
edit('ast/utilities_p2.rs', [('callbacks: &[fn(Node) -> bool]', 'callbacks: &[fn(&crate::ast::Ast, Node) -> bool]')])
edit('ast/utilities_p5.rs', [('pred: fn(Node) -> bool,', 'pred: fn(&crate::ast::Ast, Node) -> bool,'), ('callee_selector: fn(Node) -> Node,', 'callee_selector: fn(&crate::ast::Ast, Node) -> Node,')])
edit('checker/nodebuilder.rs', [('is_decl_kind: fn(Node) -> bool,', 'is_decl_kind: fn(&crate::ast::Ast, Node) -> bool,')])
edit('frontend/parser/utilities.rs', [('check: fn(Node) -> bool', 'check: fn(&crate::ast::Ast, Node) -> bool', 2)])
edit('ast/file_version.rs', [
 ('''    ($file:expr, $key:expr, |$g:ident, $k:ident| $part:expr) => {{
        let key: usize = $key;
        match $crate::ast::go_file(__cx, $file) {''', '''    ($ast:expr, $file:expr, $key:expr, |$g:ident, $k:ident| $part:expr) => {{
        let key: usize = $key;
        match $crate::ast::go_file($ast, $file) {'''),
])
p = SRC + 'ast/file_version.rs'; s = open(p, encoding='utf8').read()
s, n = re.subn(r'go_file_ref!\(\s*(?=[a-z])', lambda m: 'go_file_ref!(__cx, ', s); print('go_file_ref', n)
open(p, 'w', encoding='utf8').write(s)
