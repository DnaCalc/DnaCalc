#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
// per-stage op kinds: mul kind MK[i], add kind AK[i] for stage i (adding coefficient i): 0 = RN53(RN64) ; 1 = plain binary64
static inline double hk(const double*c,int nn,double t,int mmask,int amask){volatile double v=c[nn-1];for(int i=nn-2;i>=0;i--){volatile double m;if(mmask>>i&1){m=v*t;}else{m=(double)((ld)v*(ld)t);}volatile double s;if(amask>>i&1){s=m+c[i];}else{s=(double)((ld)m+(ld)c[i]);}v=s;}return v;}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]);
 // variants: which = "n-add i", "n-mul i", "d-add i", "d-mul i", t plain, p plain, q plain, all plain
 const char*nm[]={"base","t plain","p plain","quot plain","N add0","N add1","N add2","N add3","N mul0","N mul1","N mul2","N mul3","D add0","D add1","D add2","D add3","D add4","D mul0","D mul1","D mul2","D mul3","D mul4","ALL plain","N all plain","D all plain","N,D all plain"};
 for(int var=0;var<26;var++){int ok=0;
  for(int k=0;k<n;k++){double x=X[k];int tp=var==1||var==22,pp=var==2||var==22,qp=var==3||var==22;
   int nam=0,nmm=0,dam=0,dmm=0;
   if(var>=4&&var<=7)nam=1<<(var-4);if(var>=8&&var<=11)nmm=1<<(var-8);if(var>=12&&var<=16)dam=1<<(var-12);if(var>=17&&var<=21)dmm=1<<(var-17);
   if(var==22||var==23||var==25){nam=nmm=15;} if(var==22||var==24||var==25){dam=dmm=31;}
   volatile double t=tp?x*x:(double)((ld)x*(ld)x);double nn=hk(N,5,t,nmm,nam),d=hk(D,6,t,dmm,dam);
   volatile double p=pp?x*nn:(double)((ld)x*(ld)nn);double y=qp?p/d:(double)((ld)p/(ld)d);ok+=tb(y)==E[k];}
  printf("%-14s %d\n",nm[var],ok);}
}
