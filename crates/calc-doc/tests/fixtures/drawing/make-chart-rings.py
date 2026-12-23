#!/usr/bin/env python3
"""Writes chart-rings.xlsx (own work, dc-zjsg.6) with XlsxWriter: a doughnut of two rings, a turned doughnut and a pie
with slices moved out, gradients, and error bars on stacks. XlsxWriter does not write c:explosion, so it is added here.
Run: python3 make-chart-rings.py chart-rings.xlsx"""
import io
import sys
import zipfile

import xlsxwriter

book = io.BytesIO()
w = xlsxwriter.Workbook(book, {'in_memory': True})
s = w.add_worksheet('Kinds')
rows = [['Quarter', 'North', 'South', 'West'], ['Q1', 10, 20, 5], ['Q2', 30, 20, 6], ['Q3', 40, 40, 7], ['Q4', 20, 0, 8]]
for r, row in enumerate(rows):
    s.write_row(r, 0, row)


def series(column, **k):
    return dict(name=f'=Kinds!${column}$1', categories='=Kinds!$A$2:$A$5', values=f'=Kinds!${column}$2:${column}$5', **k)


def put(n, chart, title):
    chart.set_title({'name': title})
    chart.set_size({'width': 420, 'height': 260})
    s.insert_chart(7 + (n // 3) * 14, (n % 3) * 7, chart)


c = w.add_chart({'type': 'doughnut'})
c.add_series(series('B'))
c.add_series(series('C'))
c.set_hole_size(40)
put(0, c, 'Two rings')
c = w.add_chart({'type': 'doughnut'})
c.add_series(series('B'))
c.set_rotation(90)
c.set_hole_size(75)
put(1, c, 'Turned doughnut')
c = w.add_chart({'type': 'pie'})
c.add_series(series('B', points=[None, {'fill': {'color': '#FF0000'}}]))
put(2, c, 'Pie with a slice moved out')
c = w.add_chart({'type': 'column'})
c.add_series(series('B', gradient={'colors': ['#FF0000', '#FFFF00', '#0000FF'], 'positions': [0, 25, 100], 'angle': 90}))
c.set_chartarea({'gradient': {'colors': ['#FFFFFF', '#CCDDFF'], 'type': 'radial'}})
put(3, c, 'Gradients')
c = w.add_chart({'type': 'column', 'subtype': 'stacked'})
c.add_series(series('B'))
c.add_series(series('D', y_error_bars={'type': 'fixed', 'value': 3}))
put(4, c, 'Error bars on a stack')
w.close()
with zipfile.ZipFile(book) as made, zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED) as out:
    for item in made.infolist():
        data = made.read(item)
        if item.filename == 'xl/charts/chart3.xml':
            data = data.replace(b'<c:dPt><c:idx val="1"/>', b'<c:dPt><c:idx val="1"/><c:explosion val="25"/>')
            assert b'explosion' in data
        out.writestr(item, data)
