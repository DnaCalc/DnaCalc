#include "emu.h"
#include <time.h>
#define MAXR 1000000
static double X[MAXR];static uint64_t E[MAXR];static int n;
static uint64_t s=88172645463325252ULL;static inline uint64_t rnd(){s^=s<<13;s^=s>>7;s^=s<<17;return s;}
static int score(const long*d){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+d[5+i]);int ok=0;for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];return ok;}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 s^=strtoull(v[2],0,10)*0x9E3779B97F4A7C15ULL;double secs=atof(v[3]);
 long d[11]={0};for(int i=0;i<11&&4+i<c;i++)d[i]=atol(v[4+i]);
 long sc[11]={0,0,1,32,1024,0,0,1,32,1024,32768};int idx[7]={2,3,4,7,8,9,10};
 int best=score(d);time_t t0=time(0);long it=0;
 while(difftime(time(0),t0)<secs){long e[11];memcpy(e,d,sizeof e);int k=1+rnd()%3;
  for(int j=0;j<k;j++){int i=idx[rnd()%7];long mag=1+rnd()%4;if(rnd()%4==0)mag*=4;e[i]+=((rnd()&1)?1:-1)*mag*((rnd()%3==0)?sc[i]:1);}
  int sc2=score(e);it++;if(sc2>=best){if(sc2>best){printf("it %ld score %d :",it,sc2);for(int i=0;i<11;i++)printf(" %ld",e[i]);printf("\n");fflush(stdout);}best=sc2;memcpy(d,e,sizeof d);}
 }
 printf("FINAL %d / %d :",best,n);for(int i=0;i<11;i++)printf(" %ld",d[i]);printf("\n");
}
