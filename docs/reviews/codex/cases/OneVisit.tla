--------------------------- MODULE OneVisit ---------------------------
(* A visit moves among three sites. The first two sites may have a
   sequence reaching the same row. Moving the visit releases one and
   may block the other. Change each start once and save along the way. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT LeaveCopy
VARIABLES left, right, route, path, held, pending, report
vars == <<left,right,route,path,held,pending,report>>
N(p,a) == Cardinality({i \in DOMAIN p : p[i]=a})
Where(p) == route[1+N(p,"M")]
LenAt(i) == IF i=1 THEN left ELSE right
Base(i,p) == IF i=1 THEN 11+18*N(p,"A") ELSE 11+36*N(p,"B")
Third(i,p,s) == IF i \in s THEN 13 ELSE IF i=3 \/ LenAt(i)=2 THEN 0 ELSE Base(i,p)+2
Sum(i,p,s) == IF i \in s /\ LenAt(i)=3 THEN 0
              ELSE IF LenAt(i)=2 THEN 2*Base(i,p)+1 ELSE 3*Base(i,p)+3
Read(p,s) == <<Third(1,p,s),Third(2,p,s),Third(3,p,s),Sum(1,p,s),Sum(2,p,s)>>
Init == /\ route \in {<<1,2,1>>,<<1,2,3>>,<<1,3,2>>,<<3,1,2>>}
        /\ left \in {2,3} /\ right \in {2,3}
        /\ path = <<>> /\ held={route[1]} /\ pending=FALSE /\ report=Read(path,held)
Step == /\ \E a \in {"M","A","B","S"}:
             /\ N(path,a)<(IF a="M" THEN 2 ELSE 1)
             /\ path'=Append(path,a)
             /\ held'=IF a#"M" THEN held ELSE IF LeaveCopy THEN held \cup {Where(path')} ELSE {Where(path')}
             /\ pending'=(pending \/ a#"S")
        /\ UNCHANGED report
Finish == /\ pending /\ pending'=FALSE /\ report'=Read(path,held) /\ UNCHANGED <<path,held>>
Next == /\ UNCHANGED <<left,right,route>> /\ (Step \/ Finish)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
One == held={Where(path)}
Active == ~pending => \A i \in 1..2 : (report[3+i]=0) = (LenAt(i)=3 /\ Where(path)=i)
Visible == ~pending => report[Where(path)]=13
Final == <>(Len(path)=5 /\ ~pending)
=======================================================================
