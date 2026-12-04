#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
// bits: b0 power stored, b1 (pw*c) stored, b2 term (v*..) stored before add; form: 0 = A (per-term v multiply, tail sum), 1 = B (tw sum then v*tw), 2 = B with st(v*tw) unstored add
static double S(double u,int form,int bits,int cdiv){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v);
  L pw=1.0L; volatile double acc=0;
  for(int j=1;j<200;j++){
    pw=pw*w; if(bits&1) pw=ST(pw);
    L c=ST(1.0/(2.0*j+1.0));
    L pc= cdiv? pw/(L)(2.0*j+1.0) : pw*c; if(bits&2) pc=ST(pc);
    L term= form==0? v*pc : pc; if(bits&4) term=ST(term);
    volatile double nx=(double)((L)acc+term);
    if(nx==acc)break; acc=nx;
  }
  if(form==0) return (double)ST(v+(L)acc);
  if(form==1) return (double)ST(v+ST(v*(L)acc));
  return (double)ST(v+v*(L)acc);
}
int dump(char*);
int main(int argc,char**argv){ if(argc>2) return dump(argv[1]);
  FILE*f=fopen(argv[1],"r"); static uint64_t U[100000],E[100000]; int n=0; unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){U[n]=a;E[n]=b;n++;}
  for(int form=0;form<3;form++) for(int bits=0;bits<8;bits++) for(int cdiv=0;cdiv<2;cdiv++){
      int ok=0,lo=0,hi=0;
      for(int i=0;i<n;i++){ uint64_t s=f2u(S(u2f(U[i]),form,bits,cdiv)); ok+= s==E[i]; lo+= s<E[i]; hi+= s>E[i];}
      printf("form %d bits %d cdiv %d: %d/%d  (below %d, above %d)\n",form,bits,cdiv,ok,n,lo,hi);
  }
}
int dump(char*fn){
  FILE*f=fopen(fn,"r"); unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){ uint64_t s=f2u(S(u2f(a),0,7,0)); if(s!=b) printf("miss u=%016llx (%.6f) model %016llx excel %016llx\n",a,u2f(a),(unsigned long long)s,b);}
  return 0;
}
