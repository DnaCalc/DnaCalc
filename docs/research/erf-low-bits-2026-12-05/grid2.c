#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;
int main(int c,char**v){FILE*f=fopen(v[1],"r");double tmax=atof(v[2]),tmin=atof(v[3]);char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){double x=fb(strtoull(a,0,16));if(x*x<tmax&&x*x>=tmin){X[n]=x;E[n]=strtoull(b,0,16);n++;}}
 long base[11]={0};for(int i=0;i<11&&4+i<c;i++)base[i]=atol(v[4+i]);
 printf("rows %d (t in [%g,%g))\n      ",n,tmin,tmax);for(int dd=-3;dd<=3;dd++)printf(" D2%+d ",dd);printf("\n");
 for(int dn=-3;dn<=3;dn++){printf("N2%+d: ",dn);for(int dd=-3;dd<=3;dd++){double N[5],D[6];for(int i=0;i<5;i++)N[i]=fb(N0[i]+base[i]);for(int i=0;i<6;i++)D[i]=fb(D0[i]+base[5+i]);N[2]=fb(N0[2]+dn);D[2]=fb(D0[2]+dd);int ok=0;for(int k=0;k<n;k++)ok+=tb(erf_low(X[k],N,D))==E[k];printf("%5d ",ok);}printf("\n");}
}
