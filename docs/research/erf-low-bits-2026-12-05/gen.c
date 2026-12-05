#include "emu.h"
// emit x (hex) for which some probe perturbation changes erf_low; args: seed count lo hi
static uint64_t s;static inline double rnd(){s^=s<<13;s^=s>>7;s^=s<<17;return (s>>11)*(1.0/9007199254740992.0);}
int main(int c,char**v){s=strtoull(v[1],0,10);long n=atol(v[2]);double lo=atof(v[3]),hi=atof(v[4]);
 double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]);
 int pn[5]={0,0,6,48,400},pd[6]={0,0,6,48,400,3000};
 for(long k=0;k<n;k++){double x=lo+(hi-lo)*rnd();uint64_t y=tb(erf_low(x,N,D));int hit=0;
  for(int i=2;i<5&&!hit;i++)for(int sg=-1;sg<=1;sg+=2){double M[5];memcpy(M,N,sizeof M);M[i]=fb(N0[i]+sg*pn[i]);if(tb(erf_low(x,M,D))!=y){hit=1;break;}}
  for(int i=2;i<6&&!hit;i++)for(int sg=-1;sg<=1;sg+=2){double M[6];memcpy(M,D,sizeof M);M[i]=fb(D0[i]+sg*pd[i]);if(tb(erf_low(x,N,M))!=y){hit=1;break;}}
  if(hit)printf("%016llx\n",(unsigned long long)tb(x));}
}
