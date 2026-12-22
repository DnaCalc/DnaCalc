"""Tables of what the distinct corpus projects ask of outside objects (projects.jsonl of scan.py)."""
import json,collections,re,sys
P=[json.loads(l) for l in open(sys.argv[1] if len(sys.argv)>1 else 'projects.jsonl')]
C=[p for p in P if p['complete']]
print(len(P),'distinct,',len(C),'complete,',sum(bool(p['refused']) for p in P),'with refused procedures')
own=lambda o:o['class'] or o['request']!='call'
for h in('linux','windows'):
    asks=[p for p in C if any(own(o) for o in p[h])]
    ok=[p for p in asks if all(o['support']!='reject' for o in p[h] if own(o))]
    late=[p for p in C if any(not own(o) for o in p[h])]
    print(h,'asks an outside class',len(asks),'all supported',len(ok),'| with late calls of an unknown object',len(late))
    for what,key in(('create/get',lambda o:o['request'] in('create','get','application_object')),('call',lambda o:o['request']=='call' and o['class'])):
        by=collections.defaultdict(lambda:[set(),0,0,set()])
        for i,p in enumerate(C):
            for o in p[h]:
                if key(o):
                    k=(o['class'],o['member'] or '','early' if o['early'] else 'late',o['kind'] or '',' '.join(o['arguments'] or []),o['route'] or '-',o['support'] or 'yes',o['error'])
                    b=by[k];b[0].add(i);b[1]+=len(o['sites']);b[2]+=sum(bool(s['handles_errors']) for s in o['sites'])
        print(' ==',what,len(by))
        for k,b in sorted(by.items(),key=lambda x:(-len(x[1][0]),str(x[0]))): print('  ',len(b[0]),b[1],b[2],*k,sep=' | ')
r=collections.defaultdict(set)
for i,p in enumerate(P):
    for t in p['refused']+['parse: '+str(x)[:200] for x in p['parse']]:
        m=re.search(r'\]: ([^\n]*)',t);h=re.search('help: (.*)',t);r[(m[1] if m else t)[:110]].add(p['book'][:8])
for k,v in sorted(r.items(),key=lambda x:-len(x[1])): print(len(v),k,sorted(v)[:6])
