#include "emu.h"
// per row: t, pN, pD, flags: which nudges (nN,nD in -1..1 ulp of stored N,D) reproduce Excel
static inline double hornerp(const double*c,int n,double t,double*pos){volatile double v=c[n-1];for(int i=n-2;i>=0;i--){volatile double m=(double)((ld)v*(ld)t);ld s=(ld)m+(ld)c[i];v=(double)s;if(i==0){double u=nextafter(v,INFINITY)-v;*pos=(double)((s-(ld)v)/(ld)u);}}return v;}
int main(int c,char**v){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+(c>2+i?atol(v[2+i]):0));for(int i=0;i<6;i++)D[i]=fb(D0[i]+(c>7+i?atol(v[7+i]):0));
 FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){double x=fb(strtoull(a,0,16));uint64_t e=strtoull(b,0,16);
  volatile double t=(double)((ld)x*(ld)x);double pn,pd;double n=hornerp(N,5,t,&pn),d=hornerp(D,6,t,&pd);int mask=0,bit=0;
  for(int dn=-1;dn<=1;dn++)for(int dd=-1;dd<=1;dd++){double nn=fb(tb(n)+dn),d2=fb(tb(d)+dd);volatile double p=(double)((ld)x*(ld)nn);double y=(double)((ld)p/(ld)d2);if(tb(y)==e)mask|=1<<bit;bit++;}
  printf("%.17g %.6f %.6f %d\n",t,pn,pd,mask);}
}
