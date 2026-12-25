"""Runs Windows builds of the Excel-DNA samples in the Linux host. ASIS holds bin/<framework>/<sample>/ (dotnet build -o) and pkg/, the
unpacked ExcelDna.AddIn.Linux package; SAMPLES_TEST is the built test program exceldna_linux_samples."""
import json,os,shutil,subprocess,sys,concurrent.futures as cf
A=os.environ['ASIS']; HERE=os.path.dirname(os.path.abspath(__file__))
exe=os.environ['SAMPLES_TEST']
cases=json.load(open(HERE+'/../samples.json'))['samples']
def one(a):
    tfm,c=a; n=c.get('build') or c['sample']; src=f'{A}/bin/{tfm}/{n}'
    if not os.path.exists(f'{src}/{n}-AddIn.dna'): return tfm,c['sample'],'not built',''
    d=f'{A}/lin/{tfm}/{c["sample"]}'; shutil.rmtree(d,ignore_errors=True)
    shutil.copytree(src,d,ignore=shutil.ignore_patterns('*.xll','*64.dna','publish'))
    for f in os.listdir(A+'/pkg/tools'):
        if f.endswith('.dll'): shutil.copy(f'{A}/pkg/tools/{f}',d)
    x=f'{d}/{n}-AddIn.xll'; shutil.copy(A+'/pkg/runtimes/linux-x64/native/ExcelDna.Host.Linux.so',x)
    try: p=subprocess.run([exe,'--exact','sample','--ignored','--nocapture','--test-threads=1'],env={**os.environ,'SAMPLE_CASE':c['sample'],'SAMPLE_XLL':x},capture_output=True,text=True,timeout=70)
    except subprocess.TimeoutExpired: return tfm,c['sample'],'timeout',''
    t=p.stdout+p.stderr; open(f'{A}/lin/{tfm}/{c["sample"]}.log','w').write(t)
    if p.returncode==0 and '1 passed' in t: return tfm,c['sample'],'works',''
    L=t.splitlines(); i=next((i for i,l in enumerate(L) if 'panicked at' in l),None)
    return tfm,c['sample'],'fails',(L[i+1] if i is not None else L[-1])[:260]
W=[(t,c) for t in ('net472','net6.0-windows') for c in cases if c['steps'] and (len(sys.argv)<2 or c['sample'] in sys.argv[1:])]
os.makedirs(A+'/lin/net472',exist_ok=True); os.makedirs(A+'/lin/net6.0-windows',exist_ok=True)
with cf.ThreadPoolExecutor(4) as p:
    for r in p.map(one,W): print(*r,sep='\t',flush=True)
