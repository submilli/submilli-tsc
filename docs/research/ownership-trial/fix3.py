import json,os,re,subprocess,collections
ROOT='/tmp/arc001/probe'; SRC=ROOT+'/crates/ts_goport/src'
def check():
    p=subprocess.run(['cargo','check','--locked','-p','goport_core','--message-format=json'],cwd=ROOT,env={**os.environ,'CARGO_TARGET_DIR':'/tmp/arc001/probe-target'},capture_output=True,text=True)
    o=[]
    for l in p.stdout.splitlines():
        try:m=json.loads(l)
        except:continue
        if m.get('reason')=='compiler-message' and m['message']['level']=='error':o.append(m['message'])
    return o
for it in range(12):
    E=check()
    print(it,len(E),collections.Counter((e.get('code') or {}).get('code') for e in E).most_common(8),flush=True)
    if not E: break
    by=collections.defaultdict(list)
    for l in subprocess.run(['/tmp/arc001/cg-target/release/cg',SRC],capture_output=True,text=True).stdout.splitlines():
        f=json.loads(l);by[f['file']].append(f)
    todo=collections.defaultdict(dict)
    for e in E:
        c=(e.get('code') or {}).get('code')
        s=[x for x in e['spans'] if x['is_primary']]
        if not s: continue
        s=s[0]; rel=s['file_name'].split('/src/')[-1]
        if c in('E0502','E0503','E0505','E0506'):
            best=None
            for f in by[rel]:
                if f['start']<=s['line_start']<=f['end'] and (best is None or f['end']-f['start']<best['end']-best['start']):best=f
            if best: todo[rel][best['start']]=best
        elif c=='E0373':
            L=open(f'{SRC}/{rel}',encoding='utf8').read().split('\n')
            i=s['line_start']-1
            if '|' in L[i] and 'move |' not in L[i]:
                L[i]=L[i].replace('|','move |',1); open(f'{SRC}/{rel}','w',encoding='utf8').write('\n'.join(L))
    if not todo: 
        for e in E:
            s=[x for x in e['spans'] if x['is_primary']]
            print((e.get('code') or {}).get('code'),s[0]['file_name'].split('/src/')[-1] if s else '',s[0]['line_start'] if s else 0,e['message'][:100])
        break
    for rel,fs in todo.items():
        L=open(f'{SRC}/{rel}',encoding='utf8').read().split('\n')
        for st,f in sorted(fs.items(),reverse=True):
            a,b=f['start']-1,f['end']
            for i in range(a,b): L[i]=L[i].replace('self.__cx','__cx')
            # first line ending in `{` at/after the signature
            j=a
            while not L[j].rstrip().endswith('{'): j+=1
            L.insert(j+1,'        let __cx = self.__cx;')
        open(f'{SRC}/{rel}','w',encoding='utf8').write('\n'.join(L))
