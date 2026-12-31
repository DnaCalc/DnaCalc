from dnacalc import Engine, Missing
with Engine() as engine:
    book = engine.new_workbook()
    desk = book.application.ActiveSheet
    desk.Name = 'Desk'
    bank = book.application.ActiveWorkbook.Worksheets.call('Add', Missing, desk)
    bank.Name = 'Bank'
    book['Desk!A1:C5'] = [['Branch', 'Refund', 'Status'], ['North', 150, 'Send'],
                          ['South', 550, 'Hold'], ['North', 65, 'Send'], ['North', 125, 'Send']]
    book['Bank!A1:C1'] = [['Branch', 'Refund', 'Status']]
    for sheet in (desk, bank):
        sheet.get('Range', 'A1:C10').ColumnWidth = 15
        prefix = sheet.Name + '!'
        book[prefix+'A8:A10'] = ['Cleared', 'Held', 'Batch total']
        book[prefix+'B8'] = '=SUMIF(C1:C7,"Send",B1:B7)'
        book[prefix+'B9'] = '=SUMIF(C1:C7,"Hold",B1:B7)'
        book[prefix+'B10'] = '=SUM(B1:B7)'
    desk.get('Range', 'A1:C5').call('AutoFilter', 3, 'Send')
    desk.call('Activate')
    book.calculate(True)
    assert book['Desk!B8:B10'] == [[340],[550],[890]]
    book.save('refunds.xlsx')
