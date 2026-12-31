import dnacalc

for filename in ['manual.xlsx','auto.xlsx','amounts.xlsx']:
    with dnacalc.Engine() as engine:
        book = engine.open_workbook(filename)
        for phase in ['opened', 'after reading C3', 'calculated']:
            if phase == 'calculated':
                book.calculate()
            colors = []
            for address in ['A2','C2','A3','C3']:
                cell = book.application.get('Range',address)
                assert cell.FormatConditions.Count == 2
                colors.append(int(cell.DisplayFormat.Interior.Color))
            amount = book['C3']
            print(filename, phase, amount, [hex(c) for c in colors],
                  'branches in red', colors[::2].count(0x2222ff))
