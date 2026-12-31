from dnacalc import Engine, CellError

def register(engine):
    @engine.function
    def RATE_FOR(score: float):
        if 680 <= score < 700:
            return None
        return 0.0925 if score >= 700 else 0.115

    @engine.function
    def CHECKED_RATE(score: float):
        rate = RATE_FOR(score)
        return CellError.NA if rate is None else rate

def check(book, path):
    book.calculate(True)
    for row in book['A5:H8']:
        print(*row)
    book.save(path)

with Engine() as engine:
    register(engine)
    book = engine.new_workbook()
    book['A1:B2'] = [['Amount', 250000], ['Months', 240]]
    book['A4:H4'] = [['Score','Rate','Numeric','Payment','Inline','Checked','If error','Blank']]
    book['A5:A8'] = [712,690,630,690]
    for i in range(5,9):
        book[f'B{i}'] = f'=RATE_FOR(A{i})' if i < 8 else 0
        book[f'C{i}'] = f'=ISNUMBER(B{i})'
        book[f'D{i}'] = f'=IF(C{i},PMT(B{i}/12,B2,-B1),"Review")'
        book[f'G{i}'] = f'=IFERROR(PMT(B{i}/12,B2,-B1),"Review")'
        book[f'H{i}'] = f'=ISBLANK(B{i})'
        if i < 8:
            book[f'E{i}'] = f'=IF(ISNUMBER(RATE_FOR(A{i})),PMT(B{i}/12,B2,-B1),"Review")'
            book[f'F{i}'] = f'=IFERROR(PMT(CHECKED_RATE(A{i})/12,B2,-B1),"Review")'
    book['A9'] = 'Blank'
    book['D9'] = '=IF(ISNUMBER(B9),PMT(B9/12,B2,-B1),"Review")'
    book['H9'] = '=ISBLANK(B9)'
    book['A10'] = 'Function'
    book['H10'] = '=ISBLANK(RATE_FOR(A6))'
    book.application.get('Range','A1:H10').ColumnWidth = 12
    book.application.get('Range','B5:B8').NumberFormat = '0.00%'
    book.application.get('Range','D5:G9').NumberFormat = '#,##0.00'
    check(book, 'loan.xlsx')

with Engine() as engine:
    register(engine)
    book = engine.open_workbook('loan.xlsx')
    check(book, 'again.xlsx')
    book['A6'] = 712
    check(book, 'approved.xlsx')
