#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
static int score(const long*dn,const long*dd){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+dn[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+dd[i]);int ok=0;for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];return ok;}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 long d[11]={0};for(int i=0;i<11&&i+3<c+0;i++)d[i]=0;
 // optional start: args 2.. = 11 deltas (N0..N4,D0..D5)
 for(int i=0;i<11&&2+i<c;i++)d[i]=atol(v[2+i]);
 int best=score(d,d+5);printf("rows %d start %d\n",n,best);
 long span[11]={0,0,24,256,4096,0,0,24,256,4096,40000};
 int improved=1;while(improved){improved=0;
  for(int i=0;i<11;i++){if(!span[i])continue;long keep=d[i],bi=keep;int bs=best;
   long step=span[i]>=4096?span[i]/256:(span[i]>=256?4:1);
   for(long t=keep-span[i];t<=keep+span[i];t+=step){d[i]=t;int s=score(d,d+5);if(s>bs){bs=s;bi=t;}}
   // refine around best with step 1
   if(step>1){long c0=bi;for(long t=c0-step;t<=c0+step;t++){d[i]=t;int s=score(d,d+5);if(s>bs){bs=s;bi=t;}}}
   d[i]=bi;if(bs>best){best=bs;improved=1;printf("coef %d -> %ld score %d\n",i,bi,best);fflush(stdout);} }
 }
 printf("final:");for(int i=0;i<11;i++)printf(" %ld",d[i]);printf("  score %d / %d\n",best,n);
}
