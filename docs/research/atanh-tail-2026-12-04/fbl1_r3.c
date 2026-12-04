#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
#define NV 24
static double S(double u,int m){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v);
  L t=ST(v*ST(w*ST(1.0L/3.0L))); volatile double acc=(double)t; L pc=ST(w*ST(1.0L/3.0L));
  for(int j=2;j<200;j++){
    L a=2.0*j-1.0,b=2.0*j+1.0; L r=ST(a/b), cb=ST(1.0L/b), ca=ST(1.0L/a);
    switch(m){
      case 0: t=ST(t*ST(w*r));break;
      case 1: t=ST(ST(t*w)*r);break;
      case 2: t=ST(t*w*r);break;
      case 3: t=ST(ST(t*w)*a/b);break;
      case 4: t=ST(ST(ST(t*w)*a)/b);break;
      case 5: t=ST(t*w*a/b);break;
      case 6: t=ST(t*(w*a/b));break;
      case 7: t=ST(t*ST(w*a/b));break;
      case 8: t=ST(t*ST(ST(w*a)/b));break;
      case 9: t=ST(t*ST(w*ST(a*cb)));break;
      case 10: t=ST(ST(t*w)*a*cb);break;
      case 11: t=ST(ST(ST(t*w)*a)*cb);break;
      case 12: t=ST(ST(t*a/b)*w);break;
      case 13: t=ST(ST(t*r)*w);break;
      case 14: t=ST(t*a*w/b);break;
      case 15: t=ST(ST(t*a)*w/b);break;
      case 16: t=ST(ST(ST(t*a)*w)/b);break;
      case 17: t=ST(t*ST(a*w)/b);break;
      case 18: t=ST(t*ST(ST(a*w)*cb));break;
      case 19: t=ST(t*ST(w*ST(cb/ca)));break;   // ratio of stored reciprocals
      case 20: pc=ST(pc*ST(w*r)); t=ST(v*pc);break;
      case 21: pc=ST(ST(pc*w)*r); t=ST(v*pc);break;
      case 22: pc=ST(pc*w*a/b); t=ST(v*pc);break;
      case 23: pc=ST(ST(pc*w)*a/b); t=ST(v*pc);break;
    }
    volatile double nx=(double)((L)acc+t);
    if(nx==acc)break; acc=nx;
  }
  return (double)ST(v+(L)acc);
}
int main(int argc,char**argv){
  FILE*f=fopen(argv[1],"r"); static uint64_t U[100000],E[100000]; int n=0; unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){U[n]=a;E[n]=b;n++;}
  for(int m=0;m<NV;m++){
      int ok=0,lo=0,hi=0;
      for(int i=0;i<n;i++){ uint64_t s=f2u(S(u2f(U[i]),m)); ok+= s==E[i]; lo+= s<E[i]; hi+= s>E[i];}
      printf("m %d: %d/%d  (below %d, above %d)\n",m,ok,n,lo,hi);
  }
}
