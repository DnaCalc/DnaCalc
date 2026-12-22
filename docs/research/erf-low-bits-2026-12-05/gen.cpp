// gen SEED SECONDS: fresh arguments, each with the answer of the solved table (D4-1, D5+165) and the reason it was kept
#include "iv.h"
#include <time.h>
static uint64_t s;static inline uint64_t rnd(){s^=s<<13;s^=s>>7;s^=s<<17;return s;}
int main(int c,char**v){s=88172645463325252ULL^(strtoull(v[1],0,10)*0x9E3779B97F4A7C15ULL);double sec=atof(v[2]);uint64_t A[6];memcpy(A,D0,48);A[4]-=1;A[5]+=165;uint64_t B[6];memcpy(B,A,48);B[5]++;
 long sep=0,old=0,nb=0,tot=0;clock_t t0=clock();
 while(1){if((tot&0xfff)==0&&(double)(clock()-t0)/CLOCKS_PER_SEC>sec)break;tot++;
  double x=fb(tb(0.02+0.48*((rnd()>>11)*0x1p-53)));if(rnd()&1)x=0.3+0.2*((rnd()>>11)*0x1p-53);double t=mul(x,x);
  double ha=add(mul(fb(A[5]),t),fb(A[4])),hb=add(mul(fb(B[5]),t),fb(B[4]));
  int s1=0;if(ha!=hb){double ga=add(mul(ha,t),fb(A[3])),gb=add(mul(hb,t),fb(A[3]));if(ga!=gb)s1=1;}
  int s2=(tot%97)==0; if(!s1&&!s2&&(tot%7))continue;
  double y=erf_low(x,N0,A);
  if(s1&&erf_low(x,N0,B)!=y){printf("%016lx %016lx sep\n",tb(x),tb(y));sep++;continue;}
  if(old<1500&&erf_low(x,N0,D0)!=y){printf("%016lx %016lx old\n",tb(x),tb(y));old++;continue;}
  if(s2&&nb<2500){const char*w=0;static char z[20];for(int i=0;i<11&&!w;i++)for(int k=-1;k<=1;k+=2){uint64_t N[5],D[6];memcpy(N,N0,40);memcpy(D,A,48);int m=i==4||i==10?20:i==9?3:1;if(i<2||i==5||i==6)continue;if(i<5)N[i]+=k*m;else D[i-5]+=k*m;if(erf_low(x,N,D)!=y){sprintf(z,"n%d%+d",i,k*m);w=z;break;}}
   if(w){printf("%016lx %016lx %s\n",tb(x),tb(y),w);nb++;}}
 } fprintf(stderr,"seed %s tried %ld sep %ld old %ld neighbour %ld\n",v[1],tot,sep,old,nb);}
