import sys,os,re,difflib
sys.path.insert(0,'/tmp/arc006/tools')
from rsitems import *
SPLIT=re.compile(r"impl<'a> (Checker|Binder|Parser|Printer|Scanner|NodeFactory)<'a>$")
def find(path,kind,name):
    src=open(path).read()
    h=split_header(src)
    items,_=parse_items(src,h)
    for it in items:
        if it.kind=='impl' and it.body_open>=0 and SPLIT.match(it.name):
            kids,_t=parse_items(src,it.body_open,it.body_close)
            for k in kids:
                if k.kind==kind and k.name==name: return src[k.start:k.end]
        elif it.kind==kind and it.name==name: return src[it.start:it.end]
B='/tmp/arc006/base-norm/crates/ts_goport/src/'
C='/Users/somdoron/git/ts-rust/crates/submilli-tsc/src/'
P=[('checker/checker_p16.rs','checker/symbols/tables.rs','fn','maps_clone_symbol_table'),
('checker/inference_p1.rs','checker/inference/state.rs','fn','is_deeply_nested_inference_top'),
('checker/checker_p17.rs','checker/symbols/external_modules.rs','fn','resolve_external_module'),
('checker/checker_p04.rs','checker/declarations/functions.rs','fn','check_function_or_constructor_symbol_worker'),
('checker/grammarchecks_p1.rs','checker/grammar/expressions.rs','fn','check_grammar_arrow_function'),
('ast/store.rs','ast/store.rs','fn','publish_file_stores'),
('ast/node.rs','ast/node.rs','fn','source_file_diagnostics'),
('ast/utilities_p3.rs','ast/utilities/positions.rs','impl','impl NodeAtPositionCursor')]
for a,b,k,n in P:
    x=find(B+a,k,n);y=find(C+b,k,n)
    print('==',n)
    for l in list(difflib.unified_diff(x.split('\n'),y.split('\n'),lineterm='',n=0))[2:12]: print(l[:140])
