// h3 k2 FILE...: with D2 = ours + k2 ulp, prints per row t and the interval of stored h3 = D3+t(D4+t D5) in ulps (2^-59) from ours' exact value; N as committed.
#include "iv.h"
int main(int c,char**v){int k2=atoi(v[1]);double D2=fb(D0[2]+k2);
 for(int q0=2;q0<c;q0++){FILE*f=fopen(v[q0],"r");char l[200];int n=0,empty=0;
 while(fgets(l,200,f)){char a[40],b[40];if(sscanf(l,"%39s %39s",a,b)!=2)continue;double x=fb(strtoull(a,0,16)),y=fb(strtoull(b,0,16));if(!(x>0&&x<=0.5))continue;n++;
  double t=mul(x,x),p=mul(x,hor(N0,5,t));i64 q=(i64)tb((double)((ld)p/(ld)y));double lo=0,hi=0;for(i64 k=-4;k<=4;k++)if(dv(p,fb(q+k))==y){if(!lo)lo=fb(q+k);hi=fb(q+k);}
  double a1,b1,a2,b2,a3,b3;
  if(!lo||!pre(t,fb(D0[0]),lo,hi,a1,b1)||!pre(t,fb(D0[1]),a1,b1,a2,b2)||!pre(t,D2,a2,b2,a3,b3)){empty++;printf("%s %.17g E E\n",a,t);continue;}
  ld G=((ld)fb(D0[5])*t+(ld)fb(D0[4]))*t+(ld)fb(D0[3]);
  printf("%s %.17g %.6f %.6f\n",a,t,(double)(((ld)a3-G)*0x1p59L),(double)(((ld)b3-G)*0x1p59L));
 } fprintf(stderr,"k2 %d %s rows %d empty %d\n",k2,v[q0],n,empty);}}
