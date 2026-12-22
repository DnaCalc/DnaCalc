// enumn D5off N2off FILE...: with the solved denominator, every (N3,N4) in a box (and N2 offset) that keeps every row
#include "iv.h"
int main(int c,char**v){uint64_t D[6];memcpy(D,D0,sizeof D);D[4]-=1;D[5]+=atoi(v[1]);int k2=atoi(v[2]);
 std::vector<double>X,Y,T,DD;for(int q=c-1;q>=3;q--){FILE*f=fopen(v[q],"r");char l[200];while(fgets(l,200,f)){char a[40],b[40];if(sscanf(l,"%39s %39s",a,b)!=2)continue;double x=fb(strtoull(a,0,16)),y=fb(strtoull(b,0,16));if(x>0&&x<=0.5){X.push_back(x);Y.push_back(y);T.push_back(mul(x,x));DD.push_back(hor(D,6,T.back()));}}}
 size_t n=X.size();std::vector<size_t> ord(n);for(size_t i=0;i<n;i++)ord[i]=i;long s=0;
 for(int k3=-400;k3<=400;k3++)for(int k4=-9000;k4<=9000;k4++){uint64_t N[5];memcpy(N,N0,sizeof N);N[2]+=k2;N[3]+=k3;N[4]+=k4;int miss=0;
  for(size_t j=0;j<n;j++){size_t i=ord[j];if(dv(mul(X[i],hor(N,5,T[i])),DD[i])!=Y[i]){if(j>3){size_t w=ord[j],h=j/2;ord[j]=ord[h];ord[h]=w;}miss=1;break;}}
  if(!miss){s++;printf("N2 %d N3 %d N4 %d D5 %s\n",k2,k3,k4,v[1]);}}
 fprintf(stderr,"D5 %s N2 %d survivors %ld\n",v[1],k2,s);}
