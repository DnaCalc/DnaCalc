#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
// hs: 0 = Horner all ext, final store; 1 = each step stored (mul and add); 2 = add stored only
// pm: product form
static double S(double u,int N,int hs,int pm){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L we=v*v; L w=ST(we);
  L h=ST(1.0/(2.0*N+1.0));
  for(int j=N-1;j>=1;j--){
    L c=ST(1.0/(2.0*j+1.0));
    if(hs==0) h=h*w+c; else if(hs==1) h=ST(ST(h*w)+c); else h=ST(h*w+c);
  }
  h=ST(h);
  L t;
  switch(pm){
    case 0: t=ST(ST(v*w)*h); break;
    case 1: t=ST(v*ST(w*h)); break;
    case 2: t=ST(v*w*h); break;
    case 3: t=ST(v*(w*h)); break;
    case 4: t=v*w*h; break;          // unstored tail
    case 5: t=ST(v*w)*h; break;
    case 6: t=v*ST(w*h); break;
    case 7: return (double)ST(v*ST(1.0L+ST(w*h)));
    case 8: return (double)ST(v+ST(v*ST(w*h)));
    case 9: t=ST(ST(v*h)*w); break;
    case 10: t=ST(ST(ve*we)*h); break;
  }
  return (double)ST(v+t);
}
int main(int argc,char**argv){
  FILE*f=fopen(argv[1],"r"); static uint64_t U[100000],E[100000]; int n=0; unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){U[n]=a;E[n]=b;n++;}
  for(int N=14;N<=30;N+=16) for(int hs=0;hs<3;hs++) for(int pm=0;pm<11;pm++){
      int ok=0,lo=0,hi=0;
      for(int i=0;i<n;i++){ uint64_t s=f2u(S(u2f(U[i]),N,hs,pm)); ok+= s==E[i]; lo+= s<E[i]; hi+= s>E[i];}
      printf("N %d hs %d pm %d: %d/%d  (below %d, above %d)\n",N,hs,pm,ok,n,lo,hi);
  }
}
