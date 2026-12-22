#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <cstring>
#include <cmath>
#include <vector>
#include <functional>
typedef long double ld; typedef int64_t i64;
static inline double fb(uint64_t u){double d;memcpy(&d,&u,8);return d;}
static inline uint64_t tb(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static inline double st(ld v){volatile double d=(double)v;return d;}
static inline double mul(double a,double b){volatile ld r=(ld)a*(ld)b;return st(r);}
static inline double add(double a,double b){volatile ld r=(ld)a+(ld)b;return st(r);}
static inline double dv(double a,double b){volatile ld r=(ld)a/(ld)b;return st(r);}
// committed table (master 90bfc6423)
static uint64_t N0[5]={0x3ff1df5e70c7956bULL,0x3fc201d8627a7d2cULL,0x3fa6f289d165b309ULL,0x3f5d93a5813e2e53ULL,0x3f2932767df32911ULL};
static uint64_t D0[6]={0x3fefada15778ece6ULL,0x3fdd191aca8d2499ULL,0x3fb79f85ba688040ULL,0x3f856de5da86ad9cULL,0x3f4609751b5c02adULL,0x3ef4f20a471197a0ULL};
static inline double hor(const uint64_t*c,int n,double t){double v=fb(c[n-1]);for(int i=n-2;i>=0;i--)v=add(mul(v,t),fb(c[i]));return v;}
static inline double erf_low(double x,const uint64_t*N,const uint64_t*D){double t=mul(x,x);return dv(mul(x,hor(N,5,t)),hor(D,6,t));}
// positive doubles u with st(st(t*u)+c) in [lo,hi]; monotone. returns false when empty.
static bool pre(double t,double c,double lo,double hi,double&a,double&b){
  auto f=[&](double u){return add(mul(t,u),c);};
  double g=(double)(((ld)lo-(ld)c)/(ld)t), h=(double)(((ld)hi-(ld)c)/(ld)t);
  ld w=((ld)fabs(hi)*0x1p-52L)/(ld)t*2;            // two last places of the target
  i64 L=(i64)tb((double)((ld)g-w)),R=(i64)tb((double)((ld)h+w));
  if((ld)g-w<=0) L=1;
  if(R<=L) return false;
  // smallest u with f(u)>=lo
  i64 p=L,q=R; if(f(fb(q))<lo) return false; while(p<q){i64 m=p+(q-p)/2; if(f(fb(m))>=lo) q=m; else p=m+1;} a=fb(p);
  p=L;q=R; if(f(fb(p))>hi) return false; while(p<q){i64 m=p+(q-p+1)/2; if(f(fb(m))<=hi) p=m; else q=m-1;} b=fb(p);
  return a<=b;
}
