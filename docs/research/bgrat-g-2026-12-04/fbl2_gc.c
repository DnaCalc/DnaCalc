#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <quadmath.h>
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
typedef __float128 Q;
static Q serr(Q n){ return lgammaq(n+1) - (n+0.5Q)*logq(n) + n - 0.5Q*logq(2*M_PIq); }
static const Q U=9223372036854775808.0Q; /* 2^63 */
static void val(Q t){ double hi=(double)t; printf("%a %a ",hi,(double)(t-hi)); }
/* rounding residual of a binary64 store, in units of 2^-63, and of an x87 64-bit store */
static void res(Q t){ double d=(double)t; long double e=(long double)t; printf("%.4f %.4f ", (double)(((Q)d-t)*U), (double)(((Q)e-t)*U)); }
int main(){ unsigned long long A,B;
  while(scanf("%llx %llx",&A,&B)==2){ double a=u2f(A),b=u2f(B); double bm1=(b-0.5)-0.5; double n=a+b; double nu=a+0.5*bm1;
    Q h=(Q)b/a, h2=(Q)bm1/(2*(Q)a);
    Q rl=h-log1pq(h), l1=log1pq(h), l2=log1pq(h2);
    Q t1=-(Q)a*rl, t2=((Q)b-0.5Q)*l1, t3=(Q)b*l2, t4=serr(n)-serr(a);
    Q g=t1+t2-t3+t4;
    /* TOMS 708 pieces: algdiv(b, a) = ln(Gamma(a)/Gamma(a+b)) = (w - u) - v */
    Q w=serr(a)-serr(n), uT=((Q)a+(b-0.5Q))*l1, vT=(Q)b*(logq(a)-1), bl=(Q)b*logq(nu);
    Q ad=(w-uT)-vT, uu=ad+bl;   /* uu = -g */
    val(g);
    /* residuals (double, ext): order below */
    res(t1); res(t2); res(t3); res(t4); res(serr(a)); res(serr(n)); res(rl); res(l1); res(l2); res(h); res(h2);
    res(w); res(uT); res(vT); res(bl); res(ad); res(uu); res(logq(a)); res(logq(nu)); res(lgammaq(a)); res(lgammaq(n));
    printf("%.17g %.17g\n",(double)(g), (double)((uu+g)*U));
  }
}
