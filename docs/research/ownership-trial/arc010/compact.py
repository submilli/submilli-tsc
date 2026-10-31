import difflib,sys
L=open('/tmp/arc010/erase.txt').read().split('\n')
def delta(a,b):
    sm=difflib.SequenceMatcher(None,a,b,autojunk=False)
    return ' '.join(f"«{a[i:j][:110]}»→«{b[k:l][:110]}»" for t,i,j,k,l in sm.get_opcodes() if t!='equal')
i=0
while i<len(L):
    l=L[i]
    if l.startswith('==') or l.startswith('total'): print(l); i+=1; continue
    t=l.strip()
    # gather block
    m=[];p=[]
    while i<len(L) and not L[i].startswith('==') and not L[i].startswith('total') and L[i].strip():
        s=L[i].strip()
        (m if s[0]=='-' else p).append(s[1:]); i+=1
    if not m and not p: i+=1; continue
    if len(m)==len(p):
        for a,b in zip(m,p): print('  ~',delta(a,b)[:300])
    else:
        for a in m: print('  -',a[:220])
        for b in p: print('  +',b[:220])
