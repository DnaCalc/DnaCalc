#include "emu.h"
// emit x where candidate sets disagree, or probes around set B flip. args: seed count lo hi
static uint64_t s;static inline double rnd(){s^=s<<13;s^=s>>7;s^=s<<17;return (s>>11)*(1.0/9007199254740992.0);}
static void mk(const long*d,double*N,double*D){for(int i=0;i<5;i++)N[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+d[5+i]);}
int main(int c,char**v){s=strtoull(v[1],0,10);long n=atol(v[2]);double lo=atof(v[3]),hi=atof(v[4]);
 long A[11]={0,0,5,-2258,50010,0,0,1,-87,2055,262134},B[11]={0,0,5,-2264,50217,0,0,1,-91,4125,-641};
 double NA[5],DA[6],NB[5],DB[6];mk(A,NA,DA);mk(B,NB,DB);
 long pr[11]={0,0,1,4,60,0,0,1,4,60,900};
 for(long k=0;k<n;k++){double x=lo+(hi-lo)*rnd();uint64_t yb=tb(erf_low(x,NB,DB));int hit=tb(erf_low(x,NA,DA))!=yb?2:0;
  for(int i=0;i<11&&!hit;i++){if(!pr[i])continue;for(int sg=-1;sg<=1;sg+=2){long e[11];memcpy(e,B,sizeof e);e[i]+=sg*pr[i];double N[5],D[6];mk(e,N,D);if(tb(erf_low(x,N,D))!=yb){hit=1;break;}}}
  if(hit)printf("%016llx %d\n",(unsigned long long)tb(x),hit);}
}
