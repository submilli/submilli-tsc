import re,subprocess,sys,collections
MODS=set()
def frames(binary):
    p=subprocess.Popen(['otool','-tv',binary],stdout=subprocess.PIPE,text=True,errors='replace')
    out=collections.defaultdict(list)
    name=None;size=0;seen=0
    for line in p.stdout:
        if line.endswith(':\n') and not line.startswith('0'):
            if name is not None: out[name].append(size)
            name=line[:-2]; size=0; seen=0
            continue
        if name is None: continue
        seen+=1
        if seen>14: continue
        m=re.search(r'\b(?:stp|str)\s.*\[sp, #-(0x[0-9a-f]+|\d+)\]!',line)
        if m: size+=int(m.group(1),0); continue
        m=re.search(r'\bsub\s+sp, sp, #(0x[0-9a-f]+|\d+)(?:, lsl #(\d+))?',line)
        if m:
            v=int(m.group(1),0)
            if m.group(2): v<<=int(m.group(2))
            size+=v
    if name is not None: out[name].append(size)
    return out
def key(sym):
    s=sym.lstrip('_')
    ids=[]
    i=0
    while i<len(s):
        if s[i].isdigit():
            k=i
            while k<len(s) and s[k].isdigit(): k+=1
            n=int(s[i:k])
            if k<len(s) and s[k]=='_': k+=1
            word=s[k:k+n]
            if n>0 and len(word)==n and re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*',word):
                ids.append(word); i=k+n; continue
            i=k
        else:
            i+=1
    closure = s.startswith('RNC') 
    fn=[w for w in ids if re.fullmatch(r'[a-z_][a-z0-9_]*',w) and w not in MODS]
    typ=[w for w in ids if w[:1].isupper()]
    return (fn[-1] if fn else '')+('#c'+str(s.count('NC')) if closure else '')
a=frames(sys.argv[1]);b=frames(sys.argv[2])
fa=collections.defaultdict(list);fb=collections.defaultdict(list)
for s,v in a.items(): fa[key(s)]+=v
for s,v in b.items(): fb[key(s)]+=v
rows=[]
for k in set(fa)&set(fb):
    x=max(fa[k]);y=max(fb[k])
    if x!=y: rows.append((y-x,x,y,k))
rows.sort(reverse=True)
print('names',len(fa),len(fb),'common',len(set(fa)&set(fb)),'differ',len(rows),'grew',sum(1 for r in rows if r[0]>0),'shrank',sum(1 for r in rows if r[0]<0))
print('only base',len(set(fa)-set(fb)),'only cand',len(set(fb)-set(fa)))
print(' '.join(f'{r[3]}:{r[1]}>{r[2]}' for r in rows if r[0]>0 and len(r[3])>3))
print('SHRANK',' '.join(f'{r[3]}:{r[1]}>{r[2]}' for r in rows if r[0]<0 and len(r[3])>3))
if len(sys.argv)>3:
    for n in sys.argv[3:]:
        print(n, sorted(fa.get(n,[]))[-3:], sorted(fb.get(n,[]))[-3:])
