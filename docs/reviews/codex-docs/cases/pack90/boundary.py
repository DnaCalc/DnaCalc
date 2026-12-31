from dnacalc import Engine
from subprocess import check_output
from pathlib import Path
import json
with Engine() as e:
    b=e.new_workbook()
    b["A1:A3"]=[1,15,150]
    expected=[]
    refs=[]
    for row,size in enumerate([10,127,200,250,251,252,253,254,255,256,257,258,260,300,400,512,768,1000,2000,4000],1):
        n=(size-6)//3
        formula='='+'A1+'*n+'1'+'0'*(size-5-n*3)+'*A3'
        assert len(formula)==size,(size,len(formula))
        b[f'B{row}']=formula
        b[f'C{row}']=f'=FORMULA_OF("B{row}")'
        b[f'D{row}']=f'=FORMULATEXT(B{row})'
        expected.append(formula)
        refs.extend([f'C{row}',f'D{row}'])
    b.save('lengths.xlsx')
args=['--macro-level','unguarded','--addin',str(Path('objects.xll').resolve()),'--json']
results=json.loads(check_output(['dnacalc','get','lengths.xlsx',*refs,*args]))
for orig,c,d in zip(expected,results['cells'][::2],results['cells'][1::2]):
    left,right=c['value']['value'],d['value']['value']
    print(len(orig),len(left),len(right),left==orig[:255],right==orig)
