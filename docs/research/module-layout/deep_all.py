#!/usr/bin/env python3
"""Bisect the deepest input per shape on two binaries. Only a signal or an
overflow message fails; a timeout passes but is recorded."""
import os, subprocess, sys, tempfile, json, time
from concurrent.futures import ThreadPoolExecutor
S='/tmp/arc006/deep'
BIN={'base':'/tmp/arc006/bin/base','cand':sys.argv[1]}
LIMIT=int(sys.argv[2]); JOBS=int(sys.argv[3]); OUT=sys.argv[4]; names=sys.argv[5:]
SHAPES={
 "parens": lambda n: "x = " + "(" * n + "1" + ")" * n + ";\n",
 "arrays": lambda n: "x = " + "[" * n + "]" * n + ";\n",
 "objects": lambda n: "x = " + "{a:" * n + "1" + "}" * n + ";\n",
 "calls": lambda n: "x = " + "f(" * n + ")" * n + ";\n",
 "arrows": lambda n: "x = " + "a=>" * n + "1;\n",
 "ternary": lambda n: "x = " + "a?b:" * n + "c;\n",
 "unary": lambda n: "x = " + "!" * n + "1;\n",
 "members": lambda n: "x = a" + ".b" * n + ";\n",
 "type_parens": lambda n: "type T = " + "(" * n + "string" + ")" * n + ";\n",
 "type_literals": lambda n: "type T = " + "{a:" * n + "string" + "}" * n + ";\n",
 "array_types": lambda n: "type T = string" + "[]" * n + ";\n",
 "conditional_types": lambda n: "type T = " + "string extends string ? " * n + "1" + " : 2" * n + ";\n",
 "namespaces": lambda n: "namespace a{" * n + "}" * n + "\n",
 "blocks": lambda n: "{" * n + "}" * n + "\n",
 "regex_groups": lambda n: "x = /" + "(" * n + ")" * n + "/;\n",
 "if_else": lambda n: "if(a){}else " * n + "{}\n",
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
 "obj_accessor": lambda n: "x = "+"{get a(){return "*n+"1"+"}}"*n+";\n",
 "class_accessor": lambda n: "x = "+"class{get a(){return "*n+"1"+"}}"*n+";\n",
 "var_in_fn": lambda n: "var a = function(){"*n+"}"*n+";\n",
 "var_obj_method": lambda n: "var x = {m(){"*n+"}}"*n+"\n",
 "var_obj_nested_fn": lambda n: "var x = {a: function(){return "*n+"1"+"}}"*n+"\n",
 "qualified_type": lambda n: "type T = a"+".b"*n+";\n",
 "regex_class_v": lambda n: "x = /"+"["*n+"]"*n+"/v;\n",
 "regex_lookahead": lambda n: "x = /"+"(?="*n+")"*n+"/;\n",
 "binary": lambda n: "x = 1"+"+1"*n+";\n",
 "comma": lambda n: "x = (1"+",1"*n+");\n",
 "type_args_call": lambda n: "x = "+"f<"*n+"string"+">"*n+"();\n",
 "class_extends": lambda n: "class A extends "+"(class extends "*n+"B"+"{})"*n+"{}\n",
 "iface_members": lambda n: "interface I{a:"+"{a:"*n+"string"+"}"*n+"}\n",
 "fn_type_params": lambda n: "type T = "+"(a:"*n+"string"+")=>void"*n+";\n",
 "constraint": lambda n: "type T<A extends "+"{a:"*n+"string"+"}"*n+"> = 1;\n",
 "opt_chain": lambda n: "x = a"+"?.b"*n+";\n",
 "non_null": lambda n: "x = a"+"!"*n+";\n",
 "as_chain": lambda n: "x = a"+" as b"*n+";\n",
 "yield": lambda n: "function* f(){x = "+"yield "*n+"1}\n",
 "void": lambda n: "x = "+"void "*n+"1;\n",
 "method_ret": lambda n: "type T = "+"{m():"*n+"string"+"}"*n+";\n",
 "getter_sig": lambda n: "type T = "+"{get a():"*n+"string"+"}"*n+";\n",
 "setter_sig": lambda n: "type T = "+"{set a(v:"*n+"string"+")}"*n+";\n",
 "ctor_sig": lambda n: "type T = "+"{new(a:"*n+"string"+"):void}"*n+";\n",
 "generic_method_sig": lambda n: "type T = "+"{m<T extends "*n+"string"+">():void}"*n+";\n",
 "generic_fn_type": lambda n: "type T = "+"<T extends "*n+"string"+">()=>void"*n+";\n",
 "jsdoc_fn": lambda n: "/** @type {"+"function("*n+")"*n+"} */ var x;\n",
 "jsdoc_generic": lambda n: "/** @type {"+"A<"*n+"b"+">"*n+"} */ var x;\n",
 "jsdoc_nullable": lambda n: "/** @type {"+"?"*n+"b} */ var x;\n",
 "jsdoc_arrow": lambda n: "/** @type {"+"()=>"*n+"b} */ var x;\n",
 "jsdoc_method": lambda n: "/** @param {"+"{m(x:"*n+"b"+"):void}"*n+"} x */ function f(x){}\n",
 "jsdoc_index": lambda n: "/** @param {"+"{[k:string]:"*n+"b"+"}"*n+"} x */ function f(x){}\n",
 "export_ns": lambda n: "namespace a{export namespace b{"*n+"}}"*n+"\n",
 "static_block": lambda n: "class A{static{"*n+"}}"*n+"\n",
 "for_of": lambda n: "for(x of y)"*n+";\n",
 "for_in": lambda n: "for(x in y)"*n+";\n",
 "if_only": lambda n: "if(a)"*n+";\n",
 "with": lambda n: "with(a)"*n+";\n",
 "obj_spread": lambda n: "x = "+"{..."*n+"a"+"}"*n+";\n",
 "computed": lambda n: "x = "+"{["*n+"a"+"]:1}"*n+";\n",
 "type_assert": lambda n: "x = "+"<T>"*n+"a;\n",
 "binding_default": lambda n: "var "+"{a="*n+"1"+"}"*n+" = c;\n",
 "param_destr": lambda n: "function f("+"{a:"*n+"b"+"}"*n+"){}\n",
 "arrow_param_destr": lambda n: "x = ("+"[a="*n+"1"+"]"*n+")=>1;\n",
 "computed_class": lambda n: "x = "+"class{["*n+"a"+"](){}}"*n+";\n",
 "computed_type": lambda n: "type T = "+"{[a]:"*n+"string"+"}"*n+";\n",
 "ctor_class": lambda n: "x = "+"class{constructor(){return "*n+"1"+"}}"*n+";\n",
 "getter_class_type": lambda n: "declare class A{a:"+"{get b():"*n+"string"+"}"*n+"}\n",
 "abstract_method": lambda n: "x = "+"class{m(a=1){return "*n+"1"+"}}"*n+";\n",
 "type_param_list": lambda n: "type T = "+"A<B<"*n+"string"+">>"*n+";\n",
 "opt_type": lambda n: "type T = "+"[a?:"*n+"string"+"]"*n+";\n",
 "fn_decl_params": lambda n: "function f(a:"+"(b:"*n+"string"+")=>void"*n+"){}\n",
 "overload_like": lambda n: "declare function f(a:"+"{m(b:"*n+"string"+"):void}"*n+"):void;\n",
 "decl_type_literal": lambda n: "var v:"+"{a:"*n+"string"+"}"*n+";\n",
 "prop_sig_opt": lambda n: "type T = "+"{a?:"*n+"string"+"}"*n+";\n",
 "readonly_prop": lambda n: "type T = "+"{readonly a:"*n+"string"+"}"*n+";\n",
 "readonly_index": lambda n: "type T = "+"{readonly [k:string]:"*n+"string"+"}"*n+";\n",
 "tmpl_nested": lambda n: "x = "+"`a${"*n+"1"+"}b`"*n+";\n",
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
