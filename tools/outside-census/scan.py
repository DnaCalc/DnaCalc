"""What each project in a folder of workbooks asks of objects outside Excel. No macro runs.

python3 scan.py DNACALC WORKBOOKS OUTPUT writes OUTPUT/projects.jsonl, which table.py counts."""
import subprocess,json,hashlib,os,sys,concurrent.futures as f
exe,root,here=sys.argv[1:4]
books=sorted(os.path.join(d,n) for d,_,ns in os.walk(root) for n in ns)
def go(p):
    try:
        r=subprocess.run([exe,'portability',p,'--host','all','--json'],capture_output=True,text=True,timeout=90)
        ps={x['host']:x['vba'] for x in json.loads(r.stdout)['profiles']}
        return p,{h:ps[h] for h in('linux','windows')},''
    except Exception as e: return p,None,repr(e)[:80]+(r.stderr+r.stdout)[:200] if 'r' in dir() else repr(e)[:80]
import time;seen={};stat=dict(books=0,unreadable=0,no_vba=0,incomplete=0,projects=0,projects_incomplete=0);bad=[]
with f.ThreadPoolExecutor(6) as ex, open(here+'/projects.jsonl','w') as out:
    for p,v,e in ex.map(go,books):
        stat['books']+=1
        if v is None: stat['unreadable']+=1;bad.append((os.path.basename(p),e));continue
        if v['linux'] is None: stat['no_vba']+=1;continue
        k=hashlib.sha256(json.dumps([[(x['module'],x['procedure']) for x in v['linux']['procedures']],hashlib.sha1(str(v['linux']['findings']).encode()).hexdigest(),v['linux']['findings'],v['linux']['references'],v['linux']['outside'],v['linux']['parse_errors']]).encode()).hexdigest()
        inc=not v['linux']['effects_complete'];stat['incomplete']+=inc
        if k in seen: continue
        seen[k]=1;stat['projects']+=1;stat['projects_incomplete']+=inc
        out.write(json.dumps(dict(key=k[:16],complete=not inc,book=os.path.basename(p),refused=[(e['detail'] or '')[:300] for x in v['linux']['procedures'] for e in x['must'] if e['feature']=='Procedure the compiler refuses'],parse=v['linux']['parse_errors'][:2],refs=v['linux']['references'],linux=v['linux']['outside'],windows=v['windows']['outside']))+'\n')
json.dump(dict(stat=stat,bad=bad[:40]),open(here+'/scan.json','w'),indent=1);print(stat);print(bad[:5])
