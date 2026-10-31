import sys
sys.path.insert(0, '/tmp/arc010/tools')
from lib3 import *
NODE_SKIP = {'is_nil','is_some','get','file_index','node_id','len'}
LIST = {'with_missing_marker','nodes','loc','pos','end','has_trailing_comma','stored_trailing_comma','list_ptr'}
MOD = {'nodes','pos','end','loc','modifier_flags'}
SYN = {'resolve_synthetic_id','with_node','with_node_mut','synthetic_ast_node','synthetic_kind','synthetic_list_of','with_synthetic_list','synthetic_list_len','synthetic_children','synthetic_list_nodes_and_loc','synthetic_list_node','synthetic_list_ptr','synthetic_child_id','is_print_node','replace_synthetic_ast_node','push_node_owner_list'}
fs = scan(); files = {}; n = collections.Counter()
for f in fs:
    rel = f['file']
    if not rel.startswith('src/') or f['test'] or f['tr'] or '__cx' in f['params']: continue
    want = False
    if f['imp'] == 'Node' and (rel == 'src/core.rs' or rel.startswith('src/ast/')) and f['name'] not in NODE_SKIP: want = True
    if f['imp'] == 'NodeList' and rel == 'src/ast/node.rs' and f['name'] in LIST: want = True
    if f['imp'] == 'ModifierList' and rel == 'src/ast/node.rs' and f['name'] in MOD: want = True
    if f['imp'] == '' and rel == 'src/ast/synthetic.rs' and f['name'] in SYN: want = True
    if want:
        fl = files.setdefault(rel, File(rel)); add_param(fl, f); n[f['imp'] or 'synthetic'] += 1
for fl in files.values(): fl.save()
print(n)
