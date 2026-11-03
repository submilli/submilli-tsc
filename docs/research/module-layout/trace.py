import re,subprocess,sys,importlib.util,os
src=open('/tmp/arc006/tools/deep2.py').read()
shapes=src[src.index('SHAPES={'):src.index("tmp=tempfile")]
ns={}
exec(shapes,ns)
S=ns['SHAPES']
S2={'blocks':lambda n:"{"*n+"}"*n+"\n",'unary':lambda n:"x = "+"!"*n+"1;\n",'ternary':lambda n:"x = "+"a?b:"*n+"c;\n",'array_types':lambda n:"type T = string"+"[]"*n+";\n",'if_else':lambda n:"if(a){}else "*n+"{}\n"}
S.update(S2)
for spec in sys.argv[1:]:
    name,n=spec.split('=');n=int(n)
    f=f'/tmp/arc006/deep/tr-{name}.ts'
    open(f,'w').write(S[name](n))
    try:
        p=subprocess.run(['lldb','-b','-o','run','-o','bt 14','--','/tmp/arc006/bin/final5','check',f],capture_output=True,text=True,timeout=170)
        fr=re.findall(r'frame #\d+: \S+ \S+`(.*?)(?: \+ \d+)?$',p.stdout,re.M)
        names=[re.sub(r'<[^>]*>::','',x)[:40] for x in fr]
        print(name,n,'STOP' if 'EXC_BAD_ACCESS' in p.stdout else 'no-crash',names[:9],flush=True)
    except subprocess.TimeoutExpired:
        print(name,n,'timeout',flush=True)
    os.remove(f)
