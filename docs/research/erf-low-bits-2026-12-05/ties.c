// For rows where a stage's exact result is an exact binary64 tie, which way does Excel go?
#include "emu.h"
#define MAXR 400000
static double X[MAXR];static uint64_t E[MAXR];static int n;static double Nc[5],Dc[6];
static int tie[32];static int up[32];static int SI;
// round to double, record tie status and whether rounding went up
static double rd(ld v,int flip){double d=(double)v;double u=fabs(nextafter(d,INFINITY)-d);ld fr=(v-(ld)d)/(ld)u;
 tie[SI]=(fabsl(fabsl(fr)-0.5L)<1e-12L); up[SI]=((ld)d>v); SI++;
 if(!flip||(ld)d==v)return d;return ((ld)d<v)?nextafter(d,INFINITY):nextafter(d,-INFINITY);}
static double ev(double x,int fs){int s=0;SI=0;double t=rd((ld)x*x,fs==s++);
 double v=Nc[4];for(int i=3;i>=0;i--){double m=rd((ld)v*t,fs==s++);v=rd((ld)m+Nc[i],fs==s++);}double nn=v;
 v=Dc[5];for(int i=4;i>=0;i--){double m=rd((ld)v*t,fs==s++);v=rd((ld)m+Dc[i],fs==s++);}double dd=v;
 double p=rd((ld)x*nn,fs==s++);return rd((ld)p/dd,fs==s++);}
int main(int c,char**v){FILE*f=fopen(v[1],"r");char a[64],b[64];while(fscanf(f,"%s %s",a,b)==2){X[n]=fb(strtoull(a,0,16));E[n]=strtoull(b,0,16);n++;}
 long d[11]={0};for(int i=0;i<11&&2+i<c;i++)d[i]=atol(v[2+i]);
 for(int i=0;i<5;i++)Nc[i]=fb(N0[i]+d[i]);for(int i=0;i<6;i++)Dc[i]=fb(D0[i]+d[5+i]);
 const char*nm[21]={"t","N m4","N a3","N m3","N a2","N m2","N a1","N m1","N a0","D m5","D a4","D m4","D a3","D m3","D a2","D m2","D a1","D m1","D a0","p","q"};
 int T[21]={0},TM[21]={0},TMu[21]={0},TOKu[21]={0};
 for(int k=0;k<n;k++){double y=ev(X[k],-1);int tt[21],uu[21];memcpy(tt,tie,sizeof tt);memcpy(uu,up,sizeof uu);int bad=tb(y)!=E[k];
  for(int s=0;s<21;s++)if(tt[s]){T[s]++;if(bad&&tb(ev(X[k],s))==E[k]){TM[s]++;if(!uu[s])TMu[s]++;} else if(!bad){if(uu[s])TOKu[s]++;}}}
 for(int s=0;s<21;s++)printf("%-5s ties %6d | Excel other way %5d (Excel up %5d) | agree %6d (of which our rounding up %6d)\n",nm[s],T[s],TM[s],TMu[s],T[s]-TM[s],TOKu[s]);
}
