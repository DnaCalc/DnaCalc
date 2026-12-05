#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <math.h>
typedef long double ld;
static const uint64_t N0[5]={0x3ff1df5e70c7956bULL,0x3fc201d8627a7d2cULL,0x3fa6f289d165b304ULL,0x3f5d93a5813e372cULL,0x3f2932767df264b2ULL};
static const uint64_t D0[6]={0x3fefada15778ece6ULL,0x3fdd191aca8d2499ULL,0x3fb79f85ba68803eULL,0x3f856de5da86af13ULL,0x3f4609751b5b6488ULL,0x3ef4f20a473a5ab0ULL};
static inline double fb(uint64_t u){double d;memcpy(&d,&u,8);return d;}
static inline uint64_t tb(double d){uint64_t u;memcpy(&u,&d,8);return u;}
static inline double horner(const double*c,int n,double t){volatile double v=c[n-1];for(int i=n-2;i>=0;i--){volatile double m=(double)((ld)v*(ld)t);v=(double)((ld)m+(ld)c[i]);}return v;}
static inline double erf_low(double x,const double*N,const double*D){volatile double t=(double)((ld)x*(ld)x);double n=horner(N,5,t),d=horner(D,6,t);volatile double p=(double)((ld)x*(ld)n);return (double)((ld)p/(ld)d);}
