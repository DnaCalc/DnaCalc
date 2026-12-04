#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef long double L;
#define ST(x) ({volatile double _t=(double)(x); (L)_t;})
#define NV 25
static double S(double u,int m){
  L q=ST(2.0L+(L)u); L ve=(L)u/q; L v=ST(ve); if(v<0)v=-v;
  L w=ST(v*v);
  if(m==24){ L pw=1.0L; volatile double acc=0; for(int j=1;j<200;j++){ pw=ST(pw*w); L c=ST(1.0/(2.0*j+1.0)); L pc=ST(pw*c); L term=ST(v*pc); volatile double nx=(double)((L)acc+term); if(nx==acc)break; acc=nx;} return (double)ST(v+(L)acc);} 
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

static uint64_t rs=88172645463325252ULL;
static uint64_t rnd(){rs^=rs<<13;rs^=rs>>7;rs^=rs<<17;return rs;}
int main(int argc,char**argv){
  double lo=atof(argv[1]),hi=atof(argv[2]); int want=atoi(argv[3]); rs=strtoull(argv[4],0,10); int got=0;
  while(got<want){
    double p=lo+(hi-lo)*((rnd()>>11)*(1.0/9007199254740992.0)); double u=(argc>5?atof(argv[5]):-1.0)*p;
    uint64_t s[NV]; int diff=0;
    for(int m=0;m<NV;m++){ s[m]=f2u(S(u,m)); if(m<24 && s[m]!=s[0]) diff=1; }
    if(!diff) continue;
    printf("%016llx",(unsigned long long)f2u(u)); for(int m=0;m<NV;m++) printf(" %016llx",(unsigned long long)s[m]); printf("\n"); got++;
  }
}
