// Local search over ERF coefficient offsets with polynomial-in-t moves on a Horner tail.
// Usage: poly TRAIN SEED SECONDS [11 offsets against emu.h]. Moves: a polynomial in t with random roots added to
// a Horner tail of N (from N1..N3) or D (from D1..D4), scaled to 0.5..4 ulp of its first coefficient, or a few
// single-coefficient steps. A move is kept when the score does not fall. Build: gcc -O2 -fopenmp poly.c -lm.
#include "emu.h"
#include <omp.h>
#include <time.h>
#define MAXR 1000000
static double X[MAXR];static uint64_t E[MAXR];static int n;
static uint64_t s=88172645463325252ULL;static inline uint64_t rnd(){s^=s<<13;s^=s>>7;s^=s<<17;return s;}
static double U(){return (rnd()>>11)*(1.0/9007199254740992.0);}
static int score(const long*d){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+d[5+i]);
 int ok=0;
 #pragma omp parallel for reduction(+:ok) schedule(static)
 for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];
 return ok;}
static double ulpof(double v){return nextafter(fabs(v),INFINITY)-fabs(v);}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 omp_set_num_threads(12);s^=strtoull(v[2],0,10)*0x9E3779B97F4A7C15ULL;double secs=atof(v[3]);
 long d[11]={0};for(int i=0;i<11&&4+i<c;i++)d[i]=atol(v[4+i]);
 int best=score(d);printf("start %d / %d\n",best,n);fflush(stdout);time_t t0=time(0);long it=0;
 while(difftime(time(0),t0)<secs){long e[11];memcpy(e,d,sizeof e);int type=rnd()%3;
  if(type<2){ // polynomial move on N (type 0, start j0 in 1..3) or D (type 1, j0 in 1..4)
   int base=type==0?0:5,top=type==0?4:5;int j0=1+rnd()%(type==0?3:4);int deg=rnd()%(top-j0+1);
   double cf[6]={1,0,0,0,0,0};int dd=0; // product of (1 - t/r)
   for(int q=0;q<deg;q++){double r=0.005+0.3*U();for(int z=dd+1;z>=1;z--)cf[z]-=cf[z-1]/r;dd++;}
   double ref=ulpof(fb((type==0?N0:D0)[j0]+e[base+j0]));double sc=((rnd()&1)?1:-1)*(0.5+3.5*U());
   for(int z=0;z<=dd&&j0+z<=top;z++){double uz=ulpof(fb((type==0?N0:D0)[j0+z]+e[base+j0+z]));e[base+j0+z]+=lround(sc*ref*cf[z]/uz);}
  } else {int k=1+rnd()%2;for(int j=0;j<k;j++){int i=(rnd()%2)?2+rnd()%3:6+rnd()%5;long mag=1+rnd()%3;if(rnd()%4==0)mag*=8;if(rnd()%8==0)mag*=64;e[i]+=((rnd()&1)?1:-1)*mag;}}
  int sc2=score(e);it++;if(sc2>=best){if(sc2>best){printf("%d it %ld :",sc2,it);for(int i=0;i<11;i++)printf(" %ld",e[i]);printf("\n");fflush(stdout);}best=sc2;memcpy(d,e,sizeof d);}
 }
 printf("FINAL %d / %d it %ld :",best,n,it);for(int i=0;i<11;i++)printf(" %ld",d[i]);printf("\n");
}
