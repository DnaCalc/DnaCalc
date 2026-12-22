# Excel answers that differed on 2026-12-21, by function

Formula, Excel, ours, question set, as the old sweep listed them. Some have been repaired since, some were
compared under other settings than Excel's (text.md, 3A). They are leads, not current results.

## ABS (13)
- =ABS(E2)=E1 | error:Num | logical:True | fx-fn-cov-1
- =ABS(A2)=A1 | error:Num | logical:True | fx-fn-u6l-1
- =ABS(B2)=B1 | error:Num | logical:True | fx-fn-u6l-1
- =ABS(INDEX(E1:E2,2))=E1 | error:Num | logical:True | fx-fn-u6l-1
- =ABS(E2)=E2 | error:Num | logical:True | fx-fn-u6l-2
- =ABS(G1)=E2 | error:Num | logical:False | fx-fn-u6l-2
- =E2=ABS(G1) | error:Num | logical:False | fx-fn-u6l-2
- =ABS(E2)=MAX(E1) | error:Num | logical:True | fx-fn-u6l-2
- =IFERROR(ABS(E2)=E1,"err") | text:err | logical:True | fx-fn-u6l-2
- =ABS(E2) | error:Num | NaN | fx-fn-u6l-7
- =ABS(A2) | error:Num | NaN | fx-fn-u6l-7
- =ABS(ROUND(8E+307*2,-308)) | error:Num | NaN | nan-round-c-r1
- =ABS(N(INDEX(5,0,0))) | error:Value | 0x4014000000000000 | saved:functions/whole-r16-one-cell-box-fresh 0014

## ACCRINT (10)
- =ACCRINT(45000,45180,45100,K1,1000,2,0) | 0.0 | error:Num | B09-bonds
- =ACCRINT(45000,45180,45100,0.05,K1,2,0) | 0.0 | error:Num | B09-bonds
- =ACCRINT(C1,C2,C3,0.05,B2,#N/A,0) | error:NA | error:Num | flag-15
- =ACCRINT(C1,C2,C3,0.05,B2,2,#N/A) | error:NA | error:Num | flag-15
- =ACCRINT(C1,C2,C3,0.05,B2,2,0,FALSE) | 0.0 | error:Num | flag-15
- =ACCRINT(C1,C2,C3,0.05,B2,2,0,TRUE) | 0.0 | error:Num | flag-15
- =ACCRINT(C1,C2,C3,B2,1000,2,#N/A) | error:NA | error:Num | flag-15
- =ACCRINT(C1,C2,C3,B2,1000,2,0,FALSE) | 0.0 | error:Num | flag-15
- =ACCRINT(C1,C2,C3,B2,1000,2,0,TRUE) | 0.0 | error:Num | flag-15
- =ACCRINT(C1,C2,C3,B2,B2,2,0,TRUE) | 0.0 | error:Num | flag-15

## AMORDEGRC (36)
- =AMORDEGRC(12345,45000,45180,500,C1,0.15,1) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | 08a-depreciation
- =AMORDEGRC(12345,45000,45180,500,C2,0.15,1) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | 08a-depreciation
- =AMORDEGRC(10000,C1,C2,500,B7,0.15,1) | 6.9514316401152e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | B01-aggregate
- =AMORDEGRC(10000,C1,C2,500,0.5,0.15,1) | 6.9514316401152e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | B01-aggregate
- =AMORDEGRC(A901,B901,C901,D901,E901,F901) | 6.9520380161123e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A902,B902,C902,D902,E902,F902) | 6.9520380161123e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A903,B903,C903,D903,E903,F903) | 6.9520380161123e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A904,B904,C904,D904,E904,F904) | 6.9520380161123e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A905,B905,C905,D905,E905,F905,G905) | 6.9520380161123e-310 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A906,B906,C906,D906,E906,F906,G906) | 3.34241271671e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A907,B907,C907,D907,E907,F907) | 3.34241271671e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A908,B908,C908,D908,E908,F908) | 3.34241271671e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A909,B909,C909,D909,E909,F909) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A910,B910,C910,D910,E910,F910) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A911,B911,C911,D911,E911,F911,G911) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A912,B912,C912,D912,E912,F912) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A913,B913,C913,D913,E913,F913) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A914,B914,C914,D914,E914,F914) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(A915,B915,C915,D915,E915,F915,G915) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | deep-amordegrc-period
- =AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) | 3057.0 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | mem1
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,"50%",0.15,0) | 8.488016429e-314 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | mem1
- =AMORDEGRC(12345,45000,45180,500,1E-300,0.15,1) | 3057.0 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | mem1
- =AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr1
- =AMORDEGRC(12345,45000,45180,500,1E-300,0.15,1) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr1
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,"50%",0.15,0) | 1.58179860369e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr1
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,"50%",0.15,0) | 5e-324 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr10
- =AMORDEGRC(12345,45000,45180,500,1E-300,0.15,1) | 8.985877500047e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr2
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,"50%",0.15,0) | 8.98587708013e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr2
- =AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) | 8.488016429e-314 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr3
- =AMORDEGRC(12345,45000,45180,500,1E-300,0.15,1) | 8.98587729009e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr3
- =AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) | 1.58180379193e-312 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr4
- =AMORDEGRC(12345,45000,45180,500,1E-300,0.15,1) | 8.488016429e-314 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | memr4
- =AMORDEGRC(10000,40000,40180,500,1E-300,0.15,1) | 0x4092a80000000000 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | saved:functions/AMORDEGRC 0049
- =AMORDEGRC(10000,40000,40180,500,0.5,0.15,1) | 0x0000000000000001 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | saved:functions/AMORDEGRC 0180
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,"50%",0.15,0) | 0x0000025285260001 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | saved:functions/GRID-MONEY AMORDEGRC|5: percent text
- =AMORDEGRC(1000,DATE(2024,1,1),DATE(2024,12,31),100,1E-300,0.15,0) | 0x00000252852f0001 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(300.27), owner: "dc-ymjf.2.4 | saved:functions/GRID-MONEY AMORDEGRC|5: tiny

