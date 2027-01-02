--------------------------- MODULE PointColumn ---------------------------
(* A and B are Count and Count with a space appended. Point to a cell
   in the same row while entering the third column. Alternatively use
   the explicit nested spelling or the address. Each column holds two
   sightings. Record the click independently of the generated text. *)
EXTENDS Naturals
CONSTANT Protect
VARIABLES cols, start, clicked, how, source, stage, field, row, value
vars == <<cols,start,clicked,how,source,stage,field,row,value>>
Pairs == {<<11,11>>, <<11,29>>, <<29,11>>, <<29,29>>}
Init == /\ start \in [1..2 -> Pairs] /\ cols = start
        /\ clicked \in 1..2 /\ how \in {"point","brackets","address"}
        /\ source = 0 /\ stage = 0 /\ field = 0 /\ row = 0 /\ value = 0
Enter == /\ stage = 0 /\ stage' = 1
         /\ source' = IF how = "point" /\ ~Protect THEN 1 ELSE clicked
         /\ UNCHANGED <<cols,start,clicked,how,field,row,value>>
Edit == /\ stage = 1 /\ stage' = 2
        /\ field' \in 1..2 /\ row' \in 1..2 /\ value' \in {11,29,47} \ {cols[field'][row']}
        /\ cols' = [cols EXCEPT ![field'][row'] = value']
        /\ UNCHANGED <<start,clicked,how,source>>
Advance == /\ stage \in 2..4 /\ stage' = stage + 1
           /\ cols' = IF stage = 2 THEN start ELSE [start EXCEPT ![field][row] = value]
           /\ UNCHANGED <<start,clicked,how,source,field,row,value>>
Next == Enter \/ Edit \/ Advance
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Exact == stage = 0 \/ cols[source] = cols[clicked]
Independent == stage # 2 \/ field = clicked \/ start[source] # start[clicked] \/ Exact
Total(x) == x[1] + x[2]
Balanced == stage # 1 \/ Total(cols[source]) # Total(cols[clicked]) \/ Exact
Done == <>(stage = 5)
=============================================================================
