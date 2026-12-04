#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <quadmath.h>
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef __float128 Q;
static void pr(Q g){ double hi=(double)g; double lo=(double)(g-hi); printf("%a %a ",hi,lo); }
// stirling error s(n) = lgamma(n+1) - (n+0.5)ln(n) + n - 0.5 ln(2pi)
static Q serr(Q n){ return lgammaq(n+1) - (n+0.5Q)*logq(n) + n - 0.5Q*logq(2*M_PIq); }
int main(){ unsigned long long A,B;
  while(scanf("%llx %llx",&A,&B)==2){ double a=u2f(A),b=u2f(B); double bm1=(b-0.5)-0.5;
    Q h=(Q)b/a, h2=(Q)bm1/(2*(Q)a); double n=a+b;
    Q t1=-(Q)a*(h-log1pq(h));           // -a*rlog1(h)
    Q t2=((Q)b-0.5Q)*log1pq(h);
    Q t3=(Q)b*log1pq(h2);
    Q t4=serr((Q)a+b)-serr(a);            // exact a+b
    Q t4n=serr(n)-serr(a);                // stored a+b
    pr(t1+t2-t3+t4); pr(t1); pr(t2); pr(t3); pr(t4); pr(t4n); printf("\n");
  }
}
