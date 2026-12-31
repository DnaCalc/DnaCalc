from dnacalc.formulas import Formulas, Missing

with Formulas() as excel:
    for approved in (False, True):
        for count in ('IF(D1,D2,)', 'IF(D1,D2,0)'):
            total = excel.formula(f'=IFERROR(SUM(TAKE(B2:B4,{count},1)),0)')
            total['B2:B4'] = [75, 250, 330]
            total['D1'] = approved
            total['D2'] = 2
            print(total.text, 'is', total.value)
            for step in total.steps:
                print(step.text, '=', 'not needed' if step.value is Missing else step.value)
            print('F9 on', count, 'gives', total.part(count))
