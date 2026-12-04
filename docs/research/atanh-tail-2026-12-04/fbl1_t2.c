#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
static double S(double u,int k2,double*t2out){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v);
  L pw=1.0L; volatile double acc=0;
  for(int j=1;j<200;j++){
    pw=ST(pw*w); L c=ST(1.0/(2.0*j+1.0)); L pc=ST(pw*c); L term=ST(v*pc);
    if(j==2){ *t2out=(double)term; term=(L)u2f(f2u((double)term)+k2);}
    volatile double nx=(double)((L)acc+term);
    if(nx==acc)break; acc=nx;
  }
  return (double)ST(v+(L)acc);
}
#define NC 30
static double cand(double u,int c){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v); L c1=ST(1.0/3.0), c2=ST(1.0/5.0); L pw2=ST(w*w); L pc1=ST(w*c1); L t1=ST(v*pc1); L r=ST(3.0/5.0); L vw=ST(v*w);
  switch(c){
    case 0: return (double)ST(v*ST(pw2*c2));
    case 1: return (double)ST(v*ST(w*ST(w*c2)));
    case 2: return (double)ST(vw*ST(w*c2));
    case 3: return (double)ST(t1*ST(w*r));
    case 4: return (double)ST(ST(t1*w)*r);
    case 5: return (double)ST(v*ST(ST(pc1*w)*r));
    case 6: return (double)ST(v*ST(pc1*ST(w*r)));
    case 7: return (double)ST(ST(v*pw2)*c2);
    case 8: return (double)ST(v*ST(w*w*c2));
    case 9: return (double)ST(v*(pw2*c2));
    case 10: return (double)ST(v*ST(pw2/5.0L));
    case 11: return (double)ST(v*ST(ST(pc1*w)*3.0L/5.0L));
    case 12: return (double)ST(v*ST(ST(pc1*w*3.0L)/5.0L));
    case 13: return (double)ST(v*ST(ST(ST(pc1*3.0L)*w)/5.0L));
    case 14: return (double)ST(ST(t1*w)*3.0L/5.0L);
    case 15: return (double)ST(ST(ST(t1*w)*3.0L)/5.0L);
    case 16: return (double)ST(v*ST(w*ST(pw2*c2)/w));
    case 17: return (double)ST(v*ST(ST(w*c2)*w));
    case 18: return (double)ST(ST(v*ST(w*c2))*w);
    case 19: return (double)ST(w*ST(v*ST(w*c2)));
    case 20: return (double)ST(w*ST(vw*c2));
    case 21: return (double)ST(vw*w*c2);
    case 22: return (double)ST(ST(vw*w)*c2);
    case 23: return (double)ST(v*ST(w*w)*c2);
    case 24: return (double)ST(v*ST(ST(w*w)*c2));
    case 25: return (double)ST(ST(t1*w)*ST(c2/c1));
    case 26: return (double)ST(t1*w*3.0L/5.0L);
    case 27: return (double)ST(ST(t1*ST(w*3.0L))/5.0L);
    case 28: return (double)ST(v*ST(ST(pc1*w)*ST(c2/c1)));
    case 29: return (double)ST(v*ST(ST(pc1*w)*ST(c2*3.0L)));
  }
  return 0;
}
int main(int argc,char**argv){
  FILE*f=fopen(argv[1],"r"); static uint64_t U[100000],E[100000]; int n=0; unsigned long long a,b;
  while(fscanf(f,"%llx %llx",&a,&b)==2){U[n]=a;E[n]=b;n++;}
  static int mask[100000]; static double T2[100000]; int inf=0;
  for(int i=0;i<n;i++){ mask[i]=0; for(int k=-8;k<=8;k++) if(f2u(S(u2f(U[i]),k,&T2[i]))==E[i]) mask[i]|=1<<(k+8); if(mask[i]!=0x1ffff)inf++; }
  for(int c=0;c<NC;c++){
    int ok=0,okinf=0;
    for(int i=0;i<n;i++){ long d=(long)(f2u(cand(u2f(U[i]),c))-f2u(T2[i])); int good= d>=-8&&d<=8&&(mask[i]>>(d+8)&1); ok+=good; if(mask[i]!=0x1ffff) okinf+=good; }
    printf("cand %d: %d/%d informative %d/%d\n",c,ok,n,okinf,inf);
  }
}
