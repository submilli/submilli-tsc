import sys
sys.path.insert(0, '/tmp/arc010/tools')
from lib3 import *
NAMES = {'store_data_list_scoped','with_scoped_store_node','with_hot_store_node','is_hot_store_node','held_store_node','hot_list_of','scoped_store_list_of','pick_store_list','scoped_store_list_cold','active_store_header','active_store_kind','active_store_flags','try_with_go_file_slow','with_hot_go_file','with_version_store','with_shell_version','enter_file_synthetic_owner'}
fs = scan(); files = {}; n = 0; seen = set()
for f in fs:
    if f['file'] in ('src/ast/store.rs', 'src/ast/synthetic.rs') and not f['imp'] and not f['test'] and f['name'] in NAMES and '__cx' not in f['params']:
        add_param(files.setdefault(f['file'], File(f['file'])), f); n += 1; seen.add(f['name'])
for fl in files.values(): fl.save()
print(n, NAMES - seen)