## ARRAYTOTEXT (21)
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(Q2:Q5,R2:R5,S2:S5,SUM,0,0,-2,0),1,1),1) | text:{#NUM!,50;40,1} | text:{10,50;40,1} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM,0,1,,0,-2),1,1),1) | text:{40,20;40,110;#NUM!,130} | text:{40,20;40,110;80,130} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM,0,0,-2,1),1,1),1) | text:{40,110,150;40,20,60} | text:{40,20,60;40,110,150} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM,0,1,-2,1,-2),1,1),1) | text:{110,40,150;20,40,60;130,80,#NUM!} | text:{20,40,60;110,40,150;130,80,210} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM,0,0,-2,0,-2),1,1),1) | text:{40,20;40,110} | text:{20,40;110,40} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,HSTACK(I2:I7,I2:I7),SUM,0,1,-2,1),1,1),1) | error:Value | text:{40,40,20,20,#VALUE!,#VALUE!;40,40,110,110,#VALUE!,#VALUE!;80,80,130,130,#VALUE!,#VAL | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+CHOOSECOLS(GROUPBY(E2:E7,I2:I7,SUM,0,0,-1),2),1) | text:{#NUM!;60} | text:{150;#NUM!} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+CHOOSECOLS(GROUPBY(E2:F7,I2:I7,SUM,0,0,3,,1),3),1) | text:{30;30;60;90} | text:{30;60;90;#NUM!} | flag-392
- =ARRAYTOTEXT(IF(J1,1,2)*0+CHOOSECOLS(GROUPBY(E2:E7,I2:I7,HSTACK(SIGN,SUM),0,0,-2),2,3),1) | error:Calc | text:{#VALUE!,#VALUE!;#VALUE!,#NUM!;#VALUE!,150} | flag-392
- =ARRAYTOTEXT(L1#,1) | text:{#NUM!;3} | text:{2;3} | fx-fn-d2z-9
- =ARRAYTOTEXT(L11#,1) | text:{#NUM!;9} | text:{4;9} | fx-fn-d2z-9
- =ARRAYTOTEXT(L41#,1) | text:{#NUM!,9} | text:{4,9} | fx-fn-d2z-9
- =ARRAYTOTEXT(L51#,1) | text:{30;30;60;90} | text:{30;#NUM!;60;90} | fx-fn-d2z-9
- =ARRAYTOTEXT(L61#,1) | text:{90;60;30;30} | text:{90;60;#NUM!;30} | fx-fn-d2z-9
- =ARRAYTOTEXT(L71#,1) | text:{150;60} | text:{#NUM!;150} | fx-fn-d2z-9
- =ARRAYTOTEXT(L81#,1) | text:{40,110,150;40,20,60;80,130,#NUM!} | text:{40,20,60;40,110,150;80,130,210} | fx-fn-d2z-9
- =ARRAYTOTEXT(L91#,1) | text:{#NUM!,20;40,110} | text:{40,20;40,110} | fx-fn-d2z-9
- =ARRAYTOTEXT(L101#,1) | text:{20,40,60;110,40,150;130,80,#NUM!} | text:{40,20,60;40,110,150;80,130,210} | fx-fn-d2z-9
- =ARRAYTOTEXT(DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM,0,0,-2,0),1,1),1) | text:{40,20;40,110} | text:{40,110;40,20} | fx-fn-lf7-1
- =ARRAYTOTEXT(DROP(PIVOTBY(T2:T6,U2:U6,V2:V6,AVERAGE,0,0,-2,0),1,1),1) | text:{10,20;14,14} | text:{14,14;10,20} | fx-fn-lf7-1
- =ARRAYTOTEXT(DROP(PIVOTBY(W2:W8,X2:X8,Y2:Y8,STDEV.S,0,0,-2,0),1,1),1) | text:{1.4142135623731,#DIV/0!;14.142135623731,14.142135623731} | text:{14.142135623731,14.142135623731;1.4142135623731,#DIV/0!} | fx-fn-lf7-1

## AVERAGE (4)
- =AVERAGE(TEXTSPLIT("123",",")) | error:Div0 | 123.0 | B29-aggregate
- =IF(B2,1,2)*0+IFERROR((AVERAGE("x",#N/A)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | fx-fn-9ppi-2
- =AVERAGE(TEXTSPLIT("x",",")) | error:Div0 | error:Value | fx-fn-c50-2
- =IF(B2,1,2)*0+IFERROR(AVERAGE("x",#N/A)*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | fx-fn-c50-2

## AVERAGEA (1)
- =AVERAGEA(TEXTSPLIT("123",",")) | 0.0 | 123.0 | fx-fn-c50-2

## BINOM.DIST (1)
- =BINOM.DIST(A1,5,0.5,"bad") | error:Value | error:Num | flag-448

## BINOM.DIST.RANGE (2)
- =BINOM.DIST.RANGE(A1,0.5,2,NA()) | error:NA | error:Num | flag-448
- =BINOM.DIST.RANGE(5,0.5,A1,"bad") | error:Value | error:Num | flag-448

## BINOM.INV (1)
- =BINOM.INV(A1,0.5,"bad") | error:Value | error:Num | flag-448

## BINOMDIST (1)
- =BINOMDIST(A1,5,0.5,1/0) | error:Div0 | error:Num | flag-448

## CHIDIST (1)
- =CHIDIST(A1,1/0) | error:Div0 | error:Num | flag-447

## CHIINV (6)
- =CHIINV(B9,"abc") | error:Value | error:Num | flag-383
- =CHIINV(B9,A7) | error:Div0 | error:Num | flag-383
- =CHIINV(A1,"abc") | error:Value | error:Num | flag-391
- =CHIINV(A1,A3) | error:Div0 | error:Num | flag-391
- =CHIINV(A1,1/0) | error:Div0 | error:Num | flag-447
- =CHIINV(A2,"abc") | error:Value | error:Num | fx-fn-6sx-4

## CHISQ.DIST.RT (1)
- =CHISQ.DIST.RT(A1,"bad") | error:Value | error:Num | flag-447

## CHISQ.INV.RT (5)
- =CHISQ.INV.RT(B9,"abc") | error:Value | error:Num | flag-383
- =CHISQ.INV.RT(A1,"abc") | error:Value | error:Num | flag-391
- =CHISQ.INV.RT(A1,A3) | error:Div0 | error:Num | flag-391
- =CHISQ.INV.RT(A1,"bad") | error:Value | error:Num | flag-447
- =CHISQ.INV.RT(A2,A3) | error:Div0 | error:Num | fx-fn-6sx-4

## COLUMNS (1)
- =COLUMNS(RANDARRAY(1,16385,1,1)) | 16385.0 | error:Spill | flag-432

## CONFIDENCE (1)
- =CONFIDENCE(A1,1,"bad") | error:Value | error:Num | fx-fn-9ir-4

## CONFIDENCE.NORM (1)
- =CONFIDENCE.NORM(A1,1,NA()) | error:NA | error:Num | fx-fn-9ir-4

## COTH (2)
- =IF(J1,1,2)*0+COTH(C4) | -1.0 | 1.0 | fx-fn-vwb-1
- =IF(J1,1,2)*0+COTH(C6) | -1.0 | 1.0 | fx-fn-vwb-1

## COUNT (3)
- =COUNT(TEXTSPLIT("123,",",",,TRUE)) | 0.0 | 1.0 | fx-fn-0hf-1
- =COUNT(TEXTSPLIT("123",",",";")) | 0.0 | 1.0 | fx-fn-0hf-1
- =COUNT(TEXTSPLIT("123",",")) | 0.0 | 1.0 | fx-fn-9ppi-2

## COUNTBLANK (10)
- =COUNTBLANK(G34:H36) | 6.0 | 32.0 | B01-aggregate
- =COUNTBLANK(A402:A404) | 3.0 | 16.0 | N06-aggregates-and-ranks
- =COUNTBLANK(A402:A416) | 15.0 | 16.0 | N06-aggregates-and-ranks
- =COUNTBLANK(A402:C418) | 51.0 | 96.0 | N06-aggregates-and-ranks
- =COUNTBLANK(G402:G404) | 3.0 | 16.0 | S23-aggregates-and-ranks
- =COUNTBLANK(G200:G202) | 3.0 | 16.0 | fx-fn-i59-3
- =COUNTBLANK(INDIRECT("A"&SUM(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))))) | 0.0 | 1.0 | fx-fn-i59-4
- =COUNTBLANK(INDIRECT("A1:A"&SUM(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))))) | 0.0 | 2.0 | fx-fn-i59-4
- =COUNTBLANK(OFFSET(A1,0,0,SUM(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))))) | 0.0 | 2.0 | fx-fn-i59-4
- =COUNTBLANK(INDIRECT("A"&SUM(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2)))))+0 | 0.0 | 1.0 | fx-fn-i59-4

## CRITBINOM (1)
- =CRITBINOM(A1,0.5,1/0) | error:Div0 | error:Num | flag-448

## CUBEMEMBER (2)
- =CUBEMEMBER("bad",{#DIV/0!},"c") | error:NA | error:Div0 | B24-cube-functions
- =CUBEMEMBER("bad",{#DIV/0!},#NAME?) | error:Name | error:Div0 | fx-fn-9zd-11

## CUBESET (2)
- =CUBESET("bad",{#DIV/0!}) | error:NA | error:Div0 | fx-fn-9zd-11
- =CUBESET("bad",{#DIV/0!},#NAME?) | error:Name | error:Div0 | fx-fn-9zd-11

## CUBEVALUE (3)
- =CUBEVALUE("bad",{#DIV/0!}) | error:NA | error:Div0 | fx-fn-9zd-11
- =CUBEVALUE("bad","m",{#DIV/0!}) | error:NA | error:Div0 | fx-fn-9zd-11
- =CUBEVALUE("bad",{#DIV/0!},#NAME?) | error:Name | error:Div0 | fx-fn-9zd-11

## DELTA (2)
- =DELTA(INDEX(IFS(A3,2),0,0),2) | 1.0 | error:Value | fx-fn-e5f-5
- =DELTA(INDEX(SWITCH(1,1,2),0,0),2) | 1.0 | error:Value | fx-fn-e5f-5

## DSTDEVP (5)
- =DSTDEVP(A1:B11,"V",E1:E2) | error:Num | 0.0 | fx-fn-bwt-3
- =DSTDEVP(A1:B11,"V",F1:F2) | error:Num | 0.0 | fx-fn-bwt-3
- =DSTDEVP(A1:B11,"V",J1:J2) | error:Num | 0.0 | fx-fn-bwt-3
- =DSTDEVP(A1:B11,"V",L1:L2) | error:Num | 0.0 | fx-fn-bwt-3
- =DSTDEVP(A1:B11,"V",M1:M2) | error:Num | 0.0 | fx-fn-bwt-3

## DSUM (13)
- =DSUM(A1:B6,"V",H1:H2) | 24.0 | 4.0 | B09-bonds
- =DSUM(G1:H4,"V",K1:K2) | 20.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(326.1), argument: Non | B16-bonds
- =DSUM(G1:H4,"V",L1:L2) | 20.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(326.2), argument: Non | B16-bonds
- =DSUM(A1:C11,"W",P1:P2) | 0.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:C11,"W",Q1:Q2) | 0.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:C11,"W",R1:R2) | 0.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:C11,"W",S1:S2) | 24.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:C11,"W",T1:T2) | 24.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:C11,"W",U1:U2) | 24.0 | 4.0 | fx-fn-bwt-3
- =DSUM(A1:B4,"V",D1:D2) | 0.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | fx-fn-cov-3
- =DSUM(A1:B4,"V",F1:F2) | 0.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | fx-fn-cov-3
- =DSUM(A1:B4,"V",G1:G2) | 2.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | fx-fn-cov-3
- =DSUM(A1:B4,"V",O1:O2) | 0.0 | 2.0 | fx-fn-d2z-9

## DVARP (6)
- =DVARP(A1:B6,"V",G1:G2) | error:Num | 0.0 | B09-bonds
- =DVARP(A1:B11,"V",E1:E2) | error:Num | 0.0 | fx-fn-bwt-3
- =DVARP(A1:B11,"V",F1:F2) | error:Num | 0.0 | fx-fn-bwt-3
- =DVARP(A1:B11,"V",J1:J2) | error:Num | 0.0 | fx-fn-bwt-3
- =DVARP(A1:B11,"V",L1:L2) | error:Num | 0.0 | fx-fn-bwt-3
- =DVARP(A1:B11,"V",M1:M2) | error:Num | 0.0 | fx-fn-bwt-3

## ERF (52)
- =ERF(B4,B6) | error:Num | 0.0 | B20-bonds
- =IFERROR((ERF(B4,B6)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 10.0 | 0.0 | fx-fn-dt3-13
- =ERF(B5,B6) | error:Num | 0.0 | fx-fn-dt3-13
- =ERF(B6,B4) | error:Num | 0.0 | fx-fn-dt3-13
- =ERF(0,B6) | error:Num | 0.0 | fx-fn-dt3-13
- =ERF(B4,B6*2^4) | error:Num | 2.5107269871883548e-308 | fx-fn-dt3-13
- =ERF(B4,1) | error:Num | 0.8427007929497149 | fx-fn-dt3-13
- =ERF(0,B6)+0 | error:Num | 0.0 | fx-fn-dt3-14
- =ERF(B4,B6*2^4)+0 | error:Num | 2.5107269871883548e-308 | fx-fn-dt3-14
- =ERF(B7,B4)*1 | error:Num | 0.0 | fx-fn-dt3-14
- =ERF(B9,B6)*1 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B9,B6)/1 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B9,B6)^1 | error:Num | 0.0 | fx-fn-dt3-15
- =0+ERF(B9,B6) | error:Num | 0.0 | fx-fn-dt3-15
- =1*ERF(B9,B6) | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B9,B6)*1+0 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B9,B6)+0+0 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B9,B6)*1*1 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B4,B8)+0 | error:Num | 2.5107269871883548e-308 | fx-fn-dt3-15
- =ERF(B4,B8)*1 | error:Num | 2.5107269871883548e-308 | fx-fn-dt3-15
- =ERF(B4,B7)*1+0 | error:Num | 0.0 | fx-fn-dt3-15
- =ERF(B8) | error:Num | 2.5107269871883548e-308 | fx-fn-dt3-15
- =ERF(A36) | 0.4985956418623587 | 0.49859564186235883 | fx-fn-dt3-3
- =ERF(A37) | 0.5124230516479051 | 0.5124230516479052 | fx-fn-dt3-3
- =ERF(A38) | 0.5062676082267523 | 0.5062676082267524 | fx-fn-dt3-3
- =ERF(A39) | 0.4981088584787263 | 0.49810885847872644 | fx-fn-dt3-3
- =ERF(A40) | 0.4742598031339009 | 0.474259803133901 | fx-fn-dt3-3
- =ERF(A41) | 0.4787463293292315 | 0.4787463293292316 | fx-fn-dt3-3
- =ERF(A42) | 0.50587393625188 | 0.5058739362518802 | fx-fn-dt3-3
- =ERF(A43) | 0.515835255825767 | 0.5158352558257671 | fx-fn-dt3-3
- =ERF(A44) | 0.5100917604113285 | 0.5100917604113286 | fx-fn-dt3-3
- =ERF(A45) | 0.5165048261849866 | 0.5165048261849867 | fx-fn-dt3-3
- =ERF(A46) | 0.49379333875950177 | 0.4937933387595019 | fx-fn-dt3-3
- =ERF(A47) | 0.4912438679005551 | 0.4912438679005552 | fx-fn-dt3-3
- =ERF(A48) | 0.4943041480471052 | 0.4943041480471053 | fx-fn-dt3-3
- =ERF(A49) | 0.513190678373289 | 0.5131906783732891 | fx-fn-dt3-3
- =ERF(A50) | 0.4775263096919355 | 0.47752630969193555 | fx-fn-dt3-3
- =ERF(A51) | 0.5005453586609121 | 0.5005453586609122 | fx-fn-dt3-3
- =ERF(A52) | 0.49018139326659366 | 0.4901813932665937 | fx-fn-dt3-3
- =ERF(A53) | 0.48409822383850465 | 0.48409822383850476 | fx-fn-dt3-3
- =ERF(A54) | 0.4910833464523577 | 0.4910833464523578 | fx-fn-dt3-3
- =ERF(A55) | 0.4840316619185332 | 0.4840316619185333 | fx-fn-dt3-3
- =ERF(A56) | 0.48960857212795494 | 0.48960857212795506 | fx-fn-dt3-3
- =ERF(A58) | 0.5091536960596533 | 0.5091536960596534 | fx-fn-dt3-3
- =ERF(A59) | 0.5098608116873085 | 0.5098608116873086 | fx-fn-dt3-3
- =ERF(A60) | 0.4978952549055382 | 0.4978952549055383 | fx-fn-dt3-3
- =ERF(A61) | 0.5038878031075131 | 0.5038878031075132 | fx-fn-dt3-3
- =ERF(A62) | 0.5110942461006144 | 0.5110942461006145 | fx-fn-dt3-3
- =ERF(A63) | 0.4936196056486922 | 0.49361960564869223 | fx-fn-dt3-3
- =ERF(A67) | 0.5154329969007709 | 0.515432996900771 | fx-fn-dt3-3
- =ERF(A68) | 0.5048060380705913 | 0.5048060380705914 | fx-fn-dt3-3
- =ERF(A70) | 0.5037032914460844 | 0.5037032914460845 | fx-fn-dt3-3

## EXPAND (12)
- =EXPAND({1},2,2,A:Q) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(310.16), argument: So | B29-aggregate
- =EXPAND(A:Q,1,1) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(310.16), argument: So | B29-aggregate
- =EXPAND({1},2,2,TEXTSPLIT("p",",")) | error:Value | 1.0 spills 1.0 | text:p ; text:p | text:p | B29-aggregate
- =EXPAND({1},1,2,TEXTSPLIT("p",",")) | error:Value | 1.0 spills 1.0 | text:p | B31-arrays
- =IF(B2,1,2)*0+IFERROR((EXPAND({1},1,"x")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | flag-442
- =EXPAND(A:Q,1048577,1) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(310.16), argument: So | flag-444
- =EXPAND({1,2},2,3,TEXTSPLIT("p",",")) | error:Value | 1.0 spills 1.0 | 2.0 | text:p ; text:p | text:p | text:p | fx-fn-7vot-1
- =EXPAND({1,2},2,2,TEXTSPLIT("p",",")) | error:Value | 1.0 spills 1.0 | 2.0 ; text:p | text:p | fx-fn-k3cb-1
- =EXPAND({1},1,1,TEXTSPLIT("p",",")) | error:Value | 1.0 | fx-fn-wq3t-1
- =EXPAND({1},2,2,TEXTSPLIT("p",,";")) | error:Value | 1.0 spills 1.0 | text:p ; text:p | text:p | fx-fn-wq3t-1
- =EXPAND({1},2,2,TEXTSPLIT("p,",",",,TRUE)) | error:Value | 1.0 spills 1.0 | text:p ; text:p | text:p | fx-fn-wq3t-1
- =EXPAND({1},2,2,IF(TRUE,TEXTSPLIT("p",","))) | error:Value | 1.0 spills 1.0 | text:p ; text:p | text:p | fx-fn-wq3t-1

## EXPON.DIST (1)
- =EXPON.DIST(A1,1,1/0) | error:Div0 | error:Num | fx-fn-9ir-4

## EXPONDIST (1)
- =EXPONDIST(A1,1,"bad") | error:Value | error:Num | fx-fn-9ir-4

## FACT (1)
- =FACT(SEQUENCE(148,1,23)) | 2.585201673888498e22 spills, not read back (spill-larger-than-the-bound) | 2.585201673888498e22 spills 2.585201673888498e22 ; 6.204484017332394e23 ; 1.55112100433309 | N03-integers-and-counting

## FACTDOUBLE (1)
- =FACTDOUBLE(SEQUENCE(100,1,201)) | 1.3399280426846627e189 spills, not read back (spill-larger-than-the-bound) | 1.3399280426846627e189 spills 1.3399280426846627e189 ; 2.3897616670958062e190 ; 2.72005392 | N03-integers-and-counting

## FORECAST.ETS (19)
- =FORECAST.ETS(6+2^31-0.5,A1:A6,B1:B6,0) | 4448232538.440497 | 4448232538.440498 | S01-ets
- =FORECAST.ETS(5,A1:A4,VSTACK(-C6,2,3,4)) | error:Num | 15.974030076 | fx-fn-pe5-1
- =FORECAST.ETS(7,A1:A6,VSTACK(1,2,3,C7,5,6)) | 21.513971814860323 | 22.84300474294822 | fx-fn-pe5-1
- =FORECAST.ETS(6,A1:A5,VSTACK(1,C7,3,4,5),0) | 19.270595409726404 | 18.5049665809595 | fx-fn-pe5-2
- =FORECAST.ETS(6,A1:A5,VSTACK(1,C7,3,4,5),0,0) | 21.139577671727235 | 18.166114787419414 | fx-fn-pe5-2
- =FORECAST.ETS(7,A1:A6,VSTACK(1,2,3,C7,5,6),0) | 21.513971814860323 | 22.84300474294822 | fx-fn-pe5-2
- =FORECAST.ETS(7,A1:A6,VSTACK(1,2,3,C7,5,6),0,0) | 19.747106821399445 | 20.990646282061824 | fx-fn-pe5-2
- =FORECAST.ETS(9,A1:A8,VSTACK(1,2,3,4,C7,6,7,8),0) | 22.615557279428163 | 23.511428094587163 | fx-fn-pe5-2
- =FORECAST.ETS(9,A1:A8,VSTACK(1,2,3,4,C7,6,7,8),0,0) | 20.94830985517307 | 21.20358008215461 | fx-fn-pe5-2
- =FORECAST.ETS(9,A1:A8,VSTACK(1,2,3,C7,C7,6,7,8),0) | 22.316458628482515 | 23.844796868537944 | fx-fn-pe5-2
- =FORECAST.ETS(9,A1:A8,VSTACK(1,2,3,4,5,6,C7,8),0) | 23.21994625118611 | error:Div0 | fx-fn-pe5-2
- =FORECAST.ETS(5,A1:A4,VSTACK(3,C7,2,4),0) | error:Num | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(103.59), owner: "dc-j9k" })) | fx-fn-pe5-2
- =FORECAST.ETS(5,A1:A4,VSTACK(4,2,C7,3),0) | error:Div0 | error:Num | fx-fn-pe5-2
- =FORECAST.ETS(10,VSTACK(A1:A8,A1),VSTACK(9,8,7,6,C7,4,3,2,1),0) | error:Div0 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(103.59), owner: "dc-j9k" })) | fx-fn-pe5-2
- =FORECAST.ETS(10,VSTACK(A1:A8,A1),VSTACK(2,1,3,4,C7,6,7,8,9),0) | error:Div0 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(103.59), owner: "dc-j9k" })) | fx-fn-pe5-2
- =FORECAST.ETS(15032385738.199999,A1:A16,T1:T16) | 0x41b950eebc85bc93 | 0x41b950eebc85bc92 | saved:functions/stats-r10-hz2 0011
- =FORECAST.ETS(15032385740.300001,A1:A16,T1:T16,3) | 0x41bfd9a65280d18a | 0x41bfd9a65280d18b | saved:functions/stats-r10-hz2 0018
- =FORECAST.ETS(1073741830.475,A1:A20,T1:T20) | 0x418b810a741a597c | 0x418b810a741a597d | saved:functions/stats-r10-hz3 0017
- =FORECAST.ETS(6+2^31-0.5,A1:A6,B1:B6,0) | 0x41f0922a45a70c47 | 0x41f0922a45a70c48 | saved:functions/stats-r11-s01 0042

## FORECAST.ETS.SEASONALITY (378)
- =FORECAST.ETS.SEASONALITY(A17:A28,B17:B28) | 2.0 | 4.0 | old1
- =FORECAST.ETS.SEASONALITY(A30:A41,B30:B41) | 2.0 | 4.0 | old1
- =FORECAST.ETS.SEASONALITY(A43:A58,B43:B58) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A60:A75,B60:B75) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A77:A92,B77:B92) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A94:A109,B94:B109) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A111:A127,B111:B127) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A129:A145,B129:B145) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A147:A163,B147:B163) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A165:A181,B165:B181) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A183:A199,B183:B199) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A201:A217,B201:B217) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A219:A235,B219:B235) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A237:A256,B237:B256) | 8.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A258:A275,B258:B275) | 5.0 | 6.0 | old1
- =FORECAST.ETS.SEASONALITY(A277:A294,B277:B294) | 5.0 | 6.0 | old1
- =FORECAST.ETS.SEASONALITY(A296:A319,B296:B319) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A321:A344,B321:B344) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A346:A369,B346:B369) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A371:A394,B371:B394) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A396:A419,B396:B419) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A421:A444,B421:B444) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A446:A469,B446:B469) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A471:A494,B471:B494) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A496:A519,B496:B519) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A521:A544,B521:B544) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A546:A561,B546:B561) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A563:A578,B563:B578) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A580:A595,B580:B595) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A597:A612,B597:B612) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A614:A629,B614:B629) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A631:A646,B631:B646) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A648:A663,B648:B663) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A665:A680,B665:B680) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A682:A697,B682:B697) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A699:A714,B699:B714) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A716:A731,B716:B731) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A733:A748,B733:B748) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A750:A765,B750:B765) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A767:A782,B767:B782) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A784:A799,B784:B799) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A801:A816,B801:B816) | 4.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A818:A833,B818:B833) | 4.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A835:A851,B835:B851) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A853:A869,B853:B869) | 5.0 | 0.0 | old1
- =FORECAST.ETS.SEASONALITY(A871:A887,B871:B887) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A889:A905,B889:B905) | 0.0 | 5.0 | old1
- =FORECAST.ETS.SEASONALITY(A1:A17,B1:B17) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A19:A35,B19:B35) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A37:A53,B37:B53) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A55:A71,B55:B71) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A73:A89,B73:B89) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A91:A107,B91:B107) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A109:A125,B109:B125) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A127:A143,B127:B143) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A145:A161,B145:B161) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A163:A173,B163:B173) | 4.0 | 0.0 | old2
- =FORECAST.ETS.SEASONALITY(A175:A188,B175:B188) | 0.0 | 5.0 | old2
- =FORECAST.ETS.SEASONALITY(A190:A205,B190:B205) | 0.0 | 3.0 | old2
- =FORECAST.ETS.SEASONALITY(A207:A222,B207:B222) | 0.0 | 3.0 | old2
- =FORECAST.ETS.SEASONALITY(A224:A237,B224:B237) | 5.0 | 0.0 | old2
- =FORECAST.ETS.SEASONALITY(A239:A255,B239:B255) | 5.0 | 0.0 | old2
- =FORECAST.ETS.SEASONALITY(A257:A274,B257:B274) | 6.0 | 0.0 | old2
- =FORECAST.ETS.SEASONALITY(A276:A293,B276:B293) | 6.0 | 0.0 | old2
- =FORECAST.ETS.SEASONALITY(A295:A312,B295:B312) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A314:A331,B314:B331) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A333:A350,B333:B350) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A352:A369,B352:B369) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A371:A388,B371:B388) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A390:A407,B390:B407) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A409:A426,B409:B426) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A428:A445,B428:B445) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A447:A464,B447:B464) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A466:A483,B466:B483) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A485:A502,B485:B502) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A504:A521,B504:B521) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A523:A540,B523:B540) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A542:A559,B542:B559) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A561:A578,B561:B578) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A580:A597,B580:B597) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A599:A616,B599:B616) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A618:A635,B618:B635) | 0.0 | 6.0 | old2
- =FORECAST.ETS.SEASONALITY(A19:A30,B19:B30) | 2.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A32:A53,B32:B53) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A55:A76,B55:B76) | 0.0 | 5.0 | wit1
- =FORECAST.ETS.SEASONALITY(A78:A101,B78:B101) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A103:A126,B103:B126) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A128:A143,B128:B143) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A145:A160,B145:B160) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A162:A177,B162:B177) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A179:A205,B179:B205) | 0.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A207:A233,B207:B233) | 0.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A235:A261,B235:B261) | 0.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A263:A289,B263:B289) | 0.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A291:A314,B291:B314) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A316:A339,B316:B339) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A341:A364,B341:B364) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A366:A389,B366:B389) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A391:A414,B391:B414) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A416:A439,B416:B439) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A441:A464,B441:B464) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A466:A489,B466:B489) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A491:A507,B491:B507) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A509:A525,B509:B525) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A527:A543,B527:B543) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A545:A561,B545:B561) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A563:A579,B563:B579) | 5.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A581:A600,B581:B600) | 8.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A602:A619,B602:B619) | 5.0 | 6.0 | wit1
- =FORECAST.ETS.SEASONALITY(A621:A638,B621:B638) | 5.0 | 6.0 | wit1
- =FORECAST.ETS.SEASONALITY(A640:A666,B640:B666) | 6.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A668:A688,B668:B688) | 4.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A690:A710,B690:B710) | 4.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A712:A732,B712:B732) | 4.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A734:A754,B734:B754) | 4.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A756:A776,B756:B776) | 0.0 | 7.0 | wit1
- =FORECAST.ETS.SEASONALITY(A778:A798,B778:B798) | 0.0 | 7.0 | wit1
- =FORECAST.ETS.SEASONALITY(A800:A820,B800:B820) | 7.0 | 0.0 | wit1
- =FORECAST.ETS.SEASONALITY(A822:A845,B822:B845) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A847:A870,B847:B870) | 8.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A872:A895,B872:B895) | 8.0 | 4.0 | wit1
- =FORECAST.ETS.SEASONALITY(A897:A920,B897:B920) | 4.0 | 8.0 | wit1
- =FORECAST.ETS.SEASONALITY(A1:A24,B1:B24) | 4.0 | 8.0 | wit2
- =FORECAST.ETS.SEASONALITY(A26:A49,B26:B49) | 8.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A51:A74,B51:B74) | 8.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A76:A99,B76:B99) | 8.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A101:A124,B101:B124) | 8.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A126:A149,B126:B149) | 4.0 | 8.0 | wit2
- =FORECAST.ETS.SEASONALITY(A151:A182,B151:B182) | 6.0 | 3.0 | wit2
- =FORECAST.ETS.SEASONALITY(A184:A207,B184:B207) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A209:A232,B209:B232) | 5.0 | 0.0 | wit2
- =FORECAST.ETS.SEASONALITY(A234:A257,B234:B257) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A259:A282,B259:B282) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A284:A307,B284:B307) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A309:A332,B309:B332) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A334:A357,B334:B357) | 5.0 | 0.0 | wit2
- =FORECAST.ETS.SEASONALITY(A359:A382,B359:B382) | 5.0 | 0.0 | wit2
- =FORECAST.ETS.SEASONALITY(A384:A399,B384:B399) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A401:A416,B401:B416) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A418:A433,B418:B433) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A435:A450,B435:B450) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A452:A467,B452:B467) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A469:A484,B469:B484) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A486:A501,B486:B501) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A503:A518,B503:B518) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A520:A535,B520:B535) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A537:A552,B537:B552) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A554:A569,B554:B569) | 0.0 | 5.0 | wit2
- =FORECAST.ETS.SEASONALITY(A571:A593,B571:B593) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A595:A617,B595:B617) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A619:A641,B619:B641) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A643:A665,B643:B665) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A667:A689,B667:B689) | 4.0 | 0.0 | wit2
- =FORECAST.ETS.SEASONALITY(A691:A713,B691:B713) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A715:A737,B715:B737) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A739:A761,B739:B761) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A763:A785,B763:B785) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A787:A809,B787:B809) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A811:A833,B811:B833) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A835:A857,B835:B857) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A859:A881,B859:B881) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A883:A905,B883:B905) | 0.0 | 4.0 | wit2
- =FORECAST.ETS.SEASONALITY(A1:A23,B1:B23) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A25:A47,B25:B47) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A49:A71,B49:B71) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A73:A95,B73:B95) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A97:A119,B97:B119) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A121:A143,B121:B143) | 0.0 | 4.0 | wit3
- =FORECAST.ETS.SEASONALITY(A145:A160,B145:B160) | 4.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A162:A177,B162:B177) | 4.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A179:A195,B179:B195) | 5.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A197:A213,B197:B213) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A215:A231,B215:B231) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A233:A249,B233:B249) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A251:A267,B251:B267) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A269:A285,B269:B285) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A287:A303,B287:B303) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A305:A321,B305:B321) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A323:A339,B323:B339) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A341:A357,B341:B357) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A359:A375,B359:B375) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A377:A387,B377:B387) | 4.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A389:A402,B389:B402) | 0.0 | 5.0 | wit3
- =FORECAST.ETS.SEASONALITY(A404:A419,B404:B419) | 0.0 | 3.0 | wit3
- =FORECAST.ETS.SEASONALITY(A421:A436,B421:B436) | 0.0 | 3.0 | wit3
- =FORECAST.ETS.SEASONALITY(A438:A451,B438:B451) | 5.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A453:A469,B453:B469) | 5.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A471:A488,B471:B488) | 6.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A490:A507,B490:B507) | 6.0 | 0.0 | wit3
- =FORECAST.ETS.SEASONALITY(A509:A526,B509:B526) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A528:A545,B528:B545) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A547:A564,B547:B564) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A566:A583,B566:B583) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A585:A602,B585:B602) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A604:A621,B604:B621) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A623:A640,B623:B640) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A642:A659,B642:B659) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A661:A678,B661:B678) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A680:A697,B680:B697) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A699:A716,B699:B716) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A718:A735,B718:B735) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A737:A754,B737:B754) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A756:A773,B756:B773) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(A775:A792,B775:B792) | 0.0 | 6.0 | wit3
- =FORECAST.ETS.SEASONALITY(L1:L94,T1:T94) | 0x4020000000000000 | 0x402e000000000000 | saved:functions/stats-r10-half3 0011
- =FORECAST.ETS.SEASONALITY(N1:N68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r10-half3 0013
- =FORECAST.ETS.SEASONALITY(V1:V82,T1:T82) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r10-half3 0020
- =FORECAST.ETS.SEASONALITY(N1:N80,T1:T80) | 0x4014000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk1 0013
- =FORECAST.ETS.SEASONALITY(AL1:AL130,T1:T130) | 0x4020000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk1 0032
- =FORECAST.ETS.SEASONALITY(AO1:AO150,T1:T150) | 0x401c000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk1 0035
- =FORECAST.ETS.SEASONALITY(AP1:AP90,T1:T90) | 0x0000000000000000 | 0x4010000000000000 | saved:functions/stats-r10-walk1 0036
- =FORECAST.ETS.SEASONALITY(AQ1:AQ130,T1:T130) | 0x4020000000000000 | 0x4010000000000000 | saved:functions/stats-r10-walk1 0037
- =FORECAST.ETS.SEASONALITY(AT1:AT64,T1:T64) | 0x4014000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk1 0040
- =FORECAST.ETS.SEASONALITY(AU1:AU60,T1:T60) | 0x0000000000000000 | 0x4010000000000000 | saved:functions/stats-r10-walk1 0041
- =FORECAST.ETS.SEASONALITY(AZ1:AZ60,T1:T60) | 0x0000000000000000 | 0x4010000000000000 | saved:functions/stats-r10-walk1 0046
- =FORECAST.ETS.SEASONALITY(BG1:BG60,T1:T60) | 0x0000000000000000 | 0x4014000000000000 | saved:functions/stats-r10-walk1 0053
- =FORECAST.ETS.SEASONALITY(BH1:BH90,T1:T90) | 0x4010000000000000 | 0x4014000000000000 | saved:functions/stats-r10-walk1 0054
- =FORECAST.ETS.SEASONALITY(BJ1:BJ72,T1:T72) | 0x4010000000000000 | 0x4008000000000000 | saved:functions/stats-r10-walk1 0056
- =FORECAST.ETS.SEASONALITY(C1:C100,T1:T100) | 0x4010000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk2 0002
- =FORECAST.ETS.SEASONALITY(U1:U110,T1:T110) | 0x4014000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk2 0019
- =FORECAST.ETS.SEASONALITY(BD1:BD120,T1:T120) | 0x4014000000000000 | 0x0000000000000000 | saved:functions/stats-r10-walk2 0050
- =FORECAST.ETS.SEASONALITY(E1:E56,T1:T56) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-f3a 0004
- =FORECAST.ETS.SEASONALITY(J1:J64,T1:T64) | 0x4018000000000000 | 0x4014000000000000 | saved:functions/stats-r13-f3a 0009
- =FORECAST.ETS.SEASONALITY(AK1:AK70,T1:T70) | 0x402a000000000000 | 0x4018000000000000 | saved:functions/stats-r13-f3a 0031
- =FORECAST.ETS.SEASONALITY(AP1:AP76,T1:T76) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r13-f3a 0036
- =FORECAST.ETS.SEASONALITY(BN1:BN114,T1:T114) | 0x401c000000000000 | 0x402e000000000000 | saved:functions/stats-r13-f3a 0060
- =FORECAST.ETS.SEASONALITY(A1:A62,T1:T62) | 0x4018000000000000 | 0x4026000000000000 | saved:functions/stats-r13-v1a1 0000
- =FORECAST.ETS.SEASONALITY(B1:B62,T1:T62) | 0x4018000000000000 | 0x4026000000000000 | saved:functions/stats-r13-v1a1 0001
- =FORECAST.ETS.SEASONALITY(C1:C62,T1:T62) | 0x4018000000000000 | 0x4026000000000000 | saved:functions/stats-r13-v1a1 0002
- =FORECAST.ETS.SEASONALITY(D1:D68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a1 0003
- =FORECAST.ETS.SEASONALITY(E1:E68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a1 0004
- =FORECAST.ETS.SEASONALITY(F1:F68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a1 0005
- =FORECAST.ETS.SEASONALITY(G1:G68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a1 0006
- =FORECAST.ETS.SEASONALITY(O1:O83,T1:T83) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1a1 0014
- =FORECAST.ETS.SEASONALITY(P1:P83,T1:T83) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1a1 0015
- =FORECAST.ETS.SEASONALITY(AK1:AK68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a1 0031
- =FORECAST.ETS.SEASONALITY(E1:E51,T1:T51) | 0x4018000000000000 | 0x4026000000000000 | saved:functions/stats-r13-v1a2 0004
- =FORECAST.ETS.SEASONALITY(F1:F85,T1:T85) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a2 0005
- =FORECAST.ETS.SEASONALITY(G1:G115,T1:T115) | 0x401c000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1a2 0006
- =FORECAST.ETS.SEASONALITY(H1:H89,T1:T89) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1a2 0007
- =FORECAST.ETS.SEASONALITY(V1:V110,T1:T110) | 0x4020000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1a2 0020
- =FORECAST.ETS.SEASONALITY(X1:X121,T1:T121) | 0x4020000000000000 | 0x4031000000000000 | saved:functions/stats-r13-v1a2 0022
- =FORECAST.ETS.SEASONALITY(Y1:Y85,T1:T85) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a2 0023
- =FORECAST.ETS.SEASONALITY(B1:B74,T1:T74) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1a3 0001
- =FORECAST.ETS.SEASONALITY(C1:C120,T1:T120) | 0x4020000000000000 | 0x4031000000000000 | saved:functions/stats-r13-v1a3 0002
- =FORECAST.ETS.SEASONALITY(K1:K91,T1:T91) | 0x401c000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1a3 0010
- =FORECAST.ETS.SEASONALITY(L1:L96,T1:T96) | 0x4020000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1a3 0011
- =FORECAST.ETS.SEASONALITY(P1:P93,T1:T93) | 0x4018000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1a3 0015
- =FORECAST.ETS.SEASONALITY(B1:B117,T1:T117) | 0x4020000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1b 0001
- =FORECAST.ETS.SEASONALITY(F1:F109,T1:T109) | 0x4020000000000000 | 0x402e000000000000 | saved:functions/stats-r13-v1b 0005
- =FORECAST.ETS.SEASONALITY(I1:I68,T1:T68) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1b 0008
- =FORECAST.ETS.SEASONALITY(N1:N84,T1:T84) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1b 0013
- =FORECAST.ETS.SEASONALITY(S1:S88,T1:T88) | 0x401c000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1b 0018
- =FORECAST.ETS.SEASONALITY(V1:V99,T1:T99) | 0x4018000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1b 0020
- =FORECAST.ETS.SEASONALITY(Z1:Z73,T1:T73) | 0x4018000000000000 | 0x402a000000000000 | saved:functions/stats-r13-v1b 0024
- =FORECAST.ETS.SEASONALITY(AJ1:AJ79,T1:T79) | 0x4026000000000000 | 0x4018000000000000 | saved:functions/stats-r13-v1b 0030
- =FORECAST.ETS.SEASONALITY([[["0x3f46891549d42633"], ["0xbfe9c3218903867c"], ["0x3fda1d21be52be15"], ["0x3fdc06e07924b280"], ["0x3fe2754317d0533b"], ["0xbfc2828c23827c07"], ["0x3ff38bfd21dc3420"], ["0x | 0x4000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0104
- =FORECAST.ETS.SEASONALITY([[["0x3fb60ba94a21ee0b"], ["0x3fe815952a88b7c9"], ["0x3fe8000633a9eaa0"], ["0xbff3e1832bf9ff5b"], ["0xbfdb9c1640d24891"], ["0x3ff1907f2e367adc"], ["0x3fe70087f8722334"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[10][253]-1739-9
- =FORECAST.ETS.SEASONALITY([[["0x3fb60baa7c1d7be3"], ["0x3fe81595e9cd0c72"], ["0x3fe8000683a017c5"], ["0xbff3e18372e687cd"], ["0xbfdb9c1790140de0"], ["0x3ff1907f415633b9"], ["0x3fe70088b7b677dd"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0054
- =FORECAST.ETS.SEASONALITY([[["0x3fc03199a62f299c"], ["0x3ff0704c46418c2d"], ["0xbff470932943d758"], ["0x3fc9ad0dd31594ac"], ["0xbfdaaed9a7ccbbc2"], ["0x3ff5489b86f99c1c"], ["0xbfef54255e360f07"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_22_g-1074-16
- =FORECAST.ETS.SEASONALITY([[["0x3fc3cb21d1359a88"], ["0xbfeac3bfa3c59a52"], ["0x3fb4f409ed3e07d0"], ["0xbffcd1edd7beeff0"], ["0xc0019846339cba62"], ["0x3fa4536ffaded368"], ["0xbfeeb9c860606257"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_89_s33-108-8
- =FORECAST.ETS.SEASONALITY([[["0x3fc4e671ded92251"], ["0xbff78bc4c7d78184"], ["0xbfe26d8ea5f83967"], ["0x3ffc5324277e93d0"], ["0x3fee423d8ce2118c"], ["0x3ff2f675f129e5d7"], ["0xc005a773d7434d69"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t0-2091-10
- =FORECAST.ETS.SEASONALITY([[["0x3fc4e672ddc6bfce"], ["0xbff78bc4bd0cae9d"], ["0xbfe26d8f08d8f01f"], ["0x3ffc5323e87f9b5f"], ["0x3fee423e1e7dcca2"], ["0x3ff2f6761ce00512"], ["0xc005a773e90e22ee"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0014
- =FORECAST.ETS.SEASONALITY([[["0x3fc4e67324ed66e1"], ["0xbff78bc4ba09927c"], ["0xbfe26d8d0b92d0cc"], ["0x3ffc5323d6ea8930"], ["0x3fee423e4721888e"], ["0x3ff2f676291334c6"], ["0xc005a773ee05666d"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t0-2094-2
- =FORECAST.ETS.SEASONALITY([[["0x3fcca9533924a2d2"], ["0x40102028b63dac02"], ["0xc00940946d59f722"], ["0xbff3840cd4d6d05f"], ["0x3fbbd0fe402c4650"], ["0x4010b4797522eea7"], ["0xbfff54b32da0e3bb"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0173
- =FORECAST.ETS.SEASONALITY([[["0x3fcca95403d4cf5f"], ["0x40102028cab78ee4"], ["0xc00940947a04f9eb"], ["0xbff3840d26be5be8"], ["0x3fbbd0ffd58c9f6c"], ["0x4010b479899cd189"], ["0xbfff54b346f6e94d"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[13][81]-2260-14
- =FORECAST.ETS.SEASONALITY([[["0x3fcca9549e8b4dfa"], ["0x40102028da58b721"], ["0xc009409483b061d5"], ["0xbff3840c58d382d0"], ["0x3fbbd1010af99ca1"], ["0x4010b479993df9c6"], ["0xbfff54b35a4db920"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[13][81]-2297-3
- =FORECAST.ETS.SEASONALITY([[["0x3fcca955472c2048"], ["0x40102028eb61bfa4"], ["0xc00940948e3a6ef9"], ["0xbff3840da9671ee9"], ["0x3fbbd1025c3b413d"], ["0x4010b479aa470249"], ["0xbfff54b36f61d36a"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[13][81]-2297-20
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a04490df010"], ["0xbff04eb27aa73cfa"], ["0xbfb84f2f4da70028"], ["0x3fd0dd263fa4d7c0"], ["0x3ff019bd6c7edb78"], ["0xbff2be7df3ee7b0e"], ["0xbffc746be672d430"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_70_g-1149-14
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a0528f2d7a4"], ["0xbff04eb23e60fedc"], ["0xbfb84f33ec41ae80"], ["0x3fd0dd26553bf1df"], ["0x3ff019bd6736b739"], ["0xbff2be7daa6c3cd4"], ["0xbffc746b9e114c4c"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0056
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a06568f8dd0"], ["0xbff04eb1ed2e9df4"], ["0xbfb84f3a255d9870"], ["0x3fd0dd2672519c66"], ["0x3ff019bd60193839"], ["0xbff2be7d4765d172"], ["0xbffc746b3c8fcef2"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_70_re-1112-0
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a078463951e"], ["0xbff04eb19bed58bf"], ["0xbfb84f2f98a6107a"], ["0x3fd0dd268f6c9c7e"], ["0x3ff019bd58fa6b27"], ["0xbff2be7ce44d3cb0"], ["0xbffc746adafc6f8f"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0100
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a07dc41ae96"], ["0xbff04eb18445b9f0"], ["0xbfb84f422fbb0d18"], ["0x3fd0dd2697e5baf0"], ["0x3ff019bd56e7c4ca"], ["0xbff2be7cc773fdc0"], ["0xbffc746abe947ed6"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_70_g-1149-12
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a0aa05d5852"], ["0xbff04eb0c5a4a2b2"], ["0xbfb84f50cbf14778"], ["0x3fd0dd26dc2e3f1c"], ["0x3ff019bd46335cd3"], ["0xbff2be7bdef7b3a2"], ["0xbffc7469d9a95043"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_70_s33-72-19
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a0aa05d587e"], ["0xbff04eb0c5a4a2a7"], ["0xbfb84f50cbf14860"], ["0x3fd0dd26dc2e3f20"], ["0x3ff019bd46335cd2"], ["0xbff2be7bdef7b394"], ["0xbffc7469d9a95035"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0087
- =FORECAST.ETS.SEASONALITY([[["0x3fd34a0adabfadac"], ["0xbff04eafa97d7797"], ["0xbfb84f5200537f30"], ["0x3fd0dd26e1cf87b0"], ["0x3ff019bd44d2c4ee"], ["0xbff2be7bcbcc8862"], ["0xbffc7469c6c96e5c"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4.json_70_g-1149-1
- =FORECAST.ETS.SEASONALITY([[["0x3fe55fe4c2c14444"], ["0xbfe74cbd271d227f"], ["0x3fb3c45ef05b785a"], ["0x3fda3cd2ce9e3e8e"], ["0x3fcb7563a82715a7"], ["0x3feddf6859413f0f"], ["0x3fd95906e203e0da"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r17_29_t1-2725-6
- =FORECAST.ETS.SEASONALITY([[["0x3fe7766ca77856eb"], ["0xbfe51ca76db040b9"], ["0x3fa1fe209c26c278"], ["0x3fc45b50c0c406b8"], ["0xbfb568b95db299d6"], ["0x3ff30ed29f1c9bd4"], ["0x3fd168f8e18818bc"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0041
- =FORECAST.ETS.SEASONALITY([[["0x3fe7766d40aef5d2"], ["0xbfe51ca74daa378b"], ["0x3fa1fe27318b75de"], ["0x3fc45b4b5a546978"], ["0xbfb568bf7cfe9649"], ["0x3ff30ed338355803"], ["0x3fd168f932a4323d"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0156
- =FORECAST.ETS.SEASONALITY([[["0x3fe7766d954e3489"], ["0xbfe51ca73bfa5170"], ["0x3fa1fe2ad469b671"], ["0x3fc45b485eca1bbc"], ["0xbfb568c2dea2dae3"], ["0x3ff30ed38cc4151e"], ["0x3fd168f95f708588"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r17_29_t0-2678-11
- =FORECAST.ETS.SEASONALITY([[["0x3fe7766dbf9d2051"], ["0xbfe51ca7332283eb"], ["0x3fa1fe2ca5d11f60"], ["0x3fc45b46e10b4925"], ["0xbfb568c48f6dd03f"], ["0x3ff30ed3b70ac03c"], ["0x3fd168f975d6501e"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r17_29_t0-2678-14
- =FORECAST.ETS.SEASONALITY([[["0x3fe8f905cb984d5f"], ["0x400169c0f8976b2c"], ["0x400b64dd91717143"], ["0xbff1100499737968"], ["0xc00a823f5aaebcd0"], ["0xc00278d19497d69c"], ["0xbfedf34a6d927778"], ["0x | 0x4020000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[2][12]-2523-1
- =FORECAST.ETS.SEASONALITY([[["0x3fe99c7ffdd762ce"], ["0x3ff68308cbf6e6f2"], ["0x3fdc1d9e002a1471"], ["0xbff1a1e0986a7a55"], ["0xbfc57c29f4b9be51"], ["0x3ff4d14778a2b12c"], ["0x3fe1489027d08b56"], ["0x | 0x4014000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_25-1888-17
- =FORECAST.ETS.SEASONALITY([[["0x3fe99c820d0ea342"], ["0x3ff68308f3d3febe"], ["0x3fdc1d9e9ce7c848"], ["0xbff1a1e09d83c18a"], ["0xbfc57c29ed721da7"], ["0x3ff4d1478ab7c215"], ["0x3fe148900d086895"], ["0x | 0x4014000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_25-1885-0
- =FORECAST.ETS.SEASONALITY([[["0x3fed94ea879b4026"], ["0x40168164c8319eb7"], ["0xc003d9bf0289a935"], ["0xbfe75664097d2926"], ["0xbff7b5d1dad8cc98"], ["0x3fe5e989e9807b78"], ["0xbfc6ab57a80c679f"], ["0x | 0x4018000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[13][245]-2472-22
- =FORECAST.ETS.SEASONALITY([[["0x3ff0460aab22e832"], ["0xbfcf5a319bb9478b"], ["0xbfd0e528b9816015"], ["0xbff42bc06e7f8640"], ["0x3fb7dbf6c37abcaf"], ["0x3fda337a24f97f30"], ["0x3ff56faca79e73aa"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0149
- =FORECAST.ETS.SEASONALITY([[["0x3ff0460aaf1623f2"], ["0xbfcf5a31a3504db6"], ["0xbfd0e528c057df60"], ["0xbff42bbf664d5e49"], ["0x3fb7dbf6d07d5c8f"], ["0x3fda3379de362b58"], ["0x3ff56faca8e9c745"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0152
- =FORECAST.ETS.SEASONALITY([[["0x3ff0460ab939e49a"], ["0xbfcf5a31b6cbe2c2"], ["0xbfd0e528d1e54116"], ["0xbff42bc07d9ec5f9"], ["0x3fb7dbf6f1e2cc9e"], ["0x3fda337928919f14"], ["0x3ff56facac3c4431"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0039
- =FORECAST.ETS.SEASONALITY([[["0x3ff0460ac059ca5d"], ["0xbfcf5a31c47c651f"], ["0xbfd0e528de3a83d6"], ["0xbff42bc085444c19"], ["0x3fb7dbf7095a0909"], ["0x3fda3378a8f027b3"], ["0x3ff56facae91dbef"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0080
- =FORECAST.ETS.SEASONALITY([[["0x3ff0496cbfed1f36"], ["0x3fe1d0a556e4791b"], ["0x3fe51e98c3245038"], ["0x3ff807a74c33db5a"], ["0x3ff0147084b50452"], ["0xbfe48736d1d9b71b"], ["0xbff335a8fa03fce4"], ["0x | 0x0000000000000000 | 0x401c000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[2][288]-2575-17
- =FORECAST.ETS.SEASONALITY([[["0x3ff0496cef06c708"], ["0x3fe1d0a65b632f83"], ["0x3fe51e99a9c5f8ff"], ["0x3ff807a759c05f7e"], ["0x3ff0147022495b2e"], ["0xbfe48737e267b297"], ["0xbff335a94187b18f"], ["0x | 0x0000000000000000 | 0x401c000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[2][288]-2574-16
- =FORECAST.ETS.SEASONALITY([[["0x3ff0496cfca9f21e"], ["0x3fe1d0a6a6cfa08c"], ["0x3fe51e99ec8cde6a"], ["0x3ff807a75daca54b"], ["0x3ff0147005ca3731"], ["0xbfe48738315206a2"], ["0xbff335a9563c7faa"], ["0x | 0x401c000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0055
- =FORECAST.ETS.SEASONALITY([[["0x3ffb0cc87954727a"], ["0x3ffaae5be878aec8"], ["0x3fe8d53ea1b3d1b9"], ["0xbff89c5740b3be94"], ["0xbfda284d348f8a94"], ["0x3ff9056eb715ede3"], ["0x3fc0324bd8aa3cc3"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_298_pert-1571-8
- =FORECAST.ETS.SEASONALITY([[["0x3ffb0cc911151600"], ["0x3ffaae5c24a366aa"], ["0x3fe8d53f13052e64"], ["0xbff89c577189d83c"], ["0xbfda284d8d1bfd7e"], ["0x3ff9056eeb0be7ab"], ["0x3fc0324bee00b4fc"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_298_pert-1568-18
- =FORECAST.ETS.SEASONALITY([[["0x3ffb0cc96b9abe0d"], ["0x3ffaae5c48874c5d"], ["0x3fe8d53f569d98c6"], ["0xbff89c578eab7d7b"], ["0xbfda284dc1edfa8c"], ["0x3ff9056f0a0aaf70"], ["0x3fc032545e36f243"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_298_pert-1571-6
- =FORECAST.ETS.SEASONALITY([[["0x3ffb0cc9d96b970a"], ["0x3ffaae5c74117cc3"], ["0x3fe8d53fa89e3e7e"], ["0xbff89c57b202a50c"], ["0xbfda2849d0441cc7"], ["0x3ff9056f2fa4ab9d"], ["0x3fc0324c0a2c0d86"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_298_pert-1571-4
- =FORECAST.ETS.SEASONALITY([[["0x3ffb0cca3b260f84"], ["0x3ffaae5c9ad0d128"], ["0x3fe8d53ff1983bdd"], ["0xbff89c57d175faf4"], ["0xbfda284e3b08783a"], ["0x3ff9056f511b1fea"], ["0x3fc0324c17e9e037"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_298_pert-1570-9
- =FORECAST.ETS.SEASONALITY([[["0x3ffb9ebf02842b01"], ["0x3ffb76de90026eae"], ["0x3fe8a5c6de890c82"], ["0xbff94af0c88b97f9"], ["0xbfd6d4590ae8bad1"], ["0x3ff9e43e62badd92"], ["0x3fbf9cd34aae5d96"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-b24_4_298_g-1295-2
- =FORECAST.ETS.SEASONALITY([[["0x3ffb9ebf30d266d5"], ["0x3ffb76dea25e66e7"], ["0x3fe8a5c4e83dfb77"], ["0xbff94af0d77278be"], ["0xbfd6d45925edc1c7"], ["0x3ff9e43e7295d114"], ["0x3fbf9cd357b3fd85"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_4[298]-1405-7
- =FORECAST.ETS.SEASONALITY([[["0x3ffb9ebf3c6c559a"], ["0x3ffb76dea6f7ebf1"], ["0x3fe8a5c4f0e7b6bf"], ["0xbff94af0db2e3e14"], ["0xbfd6d4592cb2bbb1"], ["0x3ff9e43e768ebcb2"], ["0x3fbf9cd35af73065"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_4[298]-1404-20
- =FORECAST.ETS.SEASONALITY([[["0x3ffb9ebfcf7f2419"], ["0x3ffb76dee147b920"], ["0x3fe8a5c55eba9f07"], ["0xbff94af10a82dc92"], ["0xbfd6d45982843d1e"], ["0x3ff9e43ea8ea91a1"], ["0x3fbf9ce44b4ae76d"], ["0x | 0x4020000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24_4[298]-1405-6
- =FORECAST.ETS.SEASONALITY([[["0x3ffb9ec074de4a94"], ["0x3ffb76deb86adbcf"], ["0x3fe8a5c511c4b576"], ["0xbff94af0e957f8e4"], ["0xbfd6d4594660cd59"], ["0x3ff9e43e85a0703e"], ["0x3fbf9cd3675786e1"], ["0x | 0x4010000000000000 | 0x4020000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0126
- =FORECAST.ETS.SEASONALITY([[["0x4002db306714643e"], ["0xbff566fef7e82f32"], ["0xbfe3d5023db78114"], ["0xbfda4f8eacb40552"], ["0x3ff06d4a4e7fd62a"], ["0xbffeae6bdc62b035"], ["0x3fe2797e4e3a79c4"], ["0x | 0x4018000000000000 | 0x4008000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0190
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292c69956bad"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x40210000218def41"], ["0x4021800000000000"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2195-5
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292d4b9648a1"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0066
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292d4fc7d6e0"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2190-17
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292d4fc7d715"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2191-17
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292d4fc7d729"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2194-17
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292dc88b9e2c"], ["0x4017000000000000"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2194-13
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292e5a6489dc"], ["0x40170000431bde83"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0091
- =FORECAST.ETS.SEASONALITY([[["0x400c000000000000"], ["0x4011292e5a6489df"], ["0x40170000431bde83"], ["0x4016000000000000"], ["0x401c000000000000"], ["0x4021000000000000"], ["0x4021800000000000"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b24B_50-2189-2
- =FORECAST.ETS.SEASONALITY([[["0xbfaf00dd28547a46"], ["0xbffa4ffbc2f618ee"], ["0xbfdad347c9255bc5"], ["0x3ff9f0c19fae8713"], ["0x3fed2cedcf5c2b60"], ["0x3fe1c8ed5ae1ce79"], ["0xc0060ccfcf48b444"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0071
- =FORECAST.ETS.SEASONALITY([[["0xbfaf00f8e13b0e7c"], ["0xbffa4ffc604faaba"], ["0xbfdad344ee61301f"], ["0x3ff9f0c1611afa59"], ["0x3fed2ced02eac96b"], ["0x3fe1c8e8d863c83e"], ["0xc0060ccfd244d5a4"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2143-14
- =FORECAST.ETS.SEASONALITY([[["0xbfaf00fccf1eba6c"], ["0xbffa4ffc769d0859"], ["0xbfdad34486cdae1e"], ["0x3ff9f0c1583c6c98"], ["0x3fed2cece5f0ac57"], ["0x3fe1c8e834c193f7"], ["0xc0060ccfd2b123c0"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0184
- =FORECAST.ETS.SEASONALITY([[["0xbfaf0103afd9a647"], ["0xbffa4ffc9da6d400"], ["0xbfdad343d1805e9f"], ["0x3ff9f0c148b5ff9e"], ["0x3fed2ceecc16cd6d"], ["0x3fe1c8e71654122b"], ["0xc0060ccfd36eb81f"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2145-4
- =FORECAST.ETS.SEASONALITY([[["0xbfaf010450dbe73c"], ["0xbffa4ffca138b443"], ["0xbfdad343c0ec229a"], ["0x3ff9f0c1474a8f4e"], ["0x3fed2cecae9475d7"], ["0x3fe1c8e6fc22de58"], ["0xc0060ccfd3800e21"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0031
- =FORECAST.ETS.SEASONALITY([[["0xbfaf010450dbe800"], ["0xbffa4ffca138b447"], ["0xbfdad343c0ec2286"], ["0x3ff9f0c1474a8f4c"], ["0x3fed2cecae9475d2"], ["0x3fe1c8e6fc22de38"], ["0xc0060ccfd3800e22"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2144-11
- =FORECAST.ETS.SEASONALITY([[["0xbfaf010c20dfe45b"], ["0xbffa4ffccd90ab3e"], ["0xbfdad342f2fb32b0"], ["0x3ff9f0c242177b40"], ["0x3fed2cec74f6fb79"], ["0x3fe1c8e5b6c85579"], ["0xc0060ccfd457661c"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0116
- =FORECAST.ETS.SEASONALITY([[["0xbfaf010c20dfe51f"], ["0xbffa4ffccd90ab42"], ["0xbfdad342f2fb329c"], ["0x3ff9f0c242177b3e"], ["0x3fed2cec74f6fb73"], ["0x3fe1c8e5b6c85559"], ["0xc0060ccfd457661c"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2144-3
- =FORECAST.ETS.SEASONALITY([[["0xbfaf01151b4bc292"], ["0xbffa4ffd00865dce"], ["0xbfdad33dd4924c8d"], ["0x3ff9f0c12163dec7"], ["0x3fed2cec32c0db51"], ["0x3fe1c8e440e2b526"], ["0xc0060ccfd54edf48"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2144-2
- =FORECAST.ETS.SEASONALITY([[["0xbfaf011593d0648d"], ["0xbffa4ffd03326b71"], ["0xbfdad341f9e75134"], ["0x3ff9f0c12053d45e"], ["0x3fed2cec2f4812fa"], ["0x3fe1c8e42d47bd05"], ["0xc0060ccf4f241c31"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2143-6
- =FORECAST.ETS.SEASONALITY([[["0xbfaf013d22443162"], ["0xbffa4ffde3b7897a"], ["0xbfdad33de72f5e2d"], ["0x3ff9f0c0c709cb53"], ["0x3fed2ceb0b90b67d"], ["0x3fe1c8ddbdf43572"], ["0xc0060ccfd99e2c78"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][100]_t1-2145-15
- =FORECAST.ETS.SEASONALITY([[["0xbfb26e9d645623ee"], ["0x3fdfca99037c6516"], ["0xbfe161f84387c643"], ["0xbfdd7d83d770558f"], ["0x3ff0e317a2a61bd3"], ["0xbfb8d2e74ce19714"], ["0x3fe288807e66f954"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0051
- =FORECAST.ETS.SEASONALITY([[["0xbfb26e9d84a1067a"], ["0x3fdfca98fa31ab78"], ["0xbfe161f84d101550"], ["0xbfdd7d7f9f1d3e2e"], ["0x3ff0e3179f3ca5f4"], ["0xbfb8d2e7587b8b12"], ["0x3fe2888073f86096"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3405-3
- =FORECAST.ETS.SEASONALITY([[["0xbfb26e9fbeb82206"], ["0x3fdfca985627cb93"], ["0xbfe161f8f5592732"], ["0xbfdd7d835ca50095"], ["0x3ff0e3176300a0dd"], ["0xbfb8d2e8254aec4f"], ["0x3fe2887fbbcdd19c"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0061
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea0695d06e1"], ["0x3fdfca98250dd7af"], ["0xbfe161f927b888b8"], ["0xbfdd7d8339dbf160"], ["0x3ff0e31750f8fb1e"], ["0xbfb8d2d79ba17cf4"], ["0x3fe2887f84ad85b4"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3406-5
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea0ca83f34b"], ["0x3fdfca98091972b6"], ["0xbfe161f9446633fd"], ["0xbfdd7d83260e10cb"], ["0x3ff0e31746b52cd9"], ["0xbfb8d2e885803847"], ["0x3fe2887f654b083e"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3404-13
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea1bb81d5b6"], ["0x3fdfca97c3c1902e"], ["0xbfe161f98b89ac58"], ["0xbfdd7d82f4edead4"], ["0x3ff0e3172d3ebd07"], ["0xbfb8d2e8dc144e1e"], ["0x3fe2887f1770f9dd"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3406-12
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea1fdafb63b"], ["0x3fdfca97b0b6af09"], ["0xbfe161f99f12c2a2"], ["0xbfdd7d82e7705b5c"], ["0x3ff0e3172640b2a5"], ["0xbfb8d2e8f3dad3d8"], ["0x3fe2887f020ff1d9"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3402-7
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea1fdafb6ea"], ["0x3fdfca97b0b6aed7"], ["0xbfe161f99f12c2d6"], ["0xbfdd7d82e7705b38"], ["0x3ff0e3172640b293"], ["0xbfb8d2e8f3dad417"], ["0x3fe2887f020ff1a0"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3405-7
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea2a6c364da"], ["0x3fdfca9780102d21"], ["0xbfe161f9d0fbb509"], ["0xbfdd7d82c4f91562"], ["0x3ff0e31714637108"], ["0xbfb8d2e93098e19f"], ["0x3fe2887ecb714239"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3368-13
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea2a6c3650f"], ["0x3fdfca9780102d12"], ["0xbfe161f9d0fbb519"], ["0xbfdd7d82c4f91557"], ["0x3ff0e31714637102"], ["0xbfb8d2e93098e1b2"], ["0x3fe2887ecb714228"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0001
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea3025d2a40"], ["0x3fdfca9765b4b4ce"], ["0xbfe161f9ec05dd71"], ["0xbfdd7d82b24ce79c"], ["0x3ff0e3170ab5caa3"], ["0xbfb8d2e951816c67"], ["0x3fe2887eadd9de4e"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0069
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea3025d2a98"], ["0x3fdfca9765b4b4b4"], ["0xbfe161f9ec05dd8a"], ["0xbfdd7d82b24ce78a"], ["0x3ff0e3170ab5ca9a"], ["0xbfb8d2e951816c86"], ["0x3fe2887eadd9de32"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3406-11
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea3059c251d"], ["0x3fdfca9764c59953"], ["0xbfe161f9ecfb29a5"], ["0xbfdd7d82b1a382f1"], ["0x3ff0e3170a5dfdf9"], ["0xbfb8d2e952abf5e2"], ["0x3fe2887eaccd6c21"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3402-18
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea30de161e6"], ["0x3fdfca97626461ce"], ["0xbfe161f9ef6c26dc"], ["0xbfdd7d82aff3eaf4"], ["0x3ff0e31815edc42b"], ["0xbfb8d2e955a498e0"], ["0x3fe2887eaa21743e"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3403-4
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea3ec68c593"], ["0x3fdfca97225c8168"], ["0xbfe161fa311c6761"], ["0xbfdd7d8282974106"], ["0x3ff0e316f1fb3e5a"], ["0xbfb8d2e9a596a57c"], ["0x3fe2887e623e47c9"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3403-19
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea41030acad"], ["0x3fdfca971810d27d"], ["0xbfe161fa3bac52c4"], ["0xbfdd7d827b4c07b5"], ["0x3ff0e316ee336dcb"], ["0xbfb8d2e9b2716c9b"], ["0x3fe2887e56af3252"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3406-16
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea4272b05da"], ["0x3fdfca9711743a21"], ["0xbfe161fa4274bd1b"], ["0xbfdd7d82769ced7e"], ["0x3ff0e316ebc5e9c8"], ["0xbfb8d2e9bab2b605"], ["0x3fe2887e4f42eb26"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3402-10
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea44a0ffe28"], ["0x3fdfca970769d77d"], ["0xbfe161fa4cc1ab70"], ["0xbfdd7d826f7ff6a8"], ["0x3ff0e316e8161363"], ["0xbfb8d2e9c73bf60f"], ["0x3fe2887e43fd2511"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3405-14
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea44a0ffe80"], ["0x3fdfca970769d764"], ["0xbfe161fa4cc1ab8a"], ["0xbfdd7d826f7ff696"], ["0x3ff0e316e816135a"], ["0xbfb8d2e9c73bf62f"], ["0x3fe2887e43fd24f4"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r23_20_t1-3406-14
- =FORECAST.ETS.SEASONALITY([[["0xbfb26ea819d9d093"], ["0x3fdfca95eea383d4"], ["0xbfe161f953eded9b"], ["0xbfdd7d81a8967838"], ["0x3ff0e31680fc9401"], ["0xbfb8d2eb25cb85ba"], ["0x3fe2887d08c34959"], ["0x | 0x0000000000000000 | 0x4010000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0005
- =FORECAST.ETS.SEASONALITY([[["0xbfb7ba1af1fd54a3"], ["0xbff2c17d100f4d5c"], ["0x3ffa7aee96260c58"], ["0x3ff5321b51ef01a6"], ["0xbfb1851214c5de22"], ["0xbffc2c3f08764a2c"], ["0x3ff54ba15dfb34c5"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][217]_t0-1992-9
- =FORECAST.ETS.SEASONALITY([[["0xbfd0d1d63aeac39e"], ["0xbfe32dc95c57012f"], ["0x3ffdbb8d814211c2"], ["0x3fefdac321c3047e"], ["0xbfa819880fbd01f7"], ["0xbff9ba002a1676ea"], ["0x3ff48bd8e1188229"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_batches[6][217]_t1-2040-13
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a52a441878"], ["0x3ffcb8bbc0d015be"], ["0x3fff1473ecc49512"], ["0xbfe58072f6bcf211"], ["0xbfd0e49889283539"], ["0xbfc23868745e6525"], ["0x4001925ad58bd22a"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0016
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a67f35f021"], ["0x3ffcb8bbc800ee44"], ["0x3fff14742e815589"], ["0xbfe58071a7472a7e"], ["0xbfd0e495dfa61054"], ["0xbfc23865f18bd1ba"], ["0x4001925a7a989dcf"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3246-15
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a6bee8f8a5"], ["0x3ffcb8bbc958dc06"], ["0x3fff14743ac97b61"], ["0xbfe58071689a74db"], ["0xbfd0e49560523890"], ["0xbfc238657972476b"], ["0x4001925a699a9225"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3245-16
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a70df73d14"], ["0x3ffcb8bbcb03b37f"], ["0x3fff14744a079bba"], ["0xbfe580711ad1c0ba"], ["0xbfd0e494c24c4da8"], ["0xbfc23864e464ba3a"], ["0x4001925a5483d576"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3247-13
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a70e4c6188"], ["0x3ffcb8bbcb057f33"], ["0x3fff14744a18064a"], ["0xbfe580711a7dfae7"], ["0xbfd0e494c1a21d1b"], ["0xbfc23864e3c432d8"], ["0x4001925a546d1f10"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3243-8
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a7108f8296"], ["0x3ffcb8bbcb11b610"], ["0x3fff14744a87afa1"], ["0xbfe5807118442aca"], ["0xbfd0e494bd1c80ae"], ["0xbfc23864df804ca2"], ["0x4001925a53d2a22e"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3209-10
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a7108f82b4"], ["0x3ffcb8bbcb11b610"], ["0x3fff14744a87afa7"], ["0xbfe5807118442aac"], ["0xbfd0e494bd1c8072"], ["0xbfc23864df804c68"], ["0x4001925a53d2a226"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3209-8
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a72336d796"], ["0x3ffcb8bbcb766d47"], ["0x3fff14744e206a1e"], ["0xbfe5806eed0ab341"], ["0xbfd0e49497d32cdb"], ["0xbfc23864bc54cff1"], ["0x4001925a4ed8c57b"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3245-3
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a74be70728"], ["0x3ffcb8bbcc521cdf"], ["0x3fff147562683a96"], ["0xbfe58070dde1073b"], ["0xbfd0e494467e71ac"], ["0xbfc238646f9df838"], ["0x4001925a43fe295d"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0086
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a78402d9dd"], ["0x3ffcb8bbcd810ec0"], ["0x3fff147460ca3b1f"], ["0xbfe58070a6ac44f7"], ["0xbfd0e48fa498f16c"], ["0xbfc2386405d43057"], ["0x4001925a35067c0c"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3247-4
- =FORECAST.ETS.SEASONALITY([[["0xbfe211a7d687055d"], ["0x3ffcb8bbcf3e956f"], ["0x3fff147470b32ae6"], ["0xbfe58070557bea0d"], ["0xbfd0e49331661dff"], ["0xbfc238636a4057a6"], ["0x4001925a1f036cd5"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_681_t1-3247-11
- =FORECAST.ETS.SEASONALITY([[["0xbfe6ac6f5fc133d2"], ["0xbf902ec65ded6292"], ["0x3ff7d54e2c6fac49"], ["0x3fb18f178aece242"], ["0xbfd400f55fafd86c"], ["0xbffcd058337a53b7"], ["0x3fca0b385552a90a"], ["0x | 0x4010000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r11_46_t1-2626-4
- =FORECAST.ETS.SEASONALITY([[["0xbfe83d97ec9225a8"], ["0x3fec26975307f7d6"], ["0xbf97a0919de2997e"], ["0x3fef2dae1814792e"], ["0x3fe31205c130f61e"], ["0xbffcb41b52801d2a"], ["0xbfc13350b82fff0a"], ["0x | 0x0000000000000000 | 0x4014000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r14_70_t1-2931-8
- =FORECAST.ETS.SEASONALITY([[["0xbfed70f755d6f26e"], ["0x3ff33622a5f8c4a6"], ["0xc0184ecac2619b34"], ["0xc0049580df42e8a4"], ["0x400aceae6ef6a58d"], ["0xbffdd3c629ac729d"], ["0x3ffc03a098c3c1c8"], ["0x | 0x0000000000000000 | 0x4008000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad2_batches[6][60]_t0-2984-15
- =FORECAST.ETS.SEASONALITY([[["0xbfed70f759eb0152"], ["0x3ff33622a622fcb1"], ["0xc0184ecac3223be3"], ["0xc0049580e12aa18c"], ["0x400aceae6fb96db3"], ["0xbffdd3c62acdbecd"], ["0x3ffc03a09b9ed711"], ["0x | 0x0000000000000000 | 0x4008000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad2_batches[6][60]_t0-2984-13
- =FORECAST.ETS.SEASONALITY([[["0xbfef54b58c96ad94"], ["0x3fe5bb145c838b36"], ["0xbfcca376a54d6b42"], ["0x3feb6a803796ef71"], ["0x3fe057dd867a67dd"], ["0xbffb2d5fc3d12568"], ["0x3fb1a42366d39cf3"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_r14_70_t0-2882-13
- =FORECAST.ETS.SEASONALITY([[["0xbff3721d4a454de8"], ["0xbff2856fbf5ced62"], ["0x3ff4b564c38ec9b4"], ["0x3ff3500674aa9538"], ["0x3fe5ad9e55a50364"], ["0xbfd338936a0c9957"], ["0xbfdb04a4f2f70c3c"], ["0x | 0x4014000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad3_r17_510_t4-3301-15
- =FORECAST.ETS.SEASONALITY([[["0xbffd1aad46a09988"], ["0x3fd383dceb9603d8"], ["0x3fed0c465d37e5fe"], ["0xbff0b67e43fa1421"], ["0x3fcc05ccff1c71e8"], ["0xbfb5c93f3a1b1b10"], ["0xc0007920f207a5bd"], ["0x | 0x4018000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_148-1801-6
- =FORECAST.ETS.SEASONALITY([[["0xbffd1aad622cf776"], ["0x3fd383e1704a6d48"], ["0x3fed0c469533b550"], ["0xbff0b67e5838207e"], ["0x3fcc05cc9f206212"], ["0xbfb5c9401e4e47f9"], ["0xc000792101cece33"], ["0x | 0x4018000000000000 | 0x0000000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_148-1839-1
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe20d0b78b"], ["0xbfd1e60ca37c81cd"], ["0xbffb76bdce71f631"], ["0xbfce1b1175ed2b35"], ["0x3fcc2ccba876f73c"], ["0x3fc5e1fa3ac43d83"], ["0xbfe7f33248e447bc"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1784-0
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe3fb8edb9"], ["0xbfd1e60dbc681cd0"], ["0xbffb76bd279b3831"], ["0xbfce1b0e13c74428"], ["0x3fcc2cce0d5e8963"], ["0x3fc5e1fa315d3281"], ["0xbfe7f3324e8f107f"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0096
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe7d896a46"], ["0xbfd1e60d14527933"], ["0xbffb76bd8b6e8f7d"], ["0xbfce1b07b68aa76e"], ["0x3fcc2ccc9ea59af1"], ["0x3fc5e1fa36fd6a76"], ["0xbfe7f3324b2b0257"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1789-3
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe7d896a4a"], ["0xbfd1e60d14527927"], ["0xbffb76bd8b6e8f84"], ["0xbfce1b07b68aa795"], ["0x3fcc2ccc9ea59ad6"], ["0x3fc5e1fa36fd6a76"], ["0xbfe7f3324b2b0257"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1788-3
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe88df3c6b"], ["0xbfd1e60cf57fe5e3"], ["0xbffb76bd9dbcc7c1"], ["0xbfce1b10790f18d1"], ["0x3fcc2ccc5b6627e8"], ["0x3fc5e1fa38058437"], ["0xbfe7f3324a8bd446"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0166
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe9552b0ac"], ["0xbfd1e608a1e6ba29"], ["0xbffb76bdb1d846aa"], ["0xbfce1b10e17273a6"], ["0x3fcc2ccc118825f2"], ["0x3fc5e1fa39279cf5"], ["0xbfe7f33249dcfb15"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1789-1
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe9e8ed35c"], ["0xbfd1e60cba881f52"], ["0xbffb76bdc0c22cc6"], ["0xbfce1b112edf2bb4"], ["0x3fcc2ccbdabe9740"], ["0x3fc5e1fa39fec723"], ["0xbfe7f332495b4bb1"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:lt1/bank-rows/FORECAST.ETS.SEASONALITY-lt1-ig1-reask.json lt1-ets-0034
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe9e8ed35d"], ["0xbfd1e60cba881f50"], ["0xbffb76bdc0c22cc7"], ["0xbfce1b112edf2bb4"], ["0x3fcc2ccbdabe973c"], ["0x3fc5e1fa39fec723"], ["0xbfe7f332495b4bb1"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1750-7
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe9e8ed35e"], ["0xbfd1e60cba881f4c"], ["0xbffb76bdc0c22cc9"], ["0xbfce1b112edf2bc4"], ["0x3fcc2ccbdabe9734"], ["0x3fc5e1fa39fec723"], ["0xbfe7f332495b4bb1"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1750-8
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebe9e8ed360"], ["0xbfd1e60cba881f48"], ["0xbffb76bdc0c22ccc"], ["0xbfce1b112edf2bcc"], ["0x3fcc2ccbdabe972c"], ["0x3fc5e1fa39fec723"], ["0xbfe7f332495b4bb1"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1750-9
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebea142254d"], ["0xbfd1e60cb3304c52"], ["0xbffb76bdc51e9aac"], ["0xbfce1b1145832443"], ["0x3fcc2ccbcab93d6b"], ["0x3fc5e1fa3a3db242"], ["0xbfe7f33249355f88"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1787-9
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebeb2e9b3a0"], ["0xbfd1e60c832ecf00"], ["0xbffb76bde1a157cc"], ["0xbfce1b11d986bab6"], ["0x3fcc2ccb61fc5b1b"], ["0x3fc5e1fa3bd907bf"], ["0xbfe7f332483d73ba"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1786-8
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebeb54d6ee9"], ["0xbfd1e60c7caf665b"], ["0xbffb76bde57d3e30"], ["0xbfce1b11ed8f6fe2"], ["0x3fcc2ccb53cf2cab"], ["0x3fc5e1fa3c10b488"], ["0xbfe7f332481be539"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1788-14
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebef35e8278"], ["0xbfd1e60bd3ea2113"], ["0xbffb76be49b8e442"], ["0xbfce1b13f5ec27a7"], ["0x3fcc2cc9e3970e0a"], ["0x3fc5e202a5329dba"], ["0xbfe7f33244b44c0a"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1789-5
- =FORECAST.ETS.SEASONALITY([[["0xc0059ebefaab86ae"], ["0xbfd1e60bc00fef86"], ["0xbffb76be558335ff"], ["0xbfce1b143321d609"], ["0x3fcc2cc9b846dbe8"], ["0x3fc5e1fa4260e7bb"], ["0xbfe7f332444dc592"], ["0x | 0x0000000000000000 | 0x4018000000000000 | bank:ig1/bank-rows/FORECAST.ETS.SEASONALITY.json ig1-grad_b18_127-1789-11

## FORECAST.ETS.STAT (1)
- =FORECAST.ETS.STAT(VSTACK(A1:A8,A1),VSTACK(9,8,7,6,C7,4,3,2,1),8) | error:Div0 | fault:NotModeled:Evaluation(Function(NotHeld { id: FunctionId(103.62), owner: "dc-j9k" })) | fx-fn-pe5-2

## FREQUENCY (2)
- =FREQUENCY(B1:B4,OFFSET(B1,{0;1},0)) | error:Value | 1.0 spills 1.0 ; 1.0 ; 2.0 | B26-aggregate
- =FREQUENCY(,{3;1;3}) | error:Value | 0.0 spills 0.0 ; 0.0 ; 0.0 ; 0.0 | B26-aggregate

## GAMMA.DIST (3)
- =GAMMA.DIST(0,1.5,E4,FALSE) | error:Div0 | 0.0 | B23-arrays
- =IF(E1,1,2)*0+IFERROR((GAMMA.DIST(1,2,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.54), argument: No | flag-324
- =GAMMA.DIST(0,2,B5,FALSE) | error:Div0 | 0.0 | fx-fn-6x5-3

## GAMMA.INV (11)
- =GAMMA.INV(B1,2,A2) | error:Value | error:Num | flag-400
- =GAMMA.INV(B1,A4,1) | error:Div0 | error:Num | flag-400
- =GAMMA.INV(0.5,B1,A2) | error:Value | error:Num | flag-400
- =GAMMA.INV(A1,2,"bad") | error:Value | error:Num | flag-447
- =GAMMA.INV(A1,1/0,1) | error:Div0 | error:Num | flag-447
- =GAMMA.INV(A1,A3,1) | error:Div0 | error:Num | flag-447
- =GAMMA.INV(A1,2,NA()) | error:NA | error:Num | flag-447
- =GAMMA.INV(0.5,A1,"bad") | error:Value | error:Num | flag-447
- =GAMMA.INV(0.5,A1,NA()) | error:NA | error:Num | flag-447
- =GAMMA.INV(0,A1,1) | 0.0 | error:Num | flag-447
- =GAMMA.INV(0,2,A1) | 0.0 | error:Num | flag-447

## GAMMADIST (1)
- =IF(E1,1,2)*0+IFERROR((GAMMADIST(1,2,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.55), argument: No | flag-324

## GAMMAINV (8)
- =GAMMAINV(B1,2,A2) | error:Value | error:Num | flag-400
- =GAMMAINV(B1,A5,1) | error:NA | error:Num | flag-400
- =GAMMAINV(0.5,B1,A4) | error:Div0 | error:Num | flag-400
- =GAMMAINV(A1,2,"bad") | error:Value | error:Num | flag-447
- =GAMMAINV(A1,1/0,1) | error:Div0 | error:Num | flag-447
- =GAMMAINV(0.5,A1,"bad") | error:Value | error:Num | flag-447
- =GAMMAINV(0,A1,1) | 0.0 | error:Num | flag-447
- =GAMMAINV(0,2,A1) | 0.0 | error:Num | flag-447

## GEOMEAN (16)
- =GEOMEAN(IF(SEQUENCE(1025)=1,1,2)) | 1.9986479748954993 | 1.998647974895499 | S17-descriptive-statistics
- =GEOMEAN(IF(SEQUENCE(2400)>0,0.7)) | error:Num | 0.7 | flag-401
- =GEOMEAN(IF(SEQUENCE(2400)>0,1.5)) | error:Num | 1.5 | flag-402
- =GEOMEAN(IF(SEQUENCE(4100)<=1023,2,1)) | 1.1888050875788547 | 1.1888050875788545 | flag-404
- =GEOMEAN(IF(SEQUENCE(1026)=1,1,2)) | 1.99864929221368 | 1.9986492922136803 | flag-407
- =GEOMEAN(-B1,1) | error:Num | 1.414213562373095e154 | fx-fn-230-3
- =GEOMEAN(VSTACK(B1,1,2)) | error:Num | 7.368062997280774e102 | overflow
- =GEOMEAN(C1:C3) | error:Num | 7.368062997280774e102 | overflow
- =GEOMEAN(VSTACK(B1,"x",2)) | error:Num | 2e154 | overflow
- =GEOMEAN(ROUND(8E+307*2,-308),1) | error:Num | 1.414213562373095e154 | overflow
- =GEOMEAN(B1) | error:Num | fault:NotModeled:Result(CalcValue { core: Number(inf), callable: None }) | saved:functions/overflow-pairs 0027
- =GEOMEAN(B1,B1) | error:Num | fault:NotModeled:Result(CalcValue { core: Number(inf), callable: None }) | saved:functions/overflow-pairs 0028
- =GEOMEAN(C1:C3) | error:Num | 0x554a514850d28a6c | saved:functions/overflow-readers 0127
- =GEOMEAN(ROUND(8E+307*2,-308),1) | error:Num | 0x5ff0e0551a9edea1 | saved:functions/overflow-readers 0132
- =GEOMEAN(VSTACK(B1,1,2)) | error:Num | 0x554a514850d28a6c | saved:functions/overflow-readers 0126
- =GEOMEAN(VSTACK(B1,"x",2)) | error:Num | 0x5ff7dddf6b095ff1 | saved:functions/overflow-readers 0128

## GROUPBY (11)
- =GROUPBY(K1,1,SUM) | error:Value | error:NA spills error:NA | 1.0 ; text:Total | 1.0 | fx-fn-d2z-10
- =GROUPBY(A1,1,SUM) | error:Value | error:NA spills error:NA | 1.0 ; text:Total | 1.0 | fx-fn-d2z-11
- =GROUPBY(A1,1,SUM,0,0) | error:Value | error:NA spills error:NA | 1.0 | fx-fn-d2z-11
- =GROUPBY(A1,1,SUM,0,1) | error:Value | error:NA spills error:NA | 1.0 ; text:Total | 1.0 | fx-fn-d2z-11
- =GROUPBY(A1,B1,SUM,0,0) | error:Value | error:NA spills error:NA | 1.0 | fx-fn-d2z-11
- =GROUPBY(A2,A1,SUM,0,0) | error:NA | 5.0 spills 5.0 | error:NA | fx-fn-d2z-11
- =GROUPBY(A3:A4,B3:B4,SUM,3,0) | error:Value | text:a spills text:a | 3.0 ; error:Div0 | 4.0 | fx-fn-d2z-11
- =GROUPBY(A2:A3,B2:B3,SUM,0,0,,A1,2) | error:NA | error:Value | fx-fn-d2z-11
- =GROUPBY(A2:A3,B2:B3,SUM,0,0,0,A1) | error:NA | error:Value | fx-fn-d2z-11
- =GROUPBY(A2:A3,B2:B3,SUM,7,0,,A1) | error:NA | error:Value | fx-fn-d2z-11
- =GROUPBY(A2:A3,B2:B4,SUM,0,0,,A1) | error:NA | error:Value | fx-fn-d2z-11

## GROWTH (5)
- =GROWTH({-1;"b";3},{1;2;3},4) | error:Num | error:Value | fx-fn-i217-2
- =GROWTH(A1:A3,{1;2;3},4,ROUND(8E+307*2,-308)) | error:Num | 5.903836027749966 | fx-fn-z9l-4
- =GROWTH({1;2;4},{1;2;3},LAMBDA(x,x)) | error:Value | error:Calc | saved:functions/arguments 0125
- =GROWTH({1;2;4},LAMBDA(x,x)) | error:Ref | error:Calc | saved:functions/arguments 0126
- =GROWTH({1;2;3},{1;2},LAMBDA(x,x)) | error:Ref | error:Calc | saved:functions/stats-review-follow-up 0070

## IMARGUMENT (1)
- =IMARGUMENT(["2/5 "]) | 0x0000000000000000 | fault:NotImplemented | bank:sweep/bank-rows/IMARGUMENT-5466855524163679748-00000001-0000.json sweep-IMARGUMENT-00001

## IMCOS (2)
- =IMCOS(["5/4"]) | text:-0.656604326206134 | fault:NotImplemented | bank:sweep/bank-rows/IMCOS-12338239695015750394-00000001-0000.json sweep-IMCOS-00001
- =IMCOS(["text:5/4"]) | text:-0.656604326206134 | error:Num | bank:fc6/bank-rows/IMCOS-fc6-0001.json fc6-IMCOS-00000

## IMLOG10 (1)
- =IMLOG10(["44/2"]) | text:4.20690679293086 | fault:NotImplemented | bank:sweep/bank-rows/IMLOG10-16597557379186130481-00000001-0000.json sweep-IMLOG10-00001

## IMREAL (2)
- =IMREAL(["2/4 "]) | 0x40e67d2000000000 | fault:NotImplemented | bank:sweep/bank-rows/IMREAL-5015729054202272962-00000001-0000.json sweep-IMREAL-00001
- =IMREAL(["text:2/4 "]) | 0x40e67d2000000000 | error:Num | bank:fc6/bank-rows/IMREAL-fc6-0001.json fc6-IMREAL-00000

## IMSUM (3)
- =IMSUM(GROUPBY({1;2},{3;4},LAMBDA(x,x),0,0)) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(105.54), argument: So | fx-fn-kp7-12
- =IMSUM(GROUPBY({1;2},{"3i";"4i"},LAMBDA(x,x),0,0)) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(105.54), argument: So | fx-fn-kp7-12
- =IMSUM(["1e-300", "1", null, "-j", "1", "134217728", "5 /4", "1e-300"]) | text:134263876-j | fault:NotImplemented | bank:sweep/bank-rows/IMSUM-8101551303539618491-00000001-0000.json sweep-IMSUM-00001

## IMTAN (2)
- =IMTAN(["4/5"]) | text:106.853080228628 | fault:NotImplemented | bank:sweep/bank-rows/IMTAN-17202000799894564683-00000001-0000.json sweep-IMTAN-00001
- =IMTAN(["text:4/5"]) | text:106.853080228628 | error:Num | bank:fc6/bank-rows/IMTAN-fc6-0001.json fc6-IMTAN-00000

## INDEX (21)
- =INDEX({10,1;20,2;30,3;40,4},COUNT(TRANSPOSE(INDEX(GROUPBY({"r";"s"},{1;2},LAMBDA(x,{4,8,6}),0,0),1,2))),2) | 3.0 | 1.0 | B10-aggregate
- =INDEX(RANDARRAY(1,16385,7,7),1,16385) | 7.0 | error:Spill | flag-433
- =INDEX(HSTACK(D1,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D2,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D3,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D4,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D5,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D6,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D7,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(HSTACK(D8,1),1,2)+ROUND(5,0) | error:Num | 6.0 | fx-fn-93f-2
- =INDEX(EXPAND("x",1,2,TEXTSPLIT("123",",")),1,2) | error:Value | text:123 | fx-fn-9ppi-2
- =INDEX(TEXTSPLIT("a,b;c",",",";",FALSE,0,TEXTSPLIT("p",",")),2,2) | error:Value | text:p | fx-fn-jnb7-1
- =INDEX(EXPAND({1},2,2,TEXTSPLIT("p",",")),2,2) | error:Value | text:p | fx-fn-jnb7-1
- =INDEX(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2)),2+0,1) | 1.0 | error:Ref | fx-fn-oop-3
- =INDEX(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2)),B2,1) | 1.0 | error:Ref | fx-fn-oop-3
- =INDEX(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2)),2,B1) | 1.0 | error:Ref | fx-fn-oop-3
- =INDEX({10,1;20,2;30,3;40,4},COUNT(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))),1) | 30.0 | 10.0 | fx-fn-oop-3
- =INDEX(INDIRECT("A1:B"&COUNT(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2)))),2) | 1.0 | error:Ref | fx-fn-oop-3
- =INDEX({10;20;30;40;50;60},COUNT(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))),1) | 30.0 | 10.0 | fx-fn-x02-2
- =INDEX(LOGEST(A1:A3,{1;2;3},ROUND(8E+307*2,-308)),1,1) | error:Num | 1.558775502054779 | fx-fn-z9l-6
- =N(INDEX("a",0)) | error:Value | 0x0000000000000000 | saved:functions/lookup-r9-q2 0002

## INFO (5)
- =INFO("NUMFILE") | 4.0 | 1.0 | B18-bonds
- =INFO("numfile")-SHEETS() | 3.0 | 0.0 | B24-cube-functions
- =INFO("numfile") | 4.0 | 1.0 | S18-information-logic-and-dates
- =INFO("numfile") | 0x4010000000000000 | 0x3ff0000000000000 | saved:functions/money-r14-n18 0012

## JIS
- left out by the owner

## LAMBDA (1)
- =LAMBDA(y,y)(OFFSET(A1,COUNT(TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))),0)) | 40.0 | error:Value | fx-fn-x02-2

## LEN (2)
- =LEN(["\ud83d\ude00"]) | 0x3ff0000000000000 | 0x4000000000000000 | bank:gt2/bank-rows/LEN.json gt2-len-emoji-1
- =LEN(["\ud83d\ude00\ud83d\ude00\ud83d\ude00"]) | 0x4008000000000000 | 0x4018000000000000 | bank:gt2/bank-rows/LEN.json gt2-len-emoji-3

## LET (43)
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))&","&ROWS(IFERROR(t,0))&","&COLUMNS(TRANSPOSE(t))) | text:3,3,3 | text:1,3,3 | B01-aggregate
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))&","&ROWS(IFERROR(t,0))&","&COLUMNS(TRANSPOSE(t))) | text:3,3,3 | text:1,3,3 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))&","&ROWS(IFERROR(t,0))) | text:3,3 | text:1,3 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(IFERROR(t,0))&","&ROWS(N(t))) | text:3,3 | text:3,1 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))&","&COLUMNS(TRANSPOSE(t))) | text:3,3 | text:1,3 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),COLUMNS(TRANSPOSE(t))&","&ROWS(N(t))) | text:3,3 | text:3,1 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))+COLUMNS(TRANSPOSE(t))*10) | 33.0 | 31.0 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),ROWS(N(t))+ROWS(IFERROR(t,0))*10) | 33.0 | 31.0 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),CONCAT(ROWS(N(t)),",",ROWS(IFERROR(t,0)))) | text:3,3 | text:1,3 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),x,COLUMNS(TRANSPOSE(t)),ROWS(N(t))) | 3.0 | 1.0 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),x,ROWS(IFERROR(t,0)),ROWS(N(t))) | 3.0 | 1.0 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"p";"q"},{2;4},LAMBDA(x,{9,3,7}),0,0),1,2)),SUM(N(t))&","&ROWS(N(t))) | text:19,3 | text:19,1 | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(SCAN(t,{1;2},LAMBDA(a,v,a)))) | 12.0 | error:Calc | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(MAP({1;2},LAMBDA(v,IF(TRUE,t))))) | 12.0 | error:Calc | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(MAKEARRAY(2,1,LAMBDA(r,c,t)))) | 12.0 | error:Calc | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{8,2,7}),0,0),1,2)),ROWS(FILTER(t,LAMBDA(z,IFERROR(z,0))({1;0;1})))) | 2.0 | error:Value | fx-fn-82m-3
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{8,2,7}),0,0),1,2)),ROWS(FILTER(t,LAMBDA(z,IFERROR({1;0;1},0))(1)))) | 2.0 | error:Value | fx-fn-82m-3
- =LET(s,POWER(2,-1022)-1.5*POWER(2,-1022),IF(ROUND(8E+307*2,-308),1,2)*0+COTH(s)) | -1.0 | 1.0 | fx-fn-nfx7-4
- =LET(s,POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)),IF(ROUND(8E+307*2,-308),1,2)*0+COTH(s)) | -1.0 | 1.0 | fx-fn-nfx7-4
- =LET(x,E1,ABS(E2)=x) | error:Num | logical:True | fx-fn-u6l-2
- =LET(x,ABS(E2),x=E1) | error:Num | logical:True | fx-fn-u6l-2
- =LET(x,TEXTSPLIT("p",","),EXPAND({1},2,2,x)) | error:Value | 1.0 spills 1.0 | text:p ; text:p | text:p | fx-fn-wq3t-1
- =LET(B2,5,C3) | 0x0000000000000000 | 0x0000000000000000 | saved:functions/money-r14-nm3 0008
- =LET(B2,5,C) | 0x0000000000000000 | 0x0000000000000000 | saved:functions/money-r14-nm4 0008
- =LET(a,1,b1,2,a+b1+C1) | 0x4018000000000000 | 0x4018000000000000 | saved:functions/money-r14-nm4 0031
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{7,2,6,1}),0,0),1,2)),ROWS(LAMBDA(v,IFERROR(v,0))(t))) | 0x4010000000000000 | 0x3ff0000000000000 | saved:functions/whole-r11-handed-on 0011
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{7,2,6,1}),0,0),1,2)),SUM(LAMBDA(v,IFERROR(v,0))(t))) | 0x4030000000000000 | 0x401c000000000000 | saved:functions/whole-r11-handed-on 0012
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{7,2,6,1}),0,0),1,2)),ROWS(LAMBDA(v,IFERROR(v,0))(TAKE(t,-2)))) | 0x4000000000000000 | 0x3ff0000000000000 | saved:functions/whole-r11-handed-on 0015
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,3,7,2}),0,0),1,2)),ROWS(LAMBDA(v,IFNA(v,0))(t))) | 0x4010000000000000 | 0x3ff0000000000000 | saved:functions/whole-r11-lambda-call-fresh2 0015
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(SCAN(0,{1;2;3},LAMBDA(a,v,t)))) | 0x4032000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0000
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),COUNT(SCAN(0,{1;2;3},LAMBDA(a,v,t)))) | 0x4008000000000000 | 0x0000000000000000 | saved:functions/whole-r15-helper-cells 0001
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),ROWS(INDEX(SCAN(0,{1;2;3},LAMBDA(a,v,t)),2))) | 0x3ff0000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0003
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(MAP({1;2},LAMBDA(v,t)))) | 0x4028000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0005
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(BYROW({1;2},LAMBDA(r,t)))) | 0x4028000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0006
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),TYPE(SCAN(0,{1},LAMBDA(a,v,t)))) | 0x4050000000000000 | 0x4030000000000000 | saved:functions/whole-r15-helper-cells 0009
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),MAX(SCAN(0,{1;2},LAMBDA(a,v,t)))) | 0x4018000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0012
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(SCAN(0,{1;2},LAMBDA(a,v,TAKE(t,2))))) | 0x4028000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0013
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),CONCAT(MAP({1;2},LAMBDA(v,t)))) | text:66 | error:Calc | saved:functions/whole-r15-helper-cells 0015
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),ROWS(MAP({1;2;3},LAMBDA(v,t)))) | 0x4008000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0016
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(MAP({1;2},LAMBDA(v,SORT(t))))) | 0x4028000000000000 | error:Calc | saved:functions/whole-r15-helper-cells 0019
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),SUM(SCAN(0,{1;2},LAMBDA(a,v,t)))) | 0x4028000000000000 | error:Calc | saved:functions/whole-r15-reduce-helpers 0017
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{3,9,2,7,5}),0,0),1,2)),ROWS(SCAN(0,{1},LAMBDA(a,v,t)))) | 0x3ff0000000000000 | error:Calc | saved:functions/whole-r15-reduce-made 0017
- =LET(t,TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)),COUNTA(BYCOL({1,2},LAMBDA(c,t)))) | 0x4000000000000000 | 0x3ff0000000000000 | saved:functions/whole-r15-helper-cells 0018

## LINEST (5)
- =IFERROR(LINEST(A1:A3,{1;2;3},LAMBDA(x,x),ROUND(8E+307*2,-308)),0)*0+ROUND(5,0) | error:Num | 5.0 | fx-fn-z9l-4
- =IFERROR(LINEST(#N/A,{1;2;3},LAMBDA(x,x),ROUND(8E+307*2,-308)),0)*0+ROUND(5,0) | error:Num | 5.0 | fx-fn-z9l-6
- =LINEST(SEQUENCE(66),SEQUENCE(66,64)) | 0.0 | 0.0 spills 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0 | overflow
- =LINEST(SEQUENCE(66),SEQUENCE(66,65),B4) | 0x3f8f81f81f81f804 | 0x3f8f81f81f81f804 | saved:functions/stats-r11-s06b 0031
- =LINEST(SEQUENCE(66),SEQUENCE(66,65),Z9) | 0x3f8f81f81f81f804 | 0x3f8f81f81f81f804 | saved:functions/stats-r11-s06b 0033

## LOGEST (7)
- =LOGEST(A1:A3,{1;2;3},ROUND(8E+307*2,-308)) | error:Num | 1.558775502054779 spills 1.558775502054779 | 1.0 | 06-regression-and-matrices
- =LOGEST({-1;"b";3},{1;2;3}) | error:Num | error:Value | B28-distributions
- =LOGEST({0;"b";3},{1;2;3}) | error:Num | error:Value | B28-distributions
- =LOGEST({1;-1;"b"},{1;2;3}) | error:Num | error:Value | B28-distributions
- =LOGEST({1,-1;"b",4},{1,2;3,4}) | error:Num | error:Value | fx-fn-i217-2
- =LOGEST(VSTACK(A1,"b",3),{1;2;3}) | error:Num | error:Value | fx-fn-i217-2
- =LOGEST(VSTACK(1,A1,"b"),{1;2;3}) | error:Num | error:Value | fx-fn-i217-2

## LOGINV (1)
- =LOGINV(A1,0,NA()) | error:NA | error:Num | fx-fn-9ir-4

## LOGNORM.INV (1)
- =LOGNORM.INV(A1,0,"bad") | error:Value | error:Num | fx-fn-9ir-4

## MAP (2)
- =MAP({1,2},TEXTSPLIT("p",","),LAMBDA(x,y,x&y)) | text:1p spills text:1p | error:NA | error:Value | fx-fn-wq3t-1
- =MAP({1,2},TEXTSPLIT("p,",",",,TRUE),LAMBDA(x,y,x&y)) | text:1p spills text:1p | error:NA | error:Value | fx-fn-wq3t-1

## MAX (3)
- =MAX(TEXTSPLIT("123",",")) | 0.0 | 123.0 | B29-aggregate
- =IF(B2,1,2)*0+IFERROR((MAX("x",#N/A)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | fx-fn-9ppi-2
- =IF(B2,1,2)*0+IFERROR(MAX("x",#N/A)*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | fx-fn-c50-2

## MDETERM (22)
- =MDETERM(B2) | error:Num | NaN | fx-fn-93f-1
- =MDETERM(D1) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D2) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D3) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D4) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D5) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D6) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D7) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(D8) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(VSTACK(D1)) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(VSTACK(D2)) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(VSTACK(D3)) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(VSTACK(D4)) | error:Num | NaN | fx-fn-93f-2
- =MDETERM(VSTACK(E2)) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(E2) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(A2) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(C2) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(VSTACK(ABS(A2))) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(B5) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(C3) | error:Num | NaN | fx-fn-u6l-1
- =MDETERM(VSTACK(IF(TRUE,A1))) | error:Num | 0x7ff1ccf385ebc8a0 | saved:functions/stats-r13-ov1 0013
- =MDETERM(VSTACK(N(A1))) | error:Num | 0x7ff1ccf385ebc8a0 | saved:functions/stats-r13-ov1 0014

## N (19)
- =N(C1)*2^1022 | error:Num | 0.0625 | S27-logic-and-information
- =N(C2)*2^1022 | error:Num | 0.03125 | S27-logic-and-information
- =N(C3)*2^1022 | error:Num | -2.220446049250313e-16 | S27-logic-and-information
- =N(C4)*2^1022 | error:Num | 2.220446049250313e-16 | S27-logic-and-information
- =N(D1)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D2)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D3)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D5)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D7)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D9)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(D10)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =N(E1)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E2)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E3)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E5)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E6)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E8)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N(E9)*2^1022 | error:Num | 0.0625 | fx-fn-3jg-2
- =N($C$4)*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2

## NORM.DIST (1)
- =NORM.DIST(A1,0,1,"bad") | error:Value | error:Num | fx-fn-9ir-4

## NORM.INV (1)
- =NORM.INV(A1,0,NA()) | error:NA | error:Num | fx-fn-9ir-4

## NORM.S.DIST (2)
- =NORM.S.DIST(A1,1/0) | error:Div0 | error:Num | fx-fn-9ir-4
- =NORM.S.DIST(A1,"bad") | error:Value | error:Num | fx-fn-9ir-4

## NORMDIST (1)
- =NORMDIST(A1,0,1,1/0) | error:Div0 | error:Num | fx-fn-9ir-4

## NORMINV (1)
- =NORMINV(A1,0,"bad") | error:Value | error:Num | fx-fn-9ir-4

## NUMBERVALUE (68)
- =NUMBERVALUE(["+12.34", ","]) | 0x4093480000000000 | 0x4028ae147ae147ae | bank:sweep/bank-rows/NUMBERVALUE-10813008863139956106-00000001-0001.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE([",", "123"]) | 0x0000000000000000 | error:Value | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0002.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["-12.34", ","]) | 0xc093480000000000 | 0xc028ae147ae147ae | bank:sweep/bank-rows/NUMBERVALUE-10813008863139956106-00000001-0000.json sweep-NUMBERVALUE-00006
- =NUMBERVALUE(["-45.67", ","]) | 0xc0b1d70000000000 | 0xc046d5c28f5c28f6 | bank:sweep/bank-rows/NUMBERVALUE-10813008863139956106-00000001-0003.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["0,5 3", "Hello World"]) | 0x404a800000000000 | error:Value | bank:sweep/bank-rows/NUMBERVALUE-1463556884629899706-00000001-0004.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["1 234.5", ","]) | 0x40c81c8000000000 | 0x40934a0000000000 | bank:sweep/bank-rows/NUMBERVALUE-12974050400873627647-00000001-0003.json sweep-NUMBERVALUE-00011
- =NUMBERVALUE(["1-1", ",b1aY5aY_/1", "e"]) | 0x40e678e000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-10689531207480383959-00000001-0002.json sweep-NUMBERVALUE-00006
- =NUMBERVALUE(["1/3", "  padded  ", "."]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-17518915281638520576-00000001-0002.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1/3", "  padded  ", "a Z"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-9739311421456997768-00000001-0002.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1/3", " ", "abc"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-17950288514350636717-00000001-0002.json sweep-NUMBERVALUE-00012
- =NUMBERVALUE(["1/3", " ", "e"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-16992182566401091947-00000001-0004.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["1/3", " "]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-15588191565489263481-00000001-0002.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["1/3", "%"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14925688642241762450-00000001-0000.json sweep-NUMBERVALUE-00001
- =NUMBERVALUE(["1/3", ",", "."]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-13755639210710018427-00000001-0001.json sweep-NUMBERVALUE-00004
- =NUMBERVALUE(["1/3", ","]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-10523046111903619682-00000001-0001.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1/3", "-45.67", "a"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0003.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["1/3", "-45.67"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-579203445611843074-00000001-0001.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["1/3", ".", "  padded  "]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-15188128999748848417-00000001-0004.json sweep-NUMBERVALUE-00014
- =NUMBERVALUE(["1/3", "."]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-17518915281638520576-00000001-0003.json sweep-NUMBERVALUE-00012
- =NUMBERVALUE(["1/3", ".0,  _4_3 ", "\u00a0"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-17950288514350636717-00000001-0002.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["1/3", "4 X 1Xc"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-8514501249271575387-00000001-0003.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["1/3", "Hello World"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-2352480967853217447-00000001-0000.json sweep-NUMBERVALUE-00001
- =NUMBERVALUE(["1/3", "Z ", "caf\u00e9"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-8607716969996484488-00000001-0001.json sweep-NUMBERVALUE-00006
- =NUMBERVALUE(["1/3", "a", "-45.67"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-8514501249271575387-00000001-0002.json sweep-NUMBERVALUE-00011
- =NUMBERVALUE(["1/3", "a", "5X-b,.43115"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-4413457995711246305-00000001-0000.json sweep-NUMBERVALUE-00002
- =NUMBERVALUE(["1/3", "a"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-1463556884629899706-00000001-0000.json sweep-NUMBERVALUE-00004
- =NUMBERVALUE(["1/3", "abc", " "]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-13755639210710018427-00000001-0001.json sweep-NUMBERVALUE-00002
- =NUMBERVALUE(["1/3", "abc", "."]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0001.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1/3", "abc"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0001.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1/3", "b0.5"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-12974050400873627647-00000001-0001.json sweep-NUMBERVALUE-00003
- =NUMBERVALUE(["1/3", "caf\u00e9", " "]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-4740706805179521602-00000001-0002.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["1/3", "caf\u00e9"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-579203445611843074-00000001-0002.json sweep-NUMBERVALUE-00008
- =NUMBERVALUE(["1/3"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-10689531207480383959-00000001-0001.json sweep-NUMBERVALUE-00002
- =NUMBERVALUE(["1e-3", "Hello World", "e"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-15188128999748848417-00000001-0002.json sweep-NUMBERVALUE-00011
- =NUMBERVALUE(["1e-3", "ZZ-aY032X", "e"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-10813008863139956106-00000001-0001.json sweep-NUMBERVALUE-00010
- =NUMBERVALUE(["1e-3", "caf\u00e9", "e"]) | 0x40e6792000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-579203445611843074-00000001-0001.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1e3,0", "  padded  "]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0002.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["1e3,0", " 4Y/X"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0002.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["1e3,0", "%"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-13755639210710018427-00000001-0001.json sweep-NUMBERVALUE-00005
- =NUMBERVALUE(["1e3,0", "-5-Z-"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0001.json sweep-NUMBERVALUE-00004
- =NUMBERVALUE(["1e3,0", "Hello World"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-13755639210710018427-00000001-0002.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["1e3,0", "X/Z,-c-"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-13755639210710018427-00000001-0004.json sweep-NUMBERVALUE-00010
- =NUMBERVALUE(["1e3,0", "caf\u00e9"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-1463556884629899706-00000001-0003.json sweep-NUMBERVALUE-00010
- =NUMBERVALUE(["1e3,0"]) | 0x46293e5939a08cea | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0004.json sweep-NUMBERVALUE-00015
- =NUMBERVALUE(["2.500,27", "  padded  "]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-18156113407533431034-00000001-0001.json sweep-NUMBERVALUE-00003
- =NUMBERVALUE(["2.500,27", " "]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-10813008863139956106-00000001-0003.json sweep-NUMBERVALUE-00014
- =NUMBERVALUE(["2.500,27", "-45.67"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-16992182566401091947-00000001-0003.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["2.500,27", "123"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0001.json sweep-NUMBERVALUE-00004
- =NUMBERVALUE(["2.500,27", "4-3_"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-7937416749663776289-00000001-0005.json sweep-NUMBERVALUE-00011
- =NUMBERVALUE(["2.500,27", "41/b55Za_,0"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0001.json sweep-NUMBERVALUE-00003
- =NUMBERVALUE(["2.500,27", "44Ybcc0.Y"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-14925688642241762450-00000001-0001.json sweep-NUMBERVALUE-00009
- =NUMBERVALUE(["2.500,27", "Hello World"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0003.json sweep-NUMBERVALUE-00011
- =NUMBERVALUE(["2.500,27", "Y.X3 "]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-8514501249271575387-00000001-0002.json sweep-NUMBERVALUE-00008
- =NUMBERVALUE(["2.500,27", "Z3_b---"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-16992182566401091947-00000001-0001.json sweep-NUMBERVALUE-00003
- =NUMBERVALUE(["2.500,27", "a"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-1463556884629899706-00000001-0000.json sweep-NUMBERVALUE-00002
- =NUMBERVALUE(["2.500,27", "abc"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-4740706805179521602-00000001-0001.json sweep-NUMBERVALUE-00006
- =NUMBERVALUE(["2.500,27", "bXZ.X1Y25-4"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-18156113407533431034-00000001-0002.json sweep-NUMBERVALUE-00007
- =NUMBERVALUE(["2.500,27", "c12-.aYaY22"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-12974050400873627647-00000001-0003.json sweep-NUMBERVALUE-00012
- =NUMBERVALUE(["2.500,27", "c25"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-14011763753611399045-00000001-0001.json sweep-NUMBERVALUE-00006
- =NUMBERVALUE(["2.500,27", "caf\u00e9"]) | 0x4004008d8ec95bff | error:Value | bank:sweep/bank-rows/NUMBERVALUE-14925688642241762450-00000001-0004.json sweep-NUMBERVALUE-00014
- =NUMBERVALUE(["2/24", " "]) | 0x40e67fa000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-18331534729576813099-00000001-0003.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["3,", "/a"]) | 0x4008000000000000 | error:Value | bank:sweep/bank-rows/NUMBERVALUE-12974050400873627647-00000001-0001.json sweep-NUMBERVALUE-00004
- =NUMBERVALUE(["3,0"]) | 0x403e000000000000 | error:Value | bank:sweep/bank-rows/NUMBERVALUE-14925688642241762450-00000001-0003.json sweep-NUMBERVALUE-00012
- =NUMBERVALUE(["3.5%", ","]) | 0x3fd6666666666666 | 0x3fa1eb851eb851ec | bank:sweep/bank-rows/NUMBERVALUE-14925688642241762450-00000001-0004.json sweep-NUMBERVALUE-00013
- =NUMBERVALUE(["3.5%%", ","]) | 0x3f6cac083126e978 | 0x3f36f0068db8bac8 | bank:sweep/bank-rows/NUMBERVALUE-11985492346849502383-00000001-0001.json sweep-NUMBERVALUE-00003
- =NUMBERVALUE(["3.5%%", ",a3.cYc15"]) | 0x3f6cac083126e978 | 0x3f36f0068db8bac8 | bank:sweep/bank-rows/NUMBERVALUE-4740706805179521602-00000001-0002.json sweep-NUMBERVALUE-00008
- =NUMBERVALUE(["340.44", ","]) | 0x40e09f8000000000 | 0x4075470a3d70a3d7 | bank:sweep/bank-rows/NUMBERVALUE-1463556884629899706-00000001-0004.json sweep-NUMBERVALUE-00014
- =NUMBERVALUE(["5-5 "]) | 0x40e6886000000000 | fault:NotImplemented | bank:sweep/bank-rows/NUMBERVALUE-18354719040803683431-00000001-0002.json sweep-NUMBERVALUE-00006

## PIVOTBY (4)
- =PIVOTBY(F2:F4,G2:G4,H2:H4,SUM,0,0,,0,,{#N/A,TRUE}) | error:Value | error:NA | B23-arrays
- =PIVOTBY(A1,A2,1,SUM,0,0) | error:Value | text: spills text: | 5.0 | text:Total ; error:NA | 1.0 | 1.0 | fx-fn-d2z-11
- =PIVOTBY(A2,A1,1,SUM,0,0) | error:Value | text: spills text: | error:NA | text:Total ; 5.0 | 1.0 | 1.0 | fx-fn-d2z-11
- =PIVOTBY(E2:E7,G2:G7,I2:J7,HSTACK(SUM,MAX,MIN),0,1,,,,K3) | error:NA | error:Value | fx-fn-uc5-6

## POISSON (11)
- =IF(B1,1,2)*0+IFERROR((POISSON(1,2,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-400
- =IF(K1,1,2)*0+IFERROR((POISSON(2,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-431
- =IF(K1,1,2)*0+IFERROR((POISSON(2,3,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-431
- =IF(K1,1,2)*0+IFERROR((POISSON(0,3,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-431
- =IF(K1,1,2)*0+IFERROR((POISSON(-1,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-431
- =IF(K1,1,2)*0+POISSON(2,3,TRUE) | 0.4231900811268434 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-431
- =IF(C1,1,2)*0+IFERROR((POISSON(1,2,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON(1,2,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON(0,2,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON(-1,2,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-459
- =IF(C1,1,2)*0+POISSON(1,2,TRUE) | 0.4060058497098381 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.76), argument: No | flag-459

## POISSON.DIST (10)
- =IF(B1,1,2)*0+IFERROR((POISSON.DIST(1,2,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-400
- =IF(K1,1,2)*0+IFERROR((POISSON.DIST(2,3,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-431
- =IF(K1,1,2)*0+IFERROR((POISSON.DIST(2,3,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-431
- =IF(K1,1,2)*0+POISSON.DIST(2,3,FALSE) | 0.22404180765538775 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-431
- =POISSON.DIST(1,2,C1)*0+IFERROR(ROUND(5,0)*0,1) | 1.0 | 0.0 | flag-450
- =IF(C1,1,2)*0+IFERROR((POISSON.DIST(1,2,FALSE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON.DIST(1,2,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON.DIST(0,2,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-459
- =IF(C1,1,2)*0+IFERROR((POISSON.DIST(-1,2,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-459
- =IF(C1,1,2)*0+POISSON.DIST(1,2,FALSE) | 0.27067056647322535 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(104.75), argument: No | flag-459

## RANDARRAY (43)
- =RANDARRAY(1,1,1,J1,TRUE) | 1.0 | -2.0 | S13-lookup-and-arrays
- =RANDARRAY(4,1,-1E+300,E2) | NaN spills NaN ; NaN ; 1.567599642299576e308 ; 1.5430154260734062e308 | 7.2153509200794e306 spills 7.2153509200794e306 ; 9.574118287003943e307 ; 1.143111459666627 | flag-140
- =RANDARRAY(4,1,-3,E1) | 5.2071912687891735e306 spills 5.2071912687891735e306 ; 4.2057928429730157e307 ; 4.38300523 | 7.215351884002641e306 spills 7.215351884002641e306 ; 9.57411833913335e307 ; 1.143111463951 | flag-141
- =RANDARRAY(4,1,E1,E2,TRUE) | 8.948177325958559e307 spills 8.948177325958559e307 ; 1.5618276075853398e307 ; 1.0404873894 | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-412
- =RANDARRAY(4,1,E2,E1,TRUE) | -7.269365708317657e307 spills -7.269365708317657e307 ; 1.4950447241236267e308 ; 6.01898832 | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-413
- =RANDARRAY(10,1,2^1023,E1,TRUE) | 7.186055784364097e307 spills 7.186055784364097e307 ; -2.3300656212860784e307 ; -6.39782478 | -1.6679832493874417e308 spills -1.6679832493874417e308 ; -7.656045380037366e306 ; 2.572704 | flag-414
- =RANDARRAY(10,1,2^1023*(2-2^-52),E1,TRUE) | -4.308906108264907e307 spills -4.308906108264907e307 ; 1.5738083099142672e308 ; 1.10929960 | fault:NotModeled:Result(CalcValue { core: Number(-inf), callable: None }) | flag-415
- =RANDARRAY(10,1,2^1023,E2,TRUE) | 2.270083501537517e307 spills 2.270083501537517e307 ; 6.709806465065709e307 ; -1.3353084223 | -1.6679832493874417e308 spills -1.6679832493874417e308 ; -7.656045380037366e306 ; 2.572704 | flag-416
- =RANDARRAY(10,1,1.11,E1,FALSE) | NaN spills NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN | NaN spills NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN ; NaN | flag-417
- =RANDARRAY(10,1,1.12,E1,FALSE) | NaN spills NaN ; NaN ; NaN ; NaN ; 1.6783516561531286e308 ; NaN ; NaN ; NaN ; NaN ; 3.1952 | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-418
- =IF(E1,1,2)*0+IFERROR((RANDARRAY(1,1,0,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | flag-419
- =IF(E1,1,2)*0+IFERROR((RANDARRAY(1,1,0,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | flag-419
- =IF(E1,1,2)*0+IFERROR((RANDARRAY(1,1,1,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | flag-419
- =RANDARRAY(10,1,1.5,E1,FALSE) | NaN spills NaN ; NaN ; 5.742640026672658e307 ; -8.208569876940934e307 ; 1.4361905626461748 | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-420
- =RANDARRAY(10,1,1.9,E1,FALSE) | NaN spills NaN ; NaN ; NaN ; 7.864264218163354e307 ; NaN ; NaN ; -3.9397243081223784e307 ; | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-421
- =RANDARRAY(10,1,2-2^-52,E1,FALSE) | NaN spills NaN ; NaN ; 1.6860571130935125e307 ; NaN ; 4.4019868197614086e307 ; NaN ; 1.587 | NaN spills NaN ; -1.5312090760074731e307 ; 5.145409925298679e307 ; -1.7766005829262399e308 | flag-422
- =RANDARRAY(10,1,2,E1,FALSE) | NaN spills NaN ; 6.26646136916003e306 ; 1.0249657163357613e308 ; NaN ; 9.806188555270626e3 | 7.215351884002641e306 spills 7.215351884002641e306 ; 9.57411833913335e307 ; 1.143111463951 | flag-423
- =RANDARRAY(10,1,-1.5,E1,FALSE) | 1.26075388929757e308 spills 1.26075388929757e308 ; -1.3635051930393636e308 ; -2.7852692571 | NaN spills NaN ; -4.482783575836821e307 ; -1.2205514996966863e306 ; -1.5086285090038058e30 | flag-424
- =RANDARRAY(10,1,-1.9,E1,FALSE) | 1.3501126339124935e308 spills 1.3501126339124935e308 ; NaN ; NaN ; -6.4749005216169e307 ;  | NaN spills NaN ; -8.231290753162198e307 ; -3.202900427164431e307 ; NaN ; 4.47927016220005e | flag-425
- =RANDARRAY(10,1,-2,E1,FALSE) | 4.2476646414714613e307 spills 4.2476646414714613e307 ; 4.0330522405456457e307 ; 1.35900018 | 7.215351884002641e306 spills 7.215351884002641e306 ; 9.57411833913335e307 ; 1.143111463951 | flag-426
- =RANDARRAY(10,1,0,2^53,TRUE) | 3727177285635022.0 spills 3727177285635022.0 ; 3512515508538170.0 ; 393120049084532.0 ; 48 | 324950560561413.0 spills 324950560561413.0 ; 4311799578452199.0 ; 5148116363092980.0 ; 227 | flag-427
- =RANDARRAY(10,1,0,2^54,TRUE) | 2356963977436032.0 spills 2356963977436032.0 ; 1.0646285787725636e16 ; 1.3223710586765076e | 649901121122826.0 spills 649901121122826.0 ; 8623599156904398.0 ; 1.029623272618596e16 ; 4 | flag-428
- =RANDARRAY(10,1,0,2^1023,TRUE) | 5.6754118008129795e307 spills 5.6754118008129795e307 ; 4.820678221149956e306 ; 7.295956802 | 3.242747136871856e306 spills 3.242747136871856e306 ; 4.3028317026548556e307 ; 5.1374090778 | flag-430
- =RANDARRAY(4,1,0.001,B2,FALSE) | 2.5521523111476184e307 spills 2.5521523111476184e307 ; 1.2571561752114868e308 ; 6.36872576 | 8.292950846425396e307 spills 8.292950846425396e307 ; 1.425957929268133e308 ; 1.64185874600 | flag-434
- =RANDARRAY(4,1,1.9,B2,FALSE) | NaN spills NaN ; NaN ; -9.251898113675041e307 ; -1.689915930516208e308 | -6.175368803630265e307 spills -6.175368803630265e307 ; 1.5296264892831937e308 ; NaN ; NaN | flag-435
- =RANDARRAY(4,1,2,B2,FALSE) | 1.0403265423402544e308 spills 1.0403265423402544e308 ; 1.2046353281250243e308 ; 1.93034322 | 8.282418538550176e307 spills 8.282418538550176e307 ; 1.4254414893230225e308 ; 1.6415365423 | flag-436
- =RANDARRAY(4,1,-1.9,B2,FALSE) | -8.292920556246836e306 spills -8.292920556246836e306 ; NaN ; 1.1271530084669481e308 ; NaN | -1.17289664243662e308 spills -1.17289664243662e308 ; 4.4420559361333967e307 ; 1.0293496102 | flag-437
- =RANDARRAY(4,1,-2,B2,FALSE) | 1.104274050196308e308 spills 1.104274050196308e308 ; 1.0128015143798396e308 ; 1.2743383048 | 8.282418538550176e307 spills 8.282418538550176e307 ; 1.4254414893230225e308 ; 1.6415365423 | flag-438
- =RANDARRAY(8,1,B2,B2,TRUE) | 2.0467778640217365e307 spills 2.0467778640217365e307 ; NaN ; NaN ; NaN ; NaN ; -9.31245969 | -6.175368803630265e307 spills -6.175368803630265e307 ; 1.5296264892831937e308 ; NaN ; NaN  | flag-439
- =RANDARRAY(4,1,0,E2,TRUE) | 7645988588141012.0 spills 7645988588141012.0 ; 4127184192338176.0 ; 748878181466764.0 ; 23 | 3730069704394107.0 spills 3730069704394107.0 ; 6419617760153612.0 ; 7392823360450834.0 ; 7 | flag-441
- =IF(B2,1,2)*0+IFERROR((RANDARRAY(1,1,1,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | flag-442
- =IF(B2,1,2)*0+IFERROR((RANDARRAY(0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(106.3), argument: Non | flag-442
- =RANDARRAY(4,1,-3,E2) | 5.443339288697482e307 spills 5.443339288697482e307 ; 6.535243454715352e307 ; 4.71644710470 | 7.215351884002641e306 spills 7.215351884002641e306 ; 9.57411833913335e307 ; 1.143111463951 | fx-fn-cov-1
- =RANDARRAY(4,1,0.5,E2) | NaN spills NaN ; 1.6351412442304463e308 ; 1.211435555083355e308 ; 9.2400211511933e307 | 9.385726149024658e307 spills 9.385726149024658e307 ; 1.4259752310790075e308 ; 1.5282171236 | fx-fn-cov-1
- =RANDARRAY(4,1,-5,E2,TRUE) | -1.0 spills -1.0 ; -5.0 ; -3.0 ; -4.0 | -5.0 spills -5.0 ; -3.0 ; -3.0 ; -4.0 | fx-fn-cov-1
- =RANDARRAY(4,1,3,E2,TRUE) | -4.0 spills -4.0 ; 3.0 ; -3.0 ; 2.0 | -4.0 spills -4.0 ; -1.0 ; 0.0 ; -2.0 | fx-fn-cov-1
- =RANDARRAY(1,1,1,E2,TRUE) | 1.0 | -2.0 | over-int3
- =RANDARRAY(1,1,1,E2,FALSE) | 0x7ff0bbb106bdb0c5 | 0x7ff012e33a957bdf | saved:functions/OVERFLOW-WHOLE-FRESH 0081
- =RANDARRAY(2,2,-5,E2,TRUE) | 0xbff0000000000000 | 0xc014000000000000 | saved:functions/OVERFLOW-WHOLE-FRESH 0084
- =RANDARRAY(1,1,E2,E2,TRUE) | 0xffdcbb555394d31c | 0xfffd60a92afd95c0 | saved:functions/OVERFLOW-WHOLE-FRESH 0085
- =RANDARRAY(1,1,1,E2,TRUE) | 0x3ff0000000000000 | 0xc000000000000000 | saved:functions/OVERFLOW-WHOLE-SIZES 0043
- =RANDARRAY(["0x3feffffffffffffe"]) | 0x3fe10cd671ef7fd8 | fault:NotImplemented | bank:sweep/bank-rows/RANDARRAY-11694560800217616289-00000001-0002.json sweep-RANDARRAY-00018
- =RANDARRAY(["0x3fefffffffffffff"]) | 0x3fef3f1bb386ec68 | fault:NotImplemented | bank:sweep/bank-rows/RANDARRAY-11694560800217616289-00000001-0003.json sweep-RANDARRAY-00036

## RATE (10)
- =IF(E1,1,2)*0+IFERROR((RATE(10,-100,1000)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-324
- =IF(J1,1,2)*0+IFERROR((RATE(10,-100,1000)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+IFERROR((RATE(10,-100,1000,0,1,0.2)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+IFERROR((RATE(2.5,-100,200)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+IFERROR((RATE(10,100,1000)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+IFERROR((RATE(10,-100,1000,0,0,-2)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+IFERROR((RATE(10,-100,1000,K1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =IF(J1,1,2)*0+RATE(10,-100,1000) | -1.963351707292562e-10 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =RATE(-J1,-100,1000,0,0,-1) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352
- =RATE(10,-100,1000,0,-J1,-J1) | error:Value | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.5), argument: Non | flag-352

## REDUCE (1)
- =IF(J1,1,2)*0+IFERROR((REDUCE(#N/A,{1},LAMBDA(a,b,a))="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 10.0 | 11.0 | fx-fn-d2z-10

## REPT (1)
- =REPT("a",A9) | error:Num | error:Value | rerun-S25-text-pieces

## RIGHTB (1)
- =RIGHTB(A1,A9) | error:Num | text: | S25-text-pieces

## ROUND (8)
- =H3=ROUND(8E+307*2,-308) | error:Num | logical:True | dd-nan-round-b-001
- =IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR(PHONETIC($B$1)*0,10)+IFERROR(ROUND(5,0)*0,1) | error:Num | 11.0 | fx-fn-8tk-1
- =IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR("x"*0,10) | error:Num | 10.0 | fx-fn-8tk-2
- =ROUND(G1,0)=F1 | error:Num | logical:False | fx-fn-8tk-2
- =ROUND(G1,0)*0+ISNUMBER(E1) | error:Num | 1.0 | fx-fn-8tk-2
- =(G1=E2)*0+ROUND(5,0) | error:Num | 5.0 | fx-fn-u6l-7
- =IF(ROUND(8E+307*2,-308),1,2) | error:Num | 2.0 | fx-fn-z9l-5
- =IF(-ROUND(8E+307*2,-308),1,2) | error:Num | 2.0 | nan-round-d

## SUM (8)
- =SUM(TEXTSPLIT("123",",")) | 0.0 | 123.0 | B28-distributions
- =SUM(TEXTSPLIT("1",",")) | 0.0 | 1.0 | fx-fn-7vot-1
- =IF(B2,1,2)*0+IFERROR(SUM("x",#N/A)*0,10)+IFERROR(ROUND(5,0)*0,1) | 11.0 | 10.0 | fx-fn-c50-2
- =SUM(TEXTSPLIT("123",",",";",TRUE)) | 0.0 | 123.0 | fx-fn-jnb7-1
- =SUM(TEXTSPLIT(",123,",",",,TRUE)) | 0.0 | 123.0 | fx-fn-jnb7-1
- =SUM(REGEXEXTRACT("a1b","[0-9]+",1)) | 0.0 | 1.0 | fx-fn-jnb7-1
- =SUM(REGEXEXTRACT("a1b","([0-9]+)",2)) | 0.0 | 1.0 | fx-fn-jnb7-1
- =SUM(G1,G2) | error:Num | 0x0000000000000000 | saved:functions/stats-r11-s17 0050

## T.DIST (6)
- =T.DIST(M1,0,FALSE) | error:Div0 | error:Num | B31-arrays
- =T.DIST(A1,0,FALSE) | error:Div0 | error:Num | fx-fn-kg59-1
- =T.DIST(A2,0,FALSE) | error:Div0 | error:Num | fx-fn-kg59-1
- =T.DIST(A1,0.5,FALSE) | error:Div0 | error:Num | fx-fn-kg59-1
- =T.DIST(A1,-0.5,FALSE) | error:Div0 | error:Num | fx-fn-kg59-1
- =T.DIST(A1,0,A1) | error:Div0 | error:Num | fx-fn-kg59-1

## TEXT (168)
- =TEXT(A10,"[Red]0.0E+0") | error:Num | text:0.0E+0 | S02-text-formats
- =LEN(TEXT(DATE(2239,9,1),"[$-80000]mmmmm")) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =LEN(TEXT(45553,"[$-80000]mmmmm")) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =TEXT(DATE(2027,9,20),"[$-80000]mmmmm|mmmm|m|yyyy") | text:i||13|5787 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =TEXT(DATE(2030,9,10),"[$-80000]mmmmm|mmmm|m|yyyy") | text:i||13|5790 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =TEXT(DATE(2046,9,10),"[$-80000]mmmmm|mmmm|m|yyyy") | text:i||13|5806 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =TEXT(48247,"[$-E0000]mmmmm|mmmm|m|yyyy") | text:i||13|2031 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =TEXT(45553,"[$-80000]m")&"|"&UNICODE(TEXT(45553,"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2239,9,1),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(2239,9,1),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(4502,9,29),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(4502,9,29),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45540,"[$-80000]m")&"|"&UNICODE(TEXT(45540,"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2027,9,15),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(2027,9,15),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2030,9,15),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(2030,9,15),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2033,9,10),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(2033,9,10),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(1940,9,20),"[$-80000]m")&"|"&UNICODE(TEXT(DATE(1940,9,20),"[$-80000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45553,"[$-81234]m")&"|"&UNICODE(TEXT(45553,"[$-81234]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2239,9,1),"[$-81234]m")&"|"&UNICODE(TEXT(DATE(2239,9,1),"[$-81234]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45553,"[$-80CEB]m")&"|"&UNICODE(TEXT(45553,"[$-80CEB]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2239,9,1),"[$-80CEB]m")&"|"&UNICODE(TEXT(DATE(2239,9,1),"[$-80CEB]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45311,"[$-E0000]m")&"|"&UNICODE(TEXT(45311,"[$-E0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(48247,"[$-E0000]m")&"|"&UNICODE(TEXT(48247,"[$-E0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(48247,"[$-E2A3F]m")&"|"&UNICODE(TEXT(48247,"[$-E2A3F]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45311,"[$-E2A3F]m")&"|"&UNICODE(TEXT(45311,"[$-E2A3F]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2021,1,25),"[$-E0000]m")&"|"&UNICODE(TEXT(DATE(2021,1,25),"[$-E0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2018,2,1),"[$-E0000]m")&"|"&UNICODE(TEXT(DATE(2018,2,1),"[$-E0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(DATE(2026,2,1),"[$-E0000]m")&"|"&UNICODE(TEXT(DATE(2026,2,1),"[$-E0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(45311,"[$-F0000]m")&"|"&UNICODE(TEXT(45311,"[$-F0000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(48247,"[$-110000]m")&"|"&UNICODE(TEXT(48247,"[$-110000]mmmmm")) | text:13|109 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =LEN(TEXT(DATE(2239,9,1),"[$-80000]mmmmm"))&"|"&LEN(TEXT(DATE(2239,9,1),"[$-80000]mmmm"))&"|"&LEN(TEXT(DATE(2239,9,1),"[$-80000]mmm")) | text:1|0|0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =LEN(TEXT(48247,"[$-E0000]mmmmm"))&"|"&LEN(TEXT(48247,"[$-E0000]mmmm"))&"|"&LEN(TEXT(48247,"[$-E0000]mmm")) | text:1|0|0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =TEXT(A10,"##0.0E+0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"#0.0E+0") | text:00.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"00.0E+0") | text:00.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"000E+0") | text:000E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"#,##0.0E+0") | text:0,000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"0,0E+0") | text:0,0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"#0E+00") | text:00E+00 | error:Num | fx-fn-s63-2
- =TEXT(A10,"[Red]##0.0E+0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"##0.0E-0") | text:000.0E0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"""x""##0.0E+0") | text:x000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"0""a""0.0E+0") | text:0a0.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"##0.0E+0;0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,"0;0;##0.0E+0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A11,"##0.0E+0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A11,"0;0;##0.0E+0") | text:000.0E+0 | error:Num | fx-fn-s63-2
- =TEXT(A10,".0E+0") | text:.0E+0 | text:..0E+0 | fx-fn-s63-2
- =TEXT(45553,"[$-80000]mmmmm""|""mmmm""|""m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-letters 0005
- =TEXT(45553,"[$-81234]mmmmm""|""mmmm""|""m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-letters 0011
- =TEXT(45553,"[$-80CEB]mmmmm""|""mmmm""|""m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-letters 0035
- =TEXT(45553,"[$-85E71]mmmmm""|""mmmm""|""m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-letters 0053
- =TEXT(45311,"[$-F0000]mmmmm|mmmm|m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0001
- =LEN(TEXT(45553,"[$-80000]mmmmm")) | 0x3ff0000000000000 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0002
- =TEXT(45553,"[$-80000]mmmmm dddd") | text:e Wednesday | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0005
- =TEXT(45553,"[$-81234]mmmmm") | text:e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0007
- =TEXT(45553,"[$-80000]mmmmm mmmmm") | text:e e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0008
- =TEXT(45553,"[$-80CEB]mmmmm") | text:e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0009
- =TEXT(45311,"[$-110000]mmmmm|mmmm|m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0010
- ="x"&TEXT(45553,"[$-80000]mmmmm")&"y" | text:xey | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0011
- =TEXT(45311,"[$-130000]mmmmm|mmmm|m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0012
- =TEXT(45553,"[$-80000]mmmmm") | text:e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0015
- =TEXT(45553,"[$-80000]dddd mmmmm") | text:Wednesday e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0016
- =TEXT(45311,"[$-120000]mmmmm|mmmm|m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0017
- =TEXT(45311,"[$-E0000]mmmmm|mmmm|m") | text:e||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0018
- =TEXT(45540,"[$-80000]mmmmm") | text:e | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0019
- =TEXT(48247,"[$-E2A3F]mmmmm|mmm|m") | text: ||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-letters-fresh 0020
- =TEXT(45311,"[$-E1234]mmmmm|mmmm|mmm|m") | text:e|||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text14-month-fourteen 0022
- =TEXT(45311,"[$-F7FFF]mmmmm|mmmm|mmm|m") | text:e|||13 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text14-month-fourteen 0023
- =TEXT(DATE(2239,9,1),"[$-81234]mmmmm|mmmm|mmm|dddd|yyyy") | text: |||Sunday|5999 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-bounds-host 0005
- =TEXT(DATE(4502,9,29),"[$-81234]mmmmm|mmmm|mmm|dddd|yyyy") | text: |||Friday|8262 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-bounds-host 0006
- =TEXT(DATE(2239,9,1),"[$-80CEB]mmmmm|mmmm|mmm|dddd|yyyy") | text: |||Sunday|5999 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-bounds-host 0010
- =TEXT(DATE(2239,9,1),"[$-87FFF]mmmmm|mmmm|mmm|dddd|yyyy") | text: |||Sunday|5999 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-hebrew-bounds-host 0015
- =TEXT(["0x3f953bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00075
- =TEXT(["0x3fc50595e5b0f924", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00039
- =TEXT(["0x3fc51bf1ea98e6fc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00095
- =TEXT(["0x3fc53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00005
- =TEXT(["0x3fc53bf1ea98e6fc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00038
- =TEXT(["0x3fc53bf1eab8e6fc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00074
- =TEXT(["0x3fd4981ae04b7654", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00091
- =TEXT(["0x3fd53bf1ea88e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00060
- =TEXT(["0x3fd53bf1ea9866f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00051
- =TEXT(["0x3fd53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00023
- =TEXT(["0x3fd53bf1ea98e9cf", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00063
- =TEXT(["0x3fd53d9558c798b8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00090
- =TEXT(["0x3fd53d9558c798bc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00036
- =TEXT(["0x3fd543055e3e9488", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00088
- =TEXT(["0x3ff43aaa3c846c17", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00084
- =TEXT(["0x3ff512fc28098acf", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00034
- =TEXT(["0x3ff512fc28098adf", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00071
- =TEXT(["0x3ff53aaa3c846c17", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00064
- =TEXT(["0x3ff53bf1ea986708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00067
- =TEXT(["0x3ff53bf1ea98e468", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00082
- =TEXT(["0x3ff53bf1ea98e6b3", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00046
- =TEXT(["0x3ff53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00033
- =TEXT(["0x3ff53bf9ea98e708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00080
- =TEXT(["0x40053aaa3c846c17", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00085
- =TEXT(["0x40053bf1e9c22763", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00093
- =TEXT(["0x40053bf1ea98e400", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00077
- =TEXT(["0x40053bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00049
- =TEXT(["0x40153bf1ea986708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00072
- =TEXT(["0x40253bf1ca98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00061
- =TEXT(["0x40253bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00027
- =TEXT(["0x40254110a2ead27d", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00058
- =TEXT(["0x40353bf1ea98e6b3", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00035
- =TEXT(["0x40353bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00031
- =TEXT(["0x40353bf1ea98e6f9", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00043
- =TEXT(["0x40450595e5b0f924", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00018
- =TEXT(["0x404536825081b496", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00062
- =TEXT(["0x404536825081b596", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00029
- =TEXT(["0x404536a3151d5a79", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00068
- =TEXT(["0x40453aaa3c846c16", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00065
- =TEXT(["0x40453aaa3c846c17", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00004
- =TEXT(["0x40453bd125fd4115", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00007
- =TEXT(["0x40453bf1aa98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00025
- =TEXT(["0x40453bf1e9c22763", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00022
- =TEXT(["0x40453bf1e9c22888", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00050
- =TEXT(["0x40453bf1ea88e678", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00087
- =TEXT(["0x40453bf1ea9866f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00026
- =TEXT(["0x40453bf1ea986708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00047
- =TEXT(["0x40453bf1ea98a54e", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00081
- =TEXT(["0x40453bf1ea98a6f6", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00045
- =TEXT(["0x40453bf1ea98a6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00024
- =TEXT(["0x40453bf1ea98e347", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00073
- =TEXT(["0x40453bf1ea98e400", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00055
- =TEXT(["0x40453bf1ea98e468", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00042
- =TEXT(["0x40453bf1ea98e503", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00028
- =TEXT(["0x40453bf1ea98e507", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00059
- =TEXT(["0x40453bf1ea98e513", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00044
- =TEXT(["0x40453bf1ea98e517", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00094
- =TEXT(["0x40453bf1ea98e678", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00020
- =TEXT(["0x40453bf1ea98e6b3", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00012
- =TEXT(["0x40453bf1ea98e6b8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00069
- =TEXT(["0x40453bf1ea98e6e8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00010
- =TEXT(["0x40453bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0000.json sweep-TEXT-00001
- =TEXT(["0x40453bf1ea98e6f9", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00006
- =TEXT(["0x40453bf1ea98e708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00011
- =TEXT(["0x40453bf1ea98e81d", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00030
- =TEXT(["0x40453bf1ea9ae6f6", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00089
- =TEXT(["0x40453bf1ea9ae6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00032
- =TEXT(["0x40453bf1eb6fa68d", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00016
- =TEXT(["0x40453bf1eb6fae8d", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00054
- =TEXT(["0x40453bf1ee9866f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00079
- =TEXT(["0x40453bf1ee98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00013
- =TEXT(["0x40453bf1ee9ce6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00048
- =TEXT(["0x40453bf53175444c", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00052
- =TEXT(["0x40453bf53175445c", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00003
- =TEXT(["0x40453bf53177445c", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00037
- =TEXT(["0x40453bf9ea98e707", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00086
- =TEXT(["0x40453bf9ea98e708", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00056
- =TEXT(["0x40453c12af348cdb", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00015
- =TEXT(["0x40454019d69b9d78", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00070
- =TEXT(["0x4045415e3dd3baf5", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00053
- =TEXT(["0x4045416184b01859", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00002
- =TEXT(["0x4045724def80d4cc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00008
- =TEXT(["0x4045725def80d4cc", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00041
- =TEXT(["0x404577db7830d502", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00083
- =TEXT(["0x4045bbd125fd4115", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00096
- =TEXT(["0x40553bf1ea98e6e8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00092
- =TEXT(["0x40553bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00009
- =TEXT(["0x40653bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00014
- =TEXT(["0x40753bf1aa98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00040
- =TEXT(["0x40753bf1ea98e503", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00066
- =TEXT(["0x40753bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0002.json sweep-TEXT-00057
- =TEXT(["0x40753bf1ea98e924", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00097
- =TEXT(["0x40a53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00078
- =TEXT(["0x40b53bf1ea98e4f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0003.json sweep-TEXT-00076
- =TEXT(["0x40b53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00021
- =TEXT(["0x40c53bf1ea98e6f8", "12,2"]) | text:122 | text:12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00017
- =TEXT(["0xc0453bf1ea98e6f8", "12,2"]) | text:-122 | text:-12,2 | bank:sweep/bank-rows/TEXT-12214144198323728037-00000001-0001.json sweep-TEXT-00019

## TEXTJOIN (1)
- =TEXTJOIN(",",FALSE,WRAPROWS({1,2,3},E2)) | error:NA | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(310.14), argument: So | fx-fn-82e-1

## TEXTSPLIT (6)
- =TEXTSPLIT("a"&A9&"b",A10) | text:a spills text:a | unread:Excel text holds a lone UTF-16 surrogate | text:a spills text:a | text:�b | B05-arrays
- =TEXTSPLIT("a,b;c",",",";",FALSE,0,TEXTSPLIT("p",",")) | error:Value | text:a spills text:a | text:b ; text:c | text:p | B28-distributions
- =LEN(TEXTSPLIT(REGEXREPLACE(N10,"a","bb"),",")) | error:Value | 40000.0 | flag-364
- =TEXTSPLIT("a,b;c",",",";",,,TEXTSPLIT("p",",")) | error:Value | text:a spills text:a | text:b ; text:c | text:p | fx-fn-7vot-1
- =TEXTSPLIT("a,b",",",";",FALSE,0,TEXTSPLIT("p",",")) | error:Value | text:a spills text:a | text:b | fx-fn-jnb7-1
- =TEXTSPLIT("a,b;c",",",";",FALSE,0,TEXTSPLIT("p,",",",,TRUE)) | error:Value | text:a spills text:a | text:b ; text:c | text:p | fx-fn-wq3t-1

## TREND (2)
- =TREND(A1:A3,{1;2;3},4,ROUND(8E+307*2,-308)) | error:Num | 5.714285714285715 | fx-fn-z9l-5
- =TREND(SEQUENCE(66),SEQUENCE(66,64)) | 0.9999999999999929 | 0.9999999999999929 spills 0.9999999999999929 ; 1.9999999999999931 ; 2.9999999999999933 ; 3 | overflow

## TYPE (29)
- =TYPE(TEXTSPLIT("abc",",")) | 64.0 | 2.0 | B25-distributions
- =TYPE(TEXTSPLIT("solo",",")) | 64.0 | 2.0 | B28-distributions
- =TYPE(TEXTSPLIT("p",",")) | 64.0 | 2.0 | B30-arrays
- =TYPE(TEXTSPLIT("123",",")) | 64.0 | 2.0 | fx-fn-0hf-1
- =TYPE(TEXTSPLIT(",p,",",",,TRUE)) | 64.0 | 2.0 | fx-fn-7vot-1
- =TYPE(TEXTSPLIT("p",,";")) | 64.0 | 2.0 | fx-fn-7vot-1
- =TYPE(TEXTSPLIT(",a,",",",,TRUE)) | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(VALUETOTEXT(TEXTSPLIT("abc",","))) | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(LEN(TEXTSPLIT("abc",","))) | 64.0 | 1.0 | fx-fn-jnb7-1
- =TYPE(ISNUMBER(TEXTSPLIT("123",","))) | 64.0 | 4.0 | fx-fn-jnb7-1
- =TYPE(TEXTSPLIT("abc",",")&"x") | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(TRANSPOSE(TEXTSPLIT("abc",","))) | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(REGEXEXTRACT("a1b","[0-9]+",1)) | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(REGEXEXTRACT("a1b","([0-9]+)",2)) | 64.0 | 2.0 | fx-fn-jnb7-1
- =TYPE(INDEX(GROUPBY(A1:A3,B1:B3,LAMBDA(x,DROP(GROUPBY(A1:A3,B1:B3,LAMBDA(y,{7,8}),0,0),0,1)),0,0),1,2)) | 64.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(10.13), argument: Som | fx-fn-jnb7-1
- =TYPE(INDEX(GROUPBY(A1:A3,B1:B3,LAMBDA(x,DROP(GROUPBY(A1:A3,B1:B3,LAMBDA(y,{"p","q"}),0,0),0,1)),0,0),1,2)) | 64.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(10.13), argument: Som | fx-fn-jnb7-1
- =TYPE(TEXTSPLIT("p",",",";")) | 64.0 | 2.0 | fx-fn-k3cb-1
- =TYPE(TEXTSPLIT("p,",",",,TRUE)) | 64.0 | 2.0 | fx-fn-k3cb-1
- =TYPE(TEXTSPLIT("p",",")&"") | 64.0 | 2.0 | fx-fn-k3cb-1
- =TYPE(TEXTSPLIT("p",";",",")) | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(TEXTSPLIT(",p;",",",";",TRUE)) | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(TEXTSPLIT(A1,",")) | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(TEXTSPLIT("p",",",";",FALSE,0,"x")) | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(TRANSPOSE(TEXTSPLIT("p",","))) | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(TEXTSPLIT("p",",")&"q") | 64.0 | 2.0 | fx-fn-wq3t-1
- =TYPE(LEN(TEXTSPLIT("p",","))) | 64.0 | 1.0 | fx-fn-wq3t-1
- =TYPE(N(TEXTSPLIT("p",","))) | 64.0 | 1.0 | fx-fn-wq3t-1
- =TYPE(TEXTSPLIT("1",",")+0) | 64.0 | 1.0 | fx-fn-wq3t-1
- =TYPE(IFERROR(TEXTSPLIT("p",","),"x")) | 64.0 | 2.0 | fx-fn-wq3t-1

## UNICODE (15)
- =UNICODE(TEXT(45553,"[$-80000]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(DATE(2239,9,1),"[$-80000]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(DATE(4502,9,29),"[$-80000]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(48247,"[$-E2A3F]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(45311,"[$-E1234]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(45540,"[$-80000]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(DATE(2239,9,1),"[$-81234]mmmmm|mmmm|mmm|dddd|yyyy")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(45553,"[$-81234]mmmmm|mmmm|mmm|dddd|yyyy")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(48247,"[$-E0000]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(45311,"[$-E2A3F]mmmmm")) | 105.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-m8y-1
- =UNICODE(TEXT(DATE(2239,9,1),"[$-80000]mmmmm")) | 109.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =UNICODE(TEXT(45553,"[$-80000]mmmmm")) | 109.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =UNICODE(TEXT(48247,"[$-E0000]mmmmm")) | 109.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =UNICODE(TEXT(45311,"[$-E0000]mmmmm")) | 109.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | fx-fn-s63-1
- =UNICODE(TEXT(45553,"[$-80000]mmmmm")) | 0x4059400000000000 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(202.2), argument: Non | saved:functions/text-calendar-host-past-twelve 0013

## USDOLLAR (2)
- =USDOLLAR(["0x3ff0000000000000"]) | text:R1.00 | fault:NotImplemented | bank:gt2/bank-rows/USDOLLAR.json gt2-gc-3d28aaef1f-1
- =USDOLLAR(["0xc0934a449ba5e354", "0x3ff0000000000000"]) | text:-R1 234.6 | fault:NotImplemented | bank:gt2/bank-rows/USDOLLAR.json gt2-gc-1f5f5154c8-1

## VDB (4)
- =IF($Z$1,1,2)*0+IFERROR((VDB(1000,100,5,0,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.25), argument: No | flag-245
- =IF($Z$1,1,2)*0+VDB(1000,100,5,0,1) | 400.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.25), argument: No | flag-245
- =VDB(B3,100,5,0,"bad") | error:Value | error:Num | flag-271
- =VDB(1000,100,5,0,1,B3,"bad") | error:Value | error:Num | flag-272

## WEEKNUM (80)
- =WEEKNUM(40000,99) | 28.0 | error:Num | memr3
- =WEEKNUM(45000,99) | 12.0 | error:Num | memw1
- =WEEKNUM(45000,22) | 12.0 | error:Num | memw2
- =WEEKNUM(45000,1E9) | 12.0 | error:Num | memw5
- =WEEKNUM(40000,-5) | 28.0 | error:Num | memw7
- =0*WEEKNUM(45000,2)+0*LEN(PRICE(45000,47000,0.05,0.06,100,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(YIELD(45000,47000,0.05,95,100,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(DURATION(45000,47000,0.05,0.06,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(MDURATION(45000,47000,0.05,0.06,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(YIELDDISC(45000,47000,95,100,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ACCRINT(44000,45200,45000,0.05,1000,2,0,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ACCRINTM(44000,45000,0.05,1000,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPDAYBS(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPDAYS(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPDAYSNC(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPNCD(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPNUM(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(COUPPCD(45000,47000,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(DISC(45000,47000,95,100,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(INTRATE(45000,47000,95,100,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(RECEIVED(45000,47000,95,0.05,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(PRICEDISC(45000,47000,0.05,100,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ODDFPRICE(45000,47119,44900,45292,0.05,0.06,100,2))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ODDFYIELD(45000,47119,44900,45292,0.05,95,100,2))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ODDLPRICE(45000,45100,44900,0.05,0.06,100,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(ODDLYIELD(45000,45100,44900,0.05,95,100,2,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(CUMIPMT(0.01,12,100,1,3,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(CUMPRINC(0.01,12,100,1,3,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(AMORLINC(1000,45000,45200,100,1,0.1,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(AMORDEGRC(1000,45000,45200,100,1,0.15,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(WORKDAY(45000,5))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(WORKDAY.INTL(45000,5))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(NETWORKDAYS(45000,45030))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(BIN2HEX(11,4))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(BIN2OCT(11,4))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(HEX2BIN(11,8))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(HEX2OCT(11,6))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(OCT2BIN(11,6))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(OCT2HEX(11,6))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(SERIESSUM(2,1,1,3))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(GCD(4,6))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(LCM(4,6))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(MULTINOMIAL(2,3))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(RANDBETWEEN(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(NPV(0.1,100))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(AVERAGEIF(A1:A2,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week2
- =0*WEEKNUM(45000,2)+0*LEN(GCD(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(GCD(3,3))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(GCD(0,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(GCD(7,7))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(LCM(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(LCM(2,3))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(MULTINOMIAL(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(MULTINOMIAL(0,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(NPV(0,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(NPV(0,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(NPV(0.1,100,200,300))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(COUPNUM(45000,45100,1,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(WORKDAY(45000,0))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(WORKDAY(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(NETWORKDAYS(1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(HEX2BIN(1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(BIN2HEX(1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(SERIESSUM(1,1,1,1))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(45000,2)+0*LEN(AVERAGEIF(A1:A2,2))+WEEKNUM(45000,99) | error:Num | 12.0 | week3
- =0*WEEKNUM(43000,2)+0*WORKDAY(0,1)+WEEKNUM(43000,99) | error:Num | 0x4043800000000000 | saved:functions/money-r13-ed5 0017
- =0*WEEKNUM(43000,2)+0*WORKDAY(1,1)+WEEKNUM(43000,99) | error:Num | 0x4043800000000000 | saved:functions/money-r13-ed5 0018
- =0*WEEKNUM(43000,2)+0*NETWORKDAYS(0,5)+WEEKNUM(43000,99) | error:Num | 0x4043800000000000 | saved:functions/money-r13-ed5 0019
- =0*WEEKNUM(43000,2)+0*NETWORKDAYS(1,5)+WEEKNUM(43000,99) | error:Num | 0x4043800000000000 | saved:functions/money-r13-ed5 0020
- =0*WEEKNUM(41000,1)+0*SUM(YEARFRAC({1;2},100))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0007
- =0*WEEKNUM(41000,1)+0*YEARFRAC(1,100)+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0008
- =0*WEEKNUM(41000,1)+0*SUM(ISEVEN({1;2}))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0014
- =0*WEEKNUM(41000,1)+0*SUM(EDATE({0;0},1))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-ed6 0005
- =0*WEEKNUM(41000,1)+0*SUM(EDATE({0},1))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0000
- =0*WEEKNUM(41000,1)+0*SUM(IFERROR(EDATE({0;0},"x"),0))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0001
- =0*WEEKNUM(41000,1)+0*SUM(IFERROR(EDATE({-1;-1},1),0))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0002
- =0*WEEKNUM(41000,1)+0*SUM(EDATE(0,{1;2}))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0004
- =0*WEEKNUM(41000,1)+0*SUM(EOMONTH({0;0},1))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0003
- =0*WEEKNUM(41000,1)+0*SUM(QUOTIENT({1;2},1))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0016
- =0*WEEKNUM(41000,1)+0*SUM(CONVERT({1;2},"m","ft"))+WEEKNUM(41000,99) | error:Num | 0x402c000000000000 | saved:functions/money-r13-lf1 0009

## WRAPCOLS (4)
- =WRAPCOLS({1,2,3},2,TEXTSPLIT("p",",")) | 1.0 | 1.0 spills 1.0 | 3.0 ; 2.0 | text:p | B30-arrays
- =WRAPCOLS({1,2,3},TEXTSPLIT("2",","),"x") | 1.0 | 1.0 spills 1.0 | 3.0 ; 2.0 | text:x | B30-arrays
- =WRAPCOLS({1,2,3},TEXTSPLIT("2",","),"p") | 1.0 | 1.0 spills 1.0 | 3.0 ; 2.0 | text:p | fx-fn-k3cb-1
- =WRAPCOLS({1,2,3},2,TEXTSPLIT("p,",",",,TRUE)) | 1.0 | 1.0 spills 1.0 | 3.0 ; 2.0 | text:p | fx-fn-k3cb-1

## WRAPROWS (2)
- =WRAPROWS({1,2,3},2,TEXTSPLIT("p",",")) | 1.0 | 1.0 spills 1.0 | 2.0 ; 3.0 | text:p | B30-arrays
- =WRAPROWS({4,5,6},2,TEXTSPLIT("p",",")) | 4.0 | 4.0 spills 4.0 | 5.0 ; 6.0 | text:p | B31-arrays

## XIRR (2)
- =XIRR({-100,110},{45000,#DIV/0!},A7) | error:Num | error:Div0 | flag-390
- =IF(B1,1,2)*0+IFERROR((XIRR({-100,110},{45000,45365})="")*0,10)+IFERROR(ROUND(5,0)*0,1) | 1.0 | fault:NotModeled:Evaluation(Function(NotImplemented { id: FunctionId(300.20), argument: No | flag-400

## YIELD (2)
- =YIELD(45000,46000,B9,"abc",100,2,0) | error:Value | error:Num | flag-378
- =YIELD(DATE(2024,7,1),DATE(2025,1,1),0.05,B9,100,2,0) | 0.0 | error:Num | flag-380

## operators (23)
- =C4*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-1
- =(C3+0)*2^1022 | error:Num | -2.220446049250313e-16 | fx-fn-3jg-1
- =D1*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D3*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D4*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D5*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D7*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D8*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =D9*2^1022 | error:Num | 2.220446049250313e-16 | fx-fn-3jg-2
- =L1 | error:Num | NaN | fx-fn-93f-2
- =L2 | error:Num | NaN | fx-fn-93f-2
- =L3 | error:Num | NaN | fx-fn-93f-2
- =L4 | error:Num | NaN | fx-fn-93f-2
- =2^-13 | 0.0 | 0.0001220703125 | fx-fn-nd2-6
- =2^-16 | 0.0 | 1.52587890625e-5 | fx-fn-nd2-6
- =2^-17 | 0.0 | 7.62939453125e-6 | fx-fn-nd2-6
- =B5 | error:Num | NaN | fx-fn-u6l-1
- =C3 | error:Num | NaN | fx-fn-u6l-1
- =B5=B1 | error:Num | logical:True | fx-fn-u6l-1
- =C3=C1 | error:Num | logical:True | fx-fn-u6l-1
- =B5=B4 | error:Num | logical:True | fx-fn-u6l-1
- =C3=C4 | error:Num | logical:True | fx-fn-u6l-1
- =1/8 | error:Num | 0.125 | nanfill-256-after-05

## A formula that reads its own cell (0, one engine rule)

## Could not be compared (395)
- =UPPER(A9&"a"&A10) | unread:Excel text holds a lone UTF-16 surrogate
- =PROPER(A9&"ab"&A10&"cd") | unread:Excel text holds a lone UTF-16 surrogate
- =IMPORTCSV("C:\missing.csv","50%",#REF!) | not asked
- =IMPORTCSV(LAMBDA(x,x),#REF!) | not asked
- =IMPORTCSV("C:\missing.csv",{0,1},,,) | not asked
- =IMPORTCSV(LAMBDA(x,x)) | not asked
- =IMPORTCSV("C:\nonexistent\test.csv",LAMBDA(x,x)) | not asked
- =IMPORTCSV("C:\nonexistent\test.csv",1,1,TRUE,"en-US") | not asked
- =IF(E1,1,2)*0+IFERROR((IMPORTCSV("C:\nonexistent.csv")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTCSV("C:\nonexistent.csv",0,0) | not asked
- =IMPORTCSV(G1,Z1,"50%",FALSE,"de-DE") | not asked
- =IF(C1,1,2)*0+IFERROR((IMPORTCSV("",0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTCSV("C:\none.csv",1E+30,0,7) | not asked
- =IF(B3,1,2)*0+IFERROR((IMPORTCSV("no_such_file.csv")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTCSV("no_such_file.csv",",",0,TRUE,1,42) | not asked
- =IMPORTCSV(B1,",",1,FALSE) | not asked
- =IMPORTCSV("C:\no.csv","1",#DIV/0!) | not asked
- =IMPORTCSV("C:\no.csv","abc",#DIV/0!) | not asked
- =IMPORTCSV("C:\no.csv","150%",#DIV/0!) | not asked
- =IMPORTCSV(1,2,#DIV/0!) | not asked
- =IMPORTCSV("C:\no.csv",0,0,TRUE,"en-US") | not asked
- =IMPORTCSV(A1:A2) | not asked
- =IF(B10,1,2)*0+IFERROR((IMPORTCSV("",0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTTEXT("C:\missing.txt",{1,#REF!}) | not asked
- =IMPORTTEXT("C:\missing.txt",L1:L3,1) | not asked
- =IMPORTTEXT("C:\missing.txt",{1E+30},0,0,1252) | not asked
- =IMPORTTEXT("C:\missing.txt",",","1/2",#REF!) | not asked
- =IMPORTTEXT("C:\nonexistent\test.txt",LAMBDA(x,x)) | not asked
- =IMPORTTEXT(1,{#DIV/0!}) | not asked
- =IMPORTTEXT("C:\nonexistent\test.txt",{2,1},1,1,2) | not asked
- =IMPORTTEXT("C:\nonexistent\test.txt",A3,Z1,Z1,65001,FALSE,"de-DE") | not asked
- =IF(E1,1,2)*0+IFERROR((IMPORTTEXT("C:\nonexistent.txt")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTTEXT("bad",{1,#DIV/0!}) | not asked
- =IMPORTTEXT("C:\nonexistent.txt",{TRUE,2}) | not asked
- =IMPORTTEXT("C:\nonexistent.txt",",",0,0,99998) | not asked
- =IF(C1,1,2)*0+IFERROR((IMPORTTEXT("",",")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTTEXT("C:\none.txt",{1;2}) | not asked
- =IF(B3,1,2)*0+IFERROR((IMPORTTEXT("no_such_file.txt")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IMPORTTEXT("no_such_file.txt",{2,4},0,TRUE,1,65001) | not asked
- =IMPORTTEXT("no_such_file.txt",(A1,A2)) | not asked
- =IMPORTTEXT("C:\no.txt",{1,3}) | not asked
- =IMPORTTEXT("C:\no.txt",{1,#DIV/0!}) | not asked
- =IMPORTTEXT("C:\no.txt",{1,TRUE}) | not asked
- =IMPORTTEXT("C:\no.txt",",",0,0,TRUE,#DIV/0!) | not asked
- =IMPORTTEXT("C:\no.txt",",",0,0,65001.5,#DIV/0!) | not asked
- =IMPORTTEXT("C:\no.txt",",",0,0,FALSE,#DIV/0!) | not asked
- =IMPORTTEXT("C:\no.txt",",","1",0,65001,#DIV/0!) | not asked
- =IF(B10,1,2)*0+IFERROR((IMPORTTEXT("",",")="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =ASC(A2&D2&A10) | unread:Excel text holds a lone UTF-16 surrogate
- =ASC(C2) | unread:Excel text holds a lone UTF-16 surrogate
- =SUBSTITUTE(A9,A10,"x") | unread:Excel text holds a lone UTF-16 surrogate
- =SUBSTITUTE(B1,B3,"X") | unread:Excel text holds a lone UTF-16 surrogate
- =TEXTSPLIT("a,b",",",,E1) | not asked
- =TEXTSPLIT("a,b",",",,E2) | not asked
- =TEXTSPLIT("a,b",",",,E3) | not asked
- =TEXTSPLIT("a,b",",",,E4) | not asked
- =TEXTSPLIT("a,b",",",,VSTACK(E1,1)) | not asked
- =TEXTSPLIT("a,b",",",,FALSE,E1) | not asked
- =TEXTSPLIT("a,b",",",,FALSE,E2) | not asked
- =TEXTSPLIT("a,b",",",,FALSE,E3) | not asked
- =TEXTSPLIT("a,b",",",,FALSE,E4) | not asked
- =TEXTSPLIT("a,b",",",,FALSE,VSTACK(E1,1)) | not asked
- =TEXTSPLIT(REGEXREPLACE(REPT("a",16385),"a","aa")&",b",",") | not asked
- =RTD(LAMBDA(x,x),"","t") | not asked
- =RTD("no.such.progid","",{"t1","t2"}) | not asked
- =RTD("no.such.progid","",B1:B2) | not asked
- =RTD("no.such.progid","remote.host","t1") | not asked
- =RTD(A4,"",B1:B2) | not asked
- =RTD("NoSuch.ProgID","",LAMBDA(x,x)) | not asked
- =RTD("NoSuch.ProgID","",{1,2}) | not asked
- =RTD("NoSuch.ProgID","",D1:D2) | not asked
- =RTD("no.prog","","t") | not asked
- =RTD("no.prog","remote","t") | not asked
- =RTD("no.prog","",{"a","b"}) | not asked
- =RTD("no.prog","",A1:A2) | not asked
- =RTD("no.prog","",(A1,B1)) | not asked
- =RTD("no.prog","",LAMBDA(x,x)) | not asked
- =RTD(,,) | not asked
- =RTD("a",,"x") | not asked
- =RTD(OFFSET(D2,{0;1},0),,"x") | not asked
- =RTD("a",OFFSET(D2,{0;1},0),"x") | not asked
- =RTD("a",,OFFSET(D2,{0;1},0)) | not asked
- =RTD("a",,"x",OFFSET(D2,{0;1},0)) | not asked
- =IF(K1,1,2)*0+IFERROR((ACCRINT(45000,45180,45100,0.05,1000,2,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(C1,1,2)*0+IFERROR((ACCRINT(44000,44182,45000,0.05,1000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(C1,1,2)*0+ACCRINT(44000,44182,45000,0.05,1000,2,1) | not asked
- =ACCRINT(C1,C2,C3,0.05,1000,2,0,B3) | not asked
- =ACCRINT(C1,C2,C3,0.05,B3,2,0,TRUE) | not asked
- =ACCRINT(C1,C2,C3,B3,1000,2,0,TRUE) | not asked
- =IF(C1,1,2)*0+IFERROR((ACCRINT(44000,44182,44100,0.05,1000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(C1,1,2)*0+ACCRINT(44000,44182,44100,0.05,1000,2,1) | not asked
- =ERF(A2) | not asked
- =SUM(G1,G2) | not asked
- =IF(C1,1,2)*0+SUM(EXPAND({1},2,2,0)) | not asked
- =SUM($G$1,G2) | not asked
- =SUM($G$1,$G$2) | not asked
- =EXPAND(A1:A3,E1) | not asked
- =EXPAND(A1:A3,E2) | not asked
- =EXPAND(A1:A3,E3) | not asked
- =EXPAND(A1:A3,E4) | not asked
- =EXPAND(A1:A3,VSTACK(E1,1)) | not asked
- =EXPAND(A1:A3,,E1) | not asked
- =EXPAND(A1:A3,,E2) | not asked
- =EXPAND(A1:A3,,E3) | not asked
- =EXPAND(A1:A3,,E4) | not asked
- =EXPAND(A1:A3,,VSTACK(E1,1)) | not asked
- =EXPAND(A1:A3,4,E1) | not asked
- =EXPAND(A1:A3,4,E2) | not asked
- =EXPAND(A1:A3,4,E3) | not asked
- =EXPAND(A1:A3,4,E4) | not asked
- =EXPAND(A1:A3,4,VSTACK(E1,1)) | not asked
- =WRAPCOLS(A1:A3,E1) | not asked
- =WRAPCOLS(A1:A3,E2) | not asked
- =WRAPCOLS(A1:A3,E3) | not asked
- =WRAPCOLS(A1:A3,E4) | not asked
- =WRAPCOLS(A1:A3,VSTACK(E1,1)) | not asked
- =WRAPROWS(A1:A3,E1) | not asked
- =WRAPROWS(A1:A3,E2) | not asked
- =WRAPROWS(A1:A3,E3) | not asked
- =WRAPROWS(A1:A3,E4) | not asked
- =WRAPROWS(A1:A3,VSTACK(E1,1)) | not asked
- =FACT(B2) | not asked
- =MUNIT(1048576) | not asked
- =AMORLINC(1E+25,40000,40000,9E+24,2E+19,1E-20,0) | not asked
- =AMORLINC(1E+25,40000,40000,9E+24,2^32,1E-20,0) | not asked
- =RANDARRAY(1,1,0,J3,FALSE) | not asked
- =RANDARRAY(4,1,-E5,0) | not asked
- =RANDARRAY(4,1,0,2^-1000) | not asked
- =RANDARRAY(4,1,0,E5) | not asked
- =IF(J1,1,2)*0+IFERROR(RANDARRAY(1,1,5,5,TRUE)*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =RANDARRAY(1,1,1,E2,TRUE) | not asked
- =RANDARRAY(E2) | not asked
- =RANDARRAY(1,E2) | not asked
- =RIGHT(B5,1) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHT(B5,2) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHT(B5,3) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHT(B6,3) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHT(B9,2) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHT(B8,1) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHTB(B5,2) | unread:Excel text holds a lone UTF-16 surrogate
- =RIGHTB(B6,3) | unread:Excel text holds a lone UTF-16 surrogate
- =LEFT(B7,2) | unread:Excel text holds a lone UTF-16 surrogate
- =LEFT(B7,3) | unread:Excel text holds a lone UTF-16 surrogate
- =LEFTB(B5,3) | unread:Excel text holds a lone UTF-16 surrogate
- =T(OFFSET(C1,{0;1},0)) | text: spills text: ; unread:Excel text holds a lone UTF-16 surrogate
- =BETA.INV(0.5,2,A7) | not asked
- =BETAINV(0.5,A7,2) | not asked
- =IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR((COUPNUM(45000,46000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR((COUPNUM(45000,46000,2,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR((COUPNUM(45000,46000,2)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(ROUND(8E+307*2,-308),1,2)*0+COUPNUM(45000,46000,2,1) | not asked
- =ODDFPRICE(DATE(2024,3,1),DATE(2024,7,15),DATE(2024,2,1),DATE(2024,4,15),2E+306,0.05,100,2,0) | not asked
- =IF(C1,1,2)*0+IFERROR((COUPNUM(45000,46000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(C1,1,2)*0+COUPNUM(45000,46000,2,1) | not asked
- =IF(C1,1,2)*0+IFERROR((COUPNUM(45000,45365,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(C1,1,2)*0+COUPNUM(45000,45365,4,0) | not asked
- =IF(C2,1,2)*0+IFERROR((COUPNUM(45000,46000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =IF(J1,1,2)*0+IFERROR((REPT("a",2)="")*0,10)+IFERROR(ROUND(5,0)*0,1) | not asked
- =COLUMNS(TEXTSPLIT(REGEXREPLACE(N10,"a","bb")&","&N10,",")) | not asked
- =COLUMNS(SEQUENCE(1,16385)) | not asked
- =CHIINV(1.0000001,A1) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,E1) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,E2) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,E3) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,E4) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,VSTACK(E1,1)) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,E1) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,E2) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,E3) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,E4) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,VSTACK(E1,1)) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,E1) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,E2) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,E3) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,E4) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,VSTACK(E1,1)) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,1,,E1) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,1,,E2) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,1,,E3) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,1,,E4) | not asked
- =GROUPBY(B1:B3,A1:A3,SUM,0,0,1,,VSTACK(E1,1)) | not asked
- =UNICODE(MID(SUBSTITUTE(A9,A10,"x"),2,1)) | not asked
- =IMABS(M2) | not asked
- =IMAGINARY(M2) | not asked
- =IMPRODUCT(M1,1E+100) | not asked
- =IMPRODUCT("2+i",,"3+i") | not asked
- =IMARGUMENT(M1) | not asked
- =IMARGUMENT(2^-1022-2^-1022*(1+2^-52)) | not asked
- =IMREAL("1+- 2i") | not asked
- =IMSECH("-708.1+1i") | not asked
- =CONVERT(M1,"ly","m") | not asked
- =CONVERT(1E-305,"mK","uK") | not asked
- =CONVERT(1E+300,"Ybit","Yibit") | not asked
- =CONVERT(3,,TRUE) | not asked
- =SERIESSUM(1,0,1,N1:N2) | not asked
- =SERIESSUM(0,0,1,Y1) | not asked
- =SERIESSUM(0,1,1,M2:M3) | not asked
- =RANDBETWEEN(M1,M1) | not asked
- =CEILING.MATH(-1.5,1,M1) | not asked
- =SUBTOTAL(4,M1:M2) | not asked
- =AGGREGATE(14,4,N1:N2,1:100) | not asked
- =AGGREGATE(9,4,#N/A,1) | not asked
- =AGGREGATE(16,4,N1:N2,) | not asked
- =SORT(A1:B3,E1) | not asked
- =SORT(A1:B3,E2) | not asked
- =SORT(A1:B3,E3) | not asked
- =SORT(A1:B3,E4) | not asked
- =SORT(A1:B3,VSTACK(E1,1)) | not asked
- =SORT(A1:A3,1,E1) | not asked
- =SORT(A1:A3,1,E2) | not asked
- =SORT(A1:A3,1,E3) | not asked
- =SORT(A1:A3,1,E4) | not asked
- =SORT(A1:A3,1,VSTACK(E1,1)) | not asked
- =SORT(A1:B3,1,1,E1) | not asked
- =SORT(A1:B3,1,1,E2) | not asked
- =SORT(A1:B3,1,1,E3) | not asked
- =SORT(A1:B3,1,1,E4) | not asked
- =SORT(A1:B3,1,1,VSTACK(E1,1)) | not asked
- =SORTBY(A1:A3,F1:F3,E1) | not asked
- =SORTBY(A1:A3,F1:F3,E2) | not asked
- =SORTBY(A1:A3,F1:F3,E3) | not asked
- =SORTBY(A1:A3,F1:F3,E4) | not asked
- =SORTBY(A1:A3,F1:F3,VSTACK(E1,1)) | not asked
- =UNIQUE(A1:A3,E1) | not asked
- =UNIQUE(A1:A3,E2) | not asked
- =UNIQUE(A1:A3,E3) | not asked
- =UNIQUE(A1:A3,E4) | not asked
- =UNIQUE(A1:A3,VSTACK(E1,1)) | not asked
- =UNIQUE(A1:A3,FALSE,E1) | not asked
- =UNIQUE(A1:A3,FALSE,E2) | not asked
- =UNIQUE(A1:A3,FALSE,E3) | not asked
- =UNIQUE(A1:A3,FALSE,E4) | not asked
- =UNIQUE(A1:A3,FALSE,VSTACK(E1,1)) | not asked
- =TOCOL(A1:B2,E1) | not asked
- =TOCOL(A1:B2,E2) | not asked
- =TOCOL(A1:B2,E3) | not asked
- =TOCOL(A1:B2,E4) | not asked
- =TOCOL(A1:B2,VSTACK(E1,1)) | not asked
- =TOCOL(A1:B2,0,E1) | not asked
- =TOCOL(A1:B2,0,E2) | not asked
- =TOCOL(A1:B2,0,E3) | not asked
- =TOCOL(A1:B2,0,E4) | not asked
- =TOCOL(A1:B2,0,VSTACK(E1,1)) | not asked
- =TOROW(A1:B2,E1) | not asked
- =TOROW(A1:B2,E2) | not asked
- =TOROW(A1:B2,E3) | not asked
- =TOROW(A1:B2,E4) | not asked
- =TOROW(A1:B2,VSTACK(E1,1)) | not asked
- =TOROW(A1:B2,0,E1) | not asked
- =TOROW(A1:B2,0,E2) | not asked
- =TOROW(A1:B2,0,E3) | not asked
- =TOROW(A1:B2,0,E4) | not asked
- =TOROW(A1:B2,0,VSTACK(E1,1)) | not asked
- =ADDRESS(E1,1) | not asked
- =ADDRESS(E2,1) | not asked
- =ADDRESS(E3,1) | not asked
- =ADDRESS(E4,1) | not asked
- =ADDRESS(VSTACK(E1,1),1) | not asked
- =ADDRESS(1,E1) | not asked
- =ADDRESS(1,E2) | not asked
- =ADDRESS(1,E3) | not asked
- =ADDRESS(1,E4) | not asked
- =ADDRESS(1,VSTACK(E1,1)) | not asked
- =ADDRESS(1,1,E1) | not asked
- =ADDRESS(1,1,E2) | not asked
- =ADDRESS(1,1,E3) | not asked
- =ADDRESS(1,1,E4) | not asked
- =ADDRESS(1,1,VSTACK(E1,1)) | not asked
- =ADDRESS(1,1,1,E1) | not asked
- =ADDRESS(1,1,1,E2) | not asked
- =ADDRESS(1,1,1,E3) | not asked
- =ADDRESS(1,1,1,E4) | not asked
- =ADDRESS(1,1,1,VSTACK(E1,1)) | not asked
- =VLOOKUP(5,A1:B3,E1) | not asked
- =VLOOKUP(5,A1:B3,E2) | not asked
- =VLOOKUP(5,A1:B3,E3) | not asked
- =VLOOKUP(5,A1:B3,E4) | not asked
- =VLOOKUP(5,A1:B3,VSTACK(E1,1)) | not asked
- =VLOOKUP(5,A1:B3,2,E1) | not asked
- =VLOOKUP(5,A1:B3,2,E2) | not asked
- =VLOOKUP(5,A1:B3,2,E3) | not asked
- =VLOOKUP(5,A1:B3,2,E4) | not asked
- =VLOOKUP(5,A1:B3,2,VSTACK(E1,1)) | not asked
- =VLOOKUP(E1,A1:B3,2) | not asked
- =VLOOKUP(E2,A1:B3,2) | not asked
- =VLOOKUP(E3,A1:B3,2) | not asked
- =VLOOKUP(E4,A1:B3,2) | not asked
- =VLOOKUP(VSTACK(E1,1),A1:B3,2) | not asked
- =HLOOKUP(1,A1:B3,E1) | not asked
- =HLOOKUP(1,A1:B3,E2) | not asked
- =HLOOKUP(1,A1:B3,E3) | not asked
- =HLOOKUP(1,A1:B3,E4) | not asked
- =HLOOKUP(1,A1:B3,VSTACK(E1,1)) | not asked
- =HLOOKUP(1,A1:B3,2,E1) | not asked
- =HLOOKUP(1,A1:B3,2,E2) | not asked
- =HLOOKUP(1,A1:B3,2,E3) | not asked
- =HLOOKUP(1,A1:B3,2,E4) | not asked
- =HLOOKUP(1,A1:B3,2,VSTACK(E1,1)) | not asked
- =SEQUENCE(E2) | not asked
- =SEQUENCE(1,E2) | not asked
- =SEQUENCE(2,1,E2) | not asked
- =SEQUENCE(2,1,1,E2) | not asked
- =INDIRECT("A1",E1) | not asked
- =INDIRECT("A1",E2) | not asked
- =INDIRECT("A1",E3) | not asked
- =INDIRECT("A1",E4) | not asked
- =INDIRECT("A1",VSTACK(E1,1)) | not asked
- =TRIMRANGE(A1:A3,E1) | not asked
- =TRIMRANGE(A1:A3,E2) | not asked
- =TRIMRANGE(A1:A3,E3) | not asked
- =TRIMRANGE(A1:A3,E4) | not asked
- =TRIMRANGE(A1:A3,VSTACK(E1,1)) | not asked
- =TRIMRANGE(A1:A3,3,E1) | not asked
- =TRIMRANGE(A1:A3,3,E2) | not asked
- =TRIMRANGE(A1:A3,3,E3) | not asked
- =TRIMRANGE(A1:A3,3,E4) | not asked
- =TRIMRANGE(A1:A3,3,VSTACK(E1,1)) | not asked
- =FILTER(A1:A3,A1:A3>1,E1) | not asked
- =FILTER(A1:A3,A1:A3>1,E2) | not asked
- =FILTER(A1:A3,A1:A3>1,E3) | not asked
- =FILTER(A1:A3,A1:A3>1,E4) | not asked
- =FILTER(A1:A3,A1:A3>1,VSTACK(E1,1)) | not asked
- =HYPERLINK("a",E1) | not asked
- =HYPERLINK("a",E2) | not asked
- =HYPERLINK("a",E3) | not asked
- =HYPERLINK("a",E4) | not asked
- =HYPERLINK("a",VSTACK(E1,1)) | not asked
- =LOOKUP(E1,A1:A3) | not asked
- =LOOKUP(E2,A1:A3) | not asked
- =LOOKUP(E3,A1:A3) | not asked
- =LOOKUP(E4,A1:A3) | not asked
- =LOOKUP(VSTACK(E1,1),A1:A3) | not asked
- =LOOKUP(5,A1:A3,E1) | not asked
- =LOOKUP(5,A1:A3,E2) | not asked
- =LOOKUP(5,A1:A3,E3) | not asked
- =LOOKUP(5,A1:A3,E4) | not asked
- =LOOKUP(5,A1:A3,VSTACK(E1,1)) | not asked
- =HSTACK(1,E1) | not asked
- =HSTACK(1,E2) | not asked
- =HSTACK(1,E3) | not asked
- =HSTACK(1,E4) | not asked
- =HSTACK(1,VSTACK(E1,1)) | not asked
- =MAKEARRAY(E2,1,LAMBDA(r,c,1)) | not asked
- =MAKEARRAY(1,E2,LAMBDA(r,c,1)) | not asked
- =BYROW(E1,LAMBDA(x,1)) | not asked
- =BYROW(E2,LAMBDA(x,1)) | not asked
- =BYROW(E3,LAMBDA(x,1)) | not asked
- =BYROW(E4,LAMBDA(x,1)) | not asked
- =BYROW(VSTACK(E1,1),LAMBDA(x,1)) | not asked
- =AREAS(E1) | not asked
- =AREAS(E2) | not asked
- =AREAS(E3) | not asked
- =AREAS(E4) | not asked
- =AREAS(VSTACK(E1,1)) | not asked
- =ROW(E1) | not asked
- =ROW(E2) | not asked
- =ROW(E3) | not asked
- =ROW(E4) | not asked
- =ROW(VSTACK(E1,1)) | not asked
- =SWITCH(E1,1,2,3) | not asked
- =SWITCH(E2,1,2,3) | not asked
- =SWITCH(E3,1,2,3) | not asked
- =SWITCH(E4,1,2,3) | not asked
- =SWITCH(VSTACK(E1,1),1,2,3) | not asked
- =IF(E1,1,2) | not asked
- =IF(E2,1,2) | not asked
- =IF(E3,1,2) | not asked
- =IF(E4,1,2) | not asked
- =IF(VSTACK(E1,1),1,2) | not asked
- =IFS(E1,1) | not asked
- =IFS(E2,1) | not asked
- =IFS(E3,1) | not asked
- =IFS(E4,1) | not asked
- =IFS(VSTACK(E1,1),1) | not asked
- =NOT(E1) | not asked
- =NOT(E2) | not asked
- =NOT(E3) | not asked
- =NOT(E4) | not asked
- =NOT(VSTACK(E1,1)) | not asked
- =AND(E1) | not asked
- =AND(E2) | not asked
- =AND(E3) | not asked
- =AND(E4) | not asked
- =AND(VSTACK(E1,1)) | not asked
- =OR(E1) | not asked
- =OR(E2) | not asked
- =OR(E3) | not asked
- =OR(E4) | not asked
- =OR(VSTACK(E1,1)) | not asked
- =XOR(E1) | not asked
- =XOR(E2) | not asked
- =XOR(E3) | not asked
- =XOR(E4) | not asked
- =XOR(VSTACK(E1,1)) | not asked
- =FIND("b",REGEXREPLACE(REPT("a",16385),"a","aa")&"b") | not asked
