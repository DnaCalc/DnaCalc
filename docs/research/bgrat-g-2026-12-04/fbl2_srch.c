#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <quadmath.h>
typedef __float128 Q;
static double u2f(uint64_t u){double d;memcpy(&d,&u,8);return d;}
static Q serr(Q n){ return lgammaq(n+1) - (n+0.5Q)*logq(n) + n - 0.5Q*logq(2*M_PIq); }
static const Q U=9223372036854775808.0Q;
/* store kind: 0 = keep (exact), 1 = x87 64-bit, 2 = binary64 */
static inline Q st(Q v,int k){ return k==2 ? (Q)(double)v : (k==1 ? (Q)(long double)v : v); }
#define NS 57
static double A[NS],B[NS],LO[NS],HI[NS]; static Q GX[NS]; static int n;
int main(int argc,char**argv){
  FILE*f=fopen("shapes.txt","r"); unsigned long long a,b; double lo,hi;
  while(fscanf(f,"%llx %llx %lf %lf",&a,&b,&lo,&hi)==4){ A[n]=u2f(a);B[n]=u2f(b);LO[n]=lo;HI[n]=hi;
    double aa=A[n],bb=B[n]; double bm1=(bb-0.5)-0.5; double nn=aa+bb;
    Q h=(Q)bb/aa,h2=(Q)bm1/(2*(Q)aa);
    GX[n]=-(Q)aa*(h-log1pq(h))+((Q)bb-0.5Q)*log1pq(h)-(Q)bb*log1pq(h2)+(serr(nn)-serr(aa)); n++; }
  int form=argc>1?argv[1][0]-'0':0; int kinds=argc>2?argv[2][0]-'0':2; /* kinds: 2 = {keep,double}, 3 = {keep,ext,double} */
  int NV = form==0?13:9; long total=1; for(int i=0;i<NV;i++) total*=kinds;
  int best=0,best15=0; long bm=-1,bm15=-1; long hist[NS+1]; memset(hist,0,sizeof hist);
  for(long m=0;m<total;m++){
    int k[16]; long t=m; for(int i=0;i<NV;i++){ int d=t%kinds; t/=kinds; k[i]= kinds==2 ? (d?2:0) : d; }
    int in=0,in15=0;
    for(int i=0;i<n;i++){ double aa=A[i],bb=B[i]; double bm1=(bb-0.5)-0.5; double nn=aa+bb; double nu=aa+0.5*bm1; Q g;
      if(form==0){
        Q h=st((Q)bb/aa,k[0]); Q rl=st(h-log1pq(h),k[1]); Q t1=st(-(Q)aa*rl,k[2]);
        Q l1=st(log1pq(h),k[3]); Q t2=st(((Q)bb-0.5Q)*l1,k[4]);
        Q h2=st((Q)bm1/(2*(Q)aa),k[5]); Q l2=st(log1pq(h2),k[6]); Q t3=st((Q)bb*l2,k[7]);
        Q sa=st(serr(aa),k[8]), sn=st(serr(nn),k[9]); Q t4=st(sn-sa,k[10]);
        Q p1=st(t1+t2,k[11]); Q p2=st(p1-t3,k[12]); g=p2+t4;
      } else {
        /* TOMS 708: u = algdiv(b,a) + b ln(nu), algdiv = (w - u1) - v */
        Q h=st((Q)bb/aa,k[0]); Q l1=st(log1pq(h),k[1]);
        Q w=st(st(serr(aa),k[2])-st(serr(nn),k[2]),k[3]);
        Q d=(Q)aa+((Q)bb-0.5Q); Q u1=st(d*l1,k[4]); Q v=st((Q)bb*st(logq(aa)-1,k[5]),k[6]);
        Q ad = (u1>v) ? st(st(w-v,k[7])-u1,k[7]) : st(st(w-u1,k[7])-v,k[7]);
        Q uu=ad+st((Q)bb*st(logq(nu),k[5]),k[8]); g=-uu;
      }
      double e=(double)((g-GX[i])*U);
      if(e>=LO[i]-1e-6&&e<=HI[i]+1e-6) in++; if(e>=LO[i]-1.5&&e<=HI[i]+1.5) in15++;
    }
    hist[in]++;
    if(in>best){best=in;bm=m;} if(in15>best15){best15=in15;bm15=m;}
  }
  printf("form %d kinds %d masks %ld: best inside %d (mask %ld), best within1.5 %d (mask %ld)\n",form,kinds,total,best,bm,best15,bm15);
  printf("histogram of inside counts (top): "); for(int i=NS;i>=0;i--) if(hist[i]) { printf("%d:%ld ",i,hist[i]); if(i<best-6) break; } printf("\n");
  return 0; }
