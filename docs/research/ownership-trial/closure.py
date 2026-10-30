import json,sys,collections,re
sys.path.insert(0,'/tmp/arc001/tools')
from sites import sites
fns=[json.loads(l) for l in open('/tmp/arc001/cg.jsonl')]
fns=[f for f in fns if not f['test'] and not f['file'].startswith('bin/')]
byfile=collections.defaultdict(list)
for i,f in enumerate(fns): byfile[f['file']].append(i)
def inner(file,line):
    best=None
    for i in byfile.get(file,[]):
        f=fns[i]
        if f['start']<=line<=f['end'] and (best is None or fns[best]['end']-fns[best]['start']>f['end']-f['start']): best=i
    return best
paths=sys.argv[1:] or ['/tmp/arc001/probe1.json']
s=set()
for p in paths: s|=sites(p)
direct=collections.Counter()
missing=0
for file,line,col in s:
    i=inner(file,line)
    if i is None: missing+=1
    else: direct[i]+=1
print('sites',len(s),'outside fn(tests/statics)',missing,'direct fns',len(direct))
# name indexes
meth=collections.defaultdict(list); free=collections.defaultdict(list)
for i,f in enumerate(fns):
    (meth if f['self'] else free)[f['name']].append(i)
callers=collections.defaultdict(set)
callsites=collections.Counter()
for i,f in enumerate(fns):
    for kind,name,line in f['calls']:
        last=name.split('::')[-1]
        tg=meth[last] if kind=='m' else free[last]+ (meth[last] if '::' in name else [])
        for t in tg: callers[t].add(i)
        for t in tg: callsites[(i,t)]+=1
HOLD=re.compile(r'^(Checker|Binder|Parser|Printer|NodeBuilder.*|.*Relater.*|.*Resolver.*|.*Context|.*Host|.*Scanner|.*Writer|.*State|.*Program.*)\b')
need=set(direct)
work=list(need)
# stop propagation at methods of context-holding types: they get ctx via self
def holder(i): 
    f=fns[i]
    return f['self'] and f['imp'].split(' for ')[-1].split('<')[0].strip() in HOLDERS
HOLDERS=set(sys.argv[0:0])
import os
HOLDERS=set(os.environ.get('HOLDERS','Checker Binder Printer NodeBuilder NodeBuilderImpl Parser').split())
while work:
    i=work.pop()
    if holder(i): continue
    for c in callers[i]:
        if c not in need:
            need.add(c); work.append(c)
sig=[i for i in need if not holder(i)]
print('need',len(need),'holders',len([i for i in need if holder(i)]),'signature edits',len(sig))
print('sig by imp:',collections.Counter(fns[i]['imp'].split(' for ')[-1].split('<')[0].strip() or '(free)' for i in sig).most_common(25))
print('sig by dir:',collections.Counter(fns[i]['file'].split('/')[0] for i in sig).most_common())
print('trait-impl fns:',[(fns[i]['imp'],fns[i]['name']) for i in sig if ' for ' in fns[i]['imp']][:40])
sigset=set(sig)
cs=sum(v for (a,t),v in callsites.items() if t in sigset)
print('calls of sig-edited fns (name-resolved, upper bound):',cs)
json.dump(sorted(sig),open('/tmp/arc001/sig.json','w'))
print('direct by imp:',collections.Counter(fns[i]['imp'].split(' for ')[-1].split('<')[0].strip() or '(free)' for i in direct).most_common(40))
print('direct sites by imp:',sorted(((sum(v for i,v in direct.items() if fns[i]['imp'].split(' for ')[-1].split('<')[0].strip()==k),k) for k in {fns[i]['imp'].split(' for ')[-1].split('<')[0].strip() for i in direct}),reverse=True)[:25])
