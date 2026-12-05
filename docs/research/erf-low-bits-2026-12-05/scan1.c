#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
int main(int c,char**v){FILE*f=fopen(v[1],"r");double tmax=atof(v[2]),tmin=atof(v[3]);int span=atoi(v[4]);char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){double x=fb(strtoull(a,0,16));if(x*x<tmax&&x*x>=tmin){X[n]=x;E[n]=strtoull(b,0,16);n++;}}
 printf("rows %d (t in [%g,%g))\n",n,tmin,tmax);
 for(int ci=0;ci<11;ci++){printf("%s%d:",ci<5?"N":"D",ci<5?ci:ci-5);for(int dl=-span;dl<=span;dl++){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]);long step=1;if(ci==3||ci==8)step=16;if(ci==4||ci==9)step=256;if(ci==10)step=4096;if(ci<5)N[ci]=fb(N0[ci]+dl*step);else D[ci-5]=fb(D0[ci-5]+dl*step);int ok=0;for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];printf(" %d",ok);}printf("\n");}
}
