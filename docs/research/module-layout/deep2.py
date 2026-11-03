#!/usr/bin/env python3
"""Bisect the deepest input per shape on two binaries. Only a signal or an
overflow message fails; a timeout passes but is recorded."""
import os, subprocess, sys, tempfile, json, time
from concurrent.futures import ThreadPoolExecutor
S='/tmp/arc006/deep'
BIN={'base':'/tmp/arc006/bin/base','cand':sys.argv[1]}
LIMIT=int(sys.argv[2]); JOBS=int(sys.argv[3]); OUT=sys.argv[4]; names=sys.argv[5:]
SHAPES={
 "fn_decl": lambda n: "function f(){"*n+"}"*n+"\n",
 "fn_expr": lambda n: "x = "+"function(){return "*n+"1"+";}"*n+";\n",
 "arrow_block": lambda n: "x = "+"()=>{return "*n+"1"+"}"*n+";\n",
 "fn_type": lambda n: "type T = "+"()=>"*n+"string;\n",
 "ctor_type": lambda n: "type T = "+"new()=>"*n+"string;\n",
 "method_sig": lambda n: "type T = "+"{m(x:"*n+"string"+"):void}"*n+";\n",
 "call_sig": lambda n: "type T = "+"{(x:"*n+"string"+"):void}"*n+";\n",
 "index_sig": lambda n: "type T = "+"{[k:string]:"*n+"string"+"}"*n+";\n",
 "tuple_types": lambda n: "type T = "+"["*n+"string"+"]"*n+";\n",
 "generic_args": lambda n: "type T = "+"A<"*n+"string"+">"*n+";\n",
 "class_expr": lambda n: "x = "+"class{m(){return "*n+"1"+"}}"*n+";\n",
 "class_decl": lambda n: "class A{m(){"*n+"}}"*n+"\n",
 "class_prop": lambda n: "x = "+"class{p="*n+"1"+"}"*n+";\n",
 "object_method": lambda n: "x = "+"{m(){return "*n+"1"+"}}"*n+";\n",
 "template": lambda n: "x = "+"`${"*n+"1"+"}`"*n+";\n",
 "new_expr": lambda n: "x = "+"new "*n+"a;\n",
 "keyof": lambda n: "type T = "+"keyof "*n+"string;\n",
 "indexed": lambda n: "type T = "+"A["*n+"string"+"]"*n+";\n",
 "mapped": lambda n: "type T = "+"{[K in string]:"*n+"string"+"}"*n+";\n",
 "while": lambda n: "while(a)"*n+";\n",
 "for": lambda n: "for(;;)"*n+";\n",
 "do": lambda n: "do "*n+";"+"while(a)"*n+"\n",
 "switch": lambda n: "switch(a){case 1:"*n+"}"*n+"\n",
 "try": lambda n: "try{"*n+"}catch{}"*n+"\n",
 "labeled": lambda n: "".join(["a:"]*n)+";\n",
 "union_parens": lambda n: "type T = "+"(string|"*n+"number"+")"*n+";\n",
 "assign": lambda n: "x = "+"a="*n+"1;\n",
 "spread": lambda n: "x = "+"[..."*n+"a"+"]"*n+";\n",
 "await": lambda n: "async function f(){x = "+"await "*n+"1}\n",
 "typeof_expr": lambda n: "x = "+"typeof "*n+"1;\n",
 "elem_access": lambda n: "x = "+"a["*n+"0"+"]"*n+";\n",
 "call_chain": lambda n: "x = a"+"()"*n+";\n",
 "array_destr": lambda n: "var "+"["*n+"a"+"]"*n+" = b;\n",
 "obj_destr": lambda n: "var "+"{a:"*n+"b"+"}"*n+" = c;\n",
 "dotted_ns": lambda n: "namespace a"+".b"*n+"{}\n",
 "jsdoc_type": lambda n: "/** @param {"+"{a:"*n+"b"+"}"*n+"} x */ function f(x){}\n",
 "type_infer": lambda n: "type T = "+"A extends infer B ? "*n+"1"+" : 2"*n+";\n",
 "typeof_type": lambda n: "type T = "+"(typeof a)["*n+"0"+"]"*n+";\n",
 "readonly_arr": lambda n: "type T = "+"readonly "*n+"string[];\n",
 "tmpl_type": lambda n: "type T = "+"`${"*n+"string"+"}`"*n+";\n",
 "enum_paren": lambda n: "enum E{a="+"("*n+"1"+")"*n+"}\n",
 "import_type": lambda n: "type T = "+"import('a').B<"*n+"string"+">"*n+";\n",
 "decorator": lambda n: "class C{"+"@d "*n+"m(){}}\n",
 "param_default": lambda n: "function f(a="+"function(a="*n+"1"+"){}"*n+"){}\n",
}
tmp=tempfile.mkdtemp(prefix='d2',dir=S)
def survives(tag,shape,n):
    f=os.path.join(tmp,f"{tag}-{shape}.ts")
    with open(f,'w') as o: o.write(SHAPES[shape](n))
    t0=time.time()
    try:
        p=subprocess.run([BIN[tag],'check',f],capture_output=True,timeout=LIMIT)
    except subprocess.TimeoutExpired:
        os.remove(f); return True,'T'
    os.remove(f)
    if p.returncode<0 or b'overflow' in p.stderr: return False,'F'
    return True,'P'
def bisect(tag,shape):
    lo,hi=16,64; last=''
    log=[]
    while hi<=6_000_000:
        ok,st=survives(tag,shape,hi); log.append((hi,st))
        if not ok: break
        lo,hi=hi,hi*4
    if hi>6_000_000: return tag,shape,lo,'cap',log
    while hi-lo>max(16,lo//200):
        mid=(lo+hi)//2
        ok,st=survives(tag,shape,mid); log.append((mid,st))
        if ok: lo=mid
        else: hi=mid
    return tag,shape,lo,'bisected',log
jobs=[(t,s) for s in (names or SHAPES) for t in BIN]
res={}
with ThreadPoolExecutor(JOBS) as ex, open(OUT,'a') as out:
    for tag,shape,lo,how,log in ex.map(lambda a:bisect(*a),jobs):
        tm=sum(1 for _,st in log if st=='T')
        out.write(f"{tag}\t{shape}\t{lo}\t{how}\ttimeouts={tm}\t{log[-3:]}\n"); out.flush()
os.rmdir(tmp) if not os.listdir(tmp) else None
