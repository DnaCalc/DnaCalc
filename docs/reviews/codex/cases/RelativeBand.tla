------------------------- MODULE RelativeBand -------------------------
(* Four copies of SUM(INDIRECT($F$6)). From column A the name selects H;
   in the transposed sheet it selects row 8 from row 1. Both names exist.
   Path 0 switches F6 from BirdFull (H$1:H$1048576) to BirdBand (H:H).
   Paths 1..4 lower that site's count to 11; 5..8 raise site 1..4 to 47.
   Relative = FALSE models reading the first site for every short lookup.
   Relative = TRUE keeps the caller's offset for both spellings. *)
EXTENDS Naturals, Sequences
CONSTANT Relative
VARIABLES path, counts, short, read
vars == <<path, counts, short, read>>
Sites == 1..4
Read(c,s) == [i \in Sites |-> c[IF s /\ ~Relative THEN 1 ELSE i]]
Init == /\ path = <<>> /\ counts = [i \in Sites |-> 29]
        /\ short=FALSE /\ read=counts
Abbreviate == /\ ~short /\ short'=TRUE /\ path'=Append(path,0)
              /\ UNCHANGED counts /\ read'=Read(counts,TRUE)
Edit == /\ \E i \in Sites, n \in {11,47} :
            /\ counts[i]=29 /\ \A j \in Sites : counts[j] # n
            /\ path'=Append(path,IF n=11 THEN i ELSE 4+i)
            /\ counts'=[counts EXCEPT ![i]=n]
        /\ UNCHANGED short /\ read'=Read(counts',short)
Next == Abbreviate \/ Edit
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(Len(path)=3)
Total(c) == c[1]+c[2]+c[3]+c[4]
Explicit == ~short => read=counts
Exact == read=counts
SpotCheck == (read[1]=counts[1] /\ read[4]=counts[4] /\ Total(read)=Total(counts)) => Exact
=======================================================================
