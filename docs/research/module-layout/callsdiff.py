import re,subprocess,sys,collections
def calls(binary,name):
    p=subprocess.Popen(['otool','-tV',binary],stdout=subprocess.PIPE,text=True,errors='replace')
    cur=None;c=collections.Counter();n=0
    for line in p.stdout:
        if line.endswith(':\n') and not line.startswith('0'):
            cur=line[:-2]; continue
        if cur and cur.endswith(str(len(name))+name):
            n+=1
            m=re.search(r'\bbl?\s+(_\S+)',line)
            if m:
                t=m.group(1)
                ids=re.findall(r'\d+([a-z_][a-z_0-9]+)',t)
                c[ids[-1] if ids else t[:40]]+=1
    return n,c
a=calls(sys.argv[1],sys.argv[3]);b=calls(sys.argv[2],sys.argv[3])
print(a[0],b[0])
print('base only',a[1]-b[1]);print('cand only',b[1]-a[1])
