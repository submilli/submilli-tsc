import re,subprocess,sys
binary,name,n=sys.argv[1],sys.argv[2],int(sys.argv[3])
p=subprocess.Popen(['otool','-tV',binary],stdout=subprocess.PIPE,text=True,errors='replace')
cur=None;k=0
for line in p.stdout:
    if line.endswith(':\n') and not line.startswith('0'):
        cur=line[:-2]; continue
    if cur and cur.endswith(str(len(name))+name):
        k+=1
        if k<=n: print(line.split('\t',1)[1].rstrip()[:70])
