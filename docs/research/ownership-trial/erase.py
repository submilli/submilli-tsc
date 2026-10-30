import re,os,sys,difflib
B='/tmp/arc001/basesrc/crates/ts_goport/src/'; P=sys.argv[1] if len(sys.argv)>1 else '/tmp/arc001/probe/crates/ts_goport/src/'
pat=[(r'__cx: crate::core::ProbeCx,\s*',''),(r',\s*__cx: crate::core::ProbeCx',''),(r'__cx: crate::core::ProbeCx',''),
     (r'\bself\.__cx,\s*',''),(r',\s*self\.__cx\b',''),(r'\(self\.__cx\)','()'),
     (r'(?<![.\w])__cx,\s*',''),(r',\s*__cx\b',''),(r'\(__cx\)','()'),
     (r'crate::core::ProbeCx,\s*',''),(r',\s*crate::core::ProbeCx\b',''),(r'\(crate::core::ProbeCx\)','()'),(r'crate::core::ProbeCx::default\(\),\s*',''),(r',\s*crate::core::ProbeCx::default\(\)',''),(r'\(crate::core::ProbeCx::default\(\)\)','()'),
     (r'\|__n\| ([A-Za-z_:0-9]+)\(__n\)',r'\1'),(r'\|__n\| ([A-Za-z_:0-9]+)\(__cx, __n\)',r'\1'),
     (r'pub __cx: crate::core::ProbeCx,\s*',''),(r'__cx: Default::default\(\),\s*','')]
def norm(s):
    for a,b in pat: s=re.sub(a,b,s)
    s=re.sub(r'\s+',' ',s); s=re.sub(r'\( ','(',s); s=re.sub(r',? \)',')',s); return s
n=0
for r,_,fs in os.walk(P):
    for x in fs:
        if not x.endswith('.rs'): continue
        p=os.path.join(r,x); rel=os.path.relpath(p,P); q=B+rel
        a=open(q,encoding='utf8').read(); b=open(p,encoding='utf8').read()
        if norm(a)==norm(b): continue
        A=re.split(r'(?<=[;{}])\s',norm(a)); C=re.split(r'(?<=[;{}])\s',norm(b))
        d=[l for l in difflib.unified_diff(A,C,lineterm='',n=0) if l[:2] not in('--','++','@@')]
        n+=len(d)
        print('==',rel,len(d))
        for l in d[:int(sys.argv[2]) if len(sys.argv)>2 else 6]: print('  ',l[:170])
print('total',n)
