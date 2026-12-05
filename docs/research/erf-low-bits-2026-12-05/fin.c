#include "emu.h"
#define MAXR 1000000
static double X[MAXR];static uint64_t E[MAXR];static int n;
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+(c>2+i?atol(v[2+i]):0));for(int i=0;i<6;i++)D[i]=fb(D0[i]+(c>7+i?atol(v[7+i]):0));
 int ok[8]={0};
 for(int k=0;k<n;k++){double x=X[k];volatile double t=(double)((ld)x*(ld)x);double nn=horner(N,5,t),d=horner(D,6,t);
  volatile double p=(double)((ld)x*(ld)nn);double y0=(double)((ld)p/(ld)d);
  double y1=(double)(((ld)x*(ld)nn)/(ld)d);
  volatile double q=(double)((ld)nn/(ld)d);double y2=(double)((ld)x*(ld)q);
  volatile double r=(double)((ld)x/(ld)d);double y3=(double)((ld)r*(ld)nn);
  double y4=(double)((ld)x*((ld)nn/(ld)d));
  ld te=(ld)x*(ld)x;  // t extended into horner? emulate: horner with ext t
  volatile double v=N[4];for(int i=3;i>=0;i--){volatile double m=(double)((ld)v*te);v=(double)((ld)m+(ld)N[i]);}double n5=v;
  v=D[5];for(int i=4;i>=0;i--){volatile double m=(double)((ld)v*te);v=(double)((ld)m+(ld)D[i]);}double d5=v;
  volatile double p5=(double)((ld)x*(ld)n5);double y5=(double)((ld)p5/(ld)d5);
  ok[0]+=tb(y0)==E[k];ok[1]+=tb(y1)==E[k];ok[2]+=tb(y2)==E[k];ok[3]+=tb(y3)==E[k];ok[4]+=tb(y4)==E[k];ok[5]+=tb(y5)==E[k];}
 printf("rows %d: base %d | p ext %d | x*st(N/D) %d | st(x/D)*N %d | x*(N/D) ext %d | t ext %d\n",n,ok[0],ok[1],ok[2],ok[3],ok[4],ok[5]);}
