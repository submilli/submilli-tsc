import json,sys,collections
def sites(path, code='E0061'):
    out=set()
    for l in open(path):
        try:m=json.loads(l)
        except: continue
        if m.get('reason')!='compiler-message':continue
        d=m['message']
        if d['level']!='error':continue
        c=(d.get('code') or {}).get('code')
        if code and c!=code: continue
        sp=[s for s in d['spans'] if s['is_primary']]
        if not sp: continue
        s=sp[0]
        while s.get('expansion'): s=s['expansion']['span']
        out.add((s['file_name'].split('/src/')[-1],s['line_start'],s['column_start']))
    return out
if __name__=='__main__':
    s=sites(sys.argv[1], sys.argv[2] if len(sys.argv)>2 else 'E0061')
    print(len(s))
    for f,n in collections.Counter(a for a,_,_ in s).most_common(int(sys.argv[3]) if len(sys.argv)>3 else 25): print(n,f)
