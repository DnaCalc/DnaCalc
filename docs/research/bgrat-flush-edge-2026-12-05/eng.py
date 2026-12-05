import subprocess, os
REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
W="/home/ubuntu/codex-runs/fbl4/w"
def engine(func, rows, extra=None):
    open(W+"/in.txt","w").write("".join(func+" "+" ".join(r)+"\n" for r in rows))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt")
    if extra: env.update(extra)
    subprocess.run([os.environ.get("PROBE",REPO+"/target/debug/examples/fbl1_probe")],env=env,check=True)
    return open(W+"/out.txt").read().split()
