#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
// forward series with term1 offset j1 ulps
static double S(double u,int j1,double*t1out){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v);
  volatile double tail=0; L pw=v;
  for(int j=1;j<200;j++){L pe=pw*w; pw=ST(pe); L term=pe/(L)(2.0*j+1.0);
    volatile double nx=(double)((L)tail+term);
    if(j==1){ *t1out=nx; nx=u2f(f2u(nx)+j1);}
    if(nx==tail)break; tail=nx;}
  return (double)ST(v+(L)tail);
}
static double cand(double u,int c){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v; if(ve<0)ve=-ve;
  L we=v*v; L w=ST(we); L c3=ST(1.0/3.0); L three=3.0L;
  switch(c){
    case 0: return (double)ST(v*w/three);
    case 1: return (double)ST(ST(v*w)/three);
    case 2: return (double)ST(v*w*c3);
    case 3: return (double)ST(ST(v*w)*c3);
    case 4: return (double)ST(v*ST(w*c3));
    case 5: return (double)ST(v*(w*c3));
    case 6: return (double)ST(w*ST(v*c3));
    case 7: return (double)ST(w*(v*c3));
    case 8: return (double)ST(v*ST(w/three));
    case 9: return (double)ST(v*(w/three));
    case 10: return (double)ST(w*ST(v/three));
    case 11: return (double)ST(w*(v/three));
    case 12: return (double)ST(v*we/three);
    case 13: return (double)ST(v*we*c3);
    case 14: return (double)ST(ve*ST(ve*ve)/three);
    case 15: return (double)ST(ve*ve*ve/three);
    case 16: return (double)ST(ST(ST(v*v)*v)*c3);
    case 17: return (double)ST(c3*w*v);
    case 18: return (double)ST(ST(c3*w)*v);
    case 19: return (double)ST(ST(c3*v)*w);
    case 20: return (double)ST(c3*v*w);
    case 21: return (double)ST(ve*ST(ve*ve)*c3);
    case 22: return (double)ST(ve*ve*ve*c3);
  }
  return 0;
}
int main(int argc,char**argv){
  FILE*f=fopen(argv[1],"r"); static uint64_t U[100000],E[100000]; int n=0; unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){U[n]=a;E[n]=b;n++;}
  int hist[8]={0};
  for(int c=0;c<23;c++){
    int ok=0,inf=0,okinf=0;
    for(int i=0;i<n;i++){ double t1; int mask=0;
      for(int j1=-3;j1<=3;j1++) if(f2u(S(u2f(U[i]),j1,&t1))==E[i]) mask|=1<<(j1+3);
      if(c==0){ if(mask==0)hist[0]++; }
      long d=(long)(f2u(cand(u2f(U[i]),c))-f2u(t1));
      int good= d>=-3&&d<=3&&(mask>>(d+3)&1);
      ok+=good; if(mask!=0x7f){inf++; okinf+=good;}
    }
    printf("cand %d: %d/%d  informative %d/%d\n",c,ok,n,okinf,inf);
  }
  printf("rows with no j1 solution: %d\n",hist[0]);
}
