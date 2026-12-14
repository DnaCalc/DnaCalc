// Coordinated move in D2..D5: v2's exact value changes by e(t) = s*ulp(D2)*prod(1 - t/r_i) (roots in t).
#include "emu.h"
#include <omp.h>
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
static inline double st(ld v){volatile double d=(double)v;return d;}
static int score(const long*d){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+d[5+i]);
 int ok=0;
 #pragma omp parallel for reduction(+:ok) schedule(static)
 for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];
 return ok;}
static double ulpof(double v){return nextafter(v,INFINITY)-v;}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 omp_set_num_threads(10);
 long base[11]={0,0,5,-2264,50234,0,0,1,-103,5167,-33338};
 int b0=score(base);printf("base %d\n",b0);fflush(stdout);
 double u2=ulpof(fb(D0[2]+base[7])),u3=ulpof(fb(D0[3]+base[8])),u4=ulpof(fb(D0[4]+base[9])),u5=ulpof(fb(D0[5]+base[10]));
 int best=b0;double br[4]={0};
 for(int s=-1;s<=1;s+=2)for(double scale=0.5;scale<=2.01;scale+=0.5)
 for(double ra=0.025;ra<=0.07;ra+=0.0025)for(double rb=0.10;rb<=0.24;rb+=0.01)for(double rc=0.17;rc<=0.62;rc+=0.03){
  if(rb<=ra||rc<=rb)continue;
  double e0=s*scale*u2; // e(t)=e0*(1-t/ra)(1-t/rb)(1-t/rc) = e0*(1 + c1 t + c2 t^2 + c3 t^3)
  double c1=-(1/ra+1/rb+1/rc),c2=1/(ra*rb)+1/(ra*rc)+1/(rb*rc),c3=-1/(ra*rb*rc);
  long d[11];memcpy(d,base,sizeof d);
  d[7]+=lround(e0/u2);d[8]+=lround(e0*c1/u3);d[9]+=lround(e0*c2/u4);d[10]+=lround(e0*c3/u5);
  int sc=score(d);
  if(sc>best){best=sc;br[0]=ra;br[1]=rb;br[2]=rc;br[3]=s*scale;printf("s %+.1f roots %.4f %.3f %.3f -> %d offs %ld %ld %ld %ld\n",s*scale,ra,rb,rc,sc,d[7],d[8],d[9],d[10]);fflush(stdout);}
 }
 printf("BEST %d\n",best);
}
