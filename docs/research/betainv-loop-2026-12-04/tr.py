import struct,subprocess,os,sys
def hx(x): return "%016x"%struct.unpack("<Q",struct.pack("<d",x))[0]
b=2.2250738585072014e-308
def trace(a,r,n,h="2",show=40,bb=b):
    p=bb*r*3.0**n
    open("/tmp/fbl2/t_in.txt","w").write("BETAINV %s %s %s\n"%(hx(p),hx(a),hx(bb)))
    e=dict(os.environ,SCRATCH_IN="/tmp/fbl2/t_in.txt",SCRATCH_OUT="/tmp/fbl2/t_out.txt",FBL_H=h,FBL_TRACE="1")
    r_=subprocess.run(["/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"],env=e,capture_output=True,text=True)
    L=r_.stderr.strip().split("\n")
    print("==",a,r,n,"p=%g"%p,"->",open("/tmp/fbl2/t_out.txt").read().strip()[:30], "lines",len(L))
    for l in L[:show]: print("  ",l[:200])
if __name__=="__main__":
    for arg in sys.argv[1:]:
        a,r,n=arg.split(","); trace(float(a),float(r),int(n))
