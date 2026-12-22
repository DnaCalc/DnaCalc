// enum FILE...: every (D4,D5) in the box, exact evaluation on the rows where any candidate in the box changes the answer; prints the survivors
#include "iv.h"
#include <algorithm>
int main(int c,char**v){std::vector<double>X,Y;for(int q=1;q<c;q++){FILE*f=fopen(v[q],"r");char l[200];while(fgets(l,200,f)){char a[40],b[40];if(sscanf(l,"%39s %39s",a,b)!=2)continue;double x=fb(strtoull(a,0,16)),y=fb(strtoull(b,0,16));if(x>0&&x<=0.5){X.push_back(x);Y.push_back(y);}}}
 size_t n=X.size();std::vector<double>T(n),P(n);for(size_t i=0;i<n;i++){T[i]=mul(X[i],X[i]);P[i]=mul(X[i],hor(N0,5,T[i]));}
 std::vector<size_t> ord(n);for(size_t i=0;i<n;i++)ord[i]=i;std::reverse(ord.begin(),ord.end()); // the 70 first
 int best=1<<30;long surv=0;
 for(int k4=-20;k4<=30;k4++)for(int k5=-2600;k5<=2200;k5++){uint64_t D[6];memcpy(D,D0,sizeof D);D[4]+=k4;D[5]+=k5;int miss=0;
  for(size_t j=0;j<n;j++){size_t i=ord[j];if(dv(P[i],hor(D,6,T[i]))!=Y[i]){if(j>0){size_t w=ord[j];ord.erase(ord.begin()+j);ord.insert(ord.begin(),w);}miss=1;break;}}
  if(!miss){surv++;printf("%d %d\n",k4,k5);}}
 fprintf(stderr,"rows %zu survivors %ld\n",n,surv);}
