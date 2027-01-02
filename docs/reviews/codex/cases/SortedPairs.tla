--------------------------- MODULE SortedPairs ---------------------------
(* Four sites, each with a count and a separate sort key. L moves site 1
   past site 2. R changes only the count of site 2. S selects any nonempty
   subset. A pending result can be superseded before publication. *)
EXTENDS Integers, Sequences, FiniteSets
CONSTANT Drift
VARIABLES mask, direction, history, dirty, result
vars == <<mask, direction, history, dirty, result>>
Actions == {"L", "R", "S"}
Sites == 1..4
Used(h) == {h[j] : j \in DOMAIN h}
Kept(h) == IF "S" \in Used(h) THEN {i \in Sites : (mask \div (2^(i-1))) % 2 = 1} ELSE Sites
Key(h,i) == direction * (IF i=1 THEN (IF "L" \in Used(h) THEN 29 ELSE 11) ELSE 10*i)
Count(h,i) == IF i=2 /\ "R" \in Used(h) THEN 47 ELSE IF i<=2 THEN 11 ELSE 5*i
Rank(h,i) == 1+Cardinality({j \in Kept(h) : Key(h,j)<Key(h,i)})
Source(h,n) == CHOOSE i \in Kept(h) : Rank(h,i)=n
(* With Drift, the identities move but the first two counts stay behind. *)
Rows(h) == [n \in 1..Cardinality(Kept(h)) |->
             LET i == Source(h,n)
                 swap == Drift /\ "L" \in Used(h) /\ {1,2} \subseteq Kept(h) /\ i<=2
             IN <<i, Count(h, IF swap THEN 3-i ELSE i)>>]
Init == /\ mask \in 1..15 /\ direction \in {-1,1} /\ history = <<>>
        /\ dirty=FALSE /\ result=Rows(history)
Edit == /\ \E a \in Actions \ Used(history) : history'=Append(history,a)
        /\ dirty'=TRUE /\ UNCHANGED <<result,mask,direction>>
Publish == /\ dirty /\ dirty'=FALSE /\ result'=Rows(history)
           /\ UNCHANGED <<mask,direction,history>>
Next == Edit \/ Publish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(Len(history)=3 /\ ~dirty)
Members == ~dirty => (Len(result) = Cardinality(Kept(history)) /\ {result[j][1] : j \in DOMAIN result} = Kept(history))
Ordered == ~dirty => \A j \in 2..Len(result) : Key(history,result[j-1][1]) < Key(history,result[j][1])
Paired == ~dirty => \A j \in DOMAIN result : result[j][2]=Count(history,result[j][1])
===========================================================================
