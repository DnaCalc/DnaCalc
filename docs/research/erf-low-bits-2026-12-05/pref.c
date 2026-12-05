#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
// usage: pref data which(2=N2,7=D2..) lo hi step nb tmax  base11...
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 int which=atoi(v[2]);long lo=atol(v[3]),hi=atol(v[4]),step=atol(v[5]);int nb=atoi(v[6]);double tmax=atof(v[7]);long base[11]={0};for(int i=0;i<11&&8+i<c;i++)base[i]=atol(v[8+i]);
 for(int bi=0;bi<nb;bi++){double t0=tmax*bi/nb,t1=tmax*(bi+1)/nb;int cnt=0;long bestd=0;int bests=-1;
  printf("t[%.4f,%.4f):",t0,t1);
  for(long dl=lo;dl<=hi;dl+=step){long d[11];memcpy(d,base,sizeof d);d[which]+=dl;double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+d[5+i]);int ok=0;cnt=0;
   for(int k=0;k<n;k++){double t=X[k]*X[k];if(t<t0||t>=t1)continue;cnt++;ok+=tb(erf_low(X[k],N,D))==E[k];}
   if(ok>bests){bests=ok;bestd=dl;}}
  printf(" rows %5d best delta %+ld score %d\n",cnt,bestd,bests);}
}
