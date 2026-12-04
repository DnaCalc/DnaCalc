// gen: find u = -p whose exact v_st + tail lies within D tail-ulps of an S midpoint.
// out: p_hex v_st_hex S_lo_hex(|.| smaller neighbour) delta(tail ulps, exact sum minus midpoint, magnitude) ours_tail_hex e_ours(ours - exact, ulps) k(log2 ulpS/ulpT)
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
#include <quadmath.h>
static uint64_t f2u(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
static uint64_t rs=88172645463325252ULL;
static uint64_t rnd(){rs^=rs<<13;rs^=rs>>7;rs^=rs<<17;return rs;}
int main(int argc,char**argv){
  double lo=atof(argv[1]),hi=atof(argv[2]); int want=atoi(argv[3]); double D=atof(argv[4]); int sign=argc>5?atoi(argv[5]):-1;
  if(argc>6) rs=strtoull(argv[6],0,10);
  int got=0;
  while(got<want){
    double p=lo+(hi-lo)*((rnd()>>11)*(1.0/9007199254740992.0));
    double u=sign*p;
    volatile double q=(double)(2.0L+(long double)u);
    long double ve=(long double)u/(long double)q;
    volatile double v=(double)ve;
    double av=fabs(v);
    // ours
    volatile double w=(double)((long double)v*(long double)v);
    double tail=0,pw=av;
    for(int j=1;j<200;j++){long double pe=(long double)pw*(long double)w; pw=(double)pe; volatile double nx=(double)((long double)tail+pe/(long double)(2.0*j+1.0)); if(nx==tail)break; tail=nx;}
    // exact
    __float128 V=av, W=V*V, P=V, T=0;
    for(int j=1;j<400;j++){P*=W; __float128 t=P/(2*j+1); T+=t; if(t<T*1e-36Q)break;}
    __float128 X=V+T;
    double s=(double)X; // nearest
    double sl=s, sh=s;
    if((__float128)s>X) sl=u2f(f2u(s)-1); else sh=u2f(f2u(s)+1);
    __float128 mid=((__float128)sl+(__float128)sh)/2;
    double ulpT=u2f(f2u(tail)+1)-tail;
    double delta=(double)((X-mid)/ulpT);
    if(fabs(delta)>D) continue;
    double eo=(double)(((__float128)tail-T)/ulpT);
    double ulpS=sh-sl;
    volatile double so=(double)((long double)av+(long double)tail);
    printf("%016llx %016llx %016llx %.4f %016llx %.4f %d %016llx\n",(unsigned long long)f2u(u),(unsigned long long)f2u(v),(unsigned long long)f2u(sl),delta,(unsigned long long)f2u(tail),eo,(int)lround(log2(ulpS/ulpT)),(unsigned long long)f2u(so));
    got++;
  }
}
