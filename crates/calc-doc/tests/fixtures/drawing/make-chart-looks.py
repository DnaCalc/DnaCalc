#!/usr/bin/env python3
"""Writes chart-looks.xlsx (own work, dc-zjsg.6) with XlsxWriter: nine charts on one sheet, for combinations over two pairs
of axes and for the looks a file states: gridlines, a deleted axis, transparent columns, points, markers, dashes,
smoothing, and the fills of the chart and plot areas.
Run: python3 make-chart-looks.py chart-looks.xlsx"""
import sys

import xlsxwriter

w = xlsxwriter.Workbook(sys.argv[1])
s = w.add_worksheet('Looks')
rows = [['Month', 'Sales', 'Cost', 'Rate', 'X', 'Y'], ['Jan', 40, 30, 0.2, 1.5, 12], ['Feb', 55, 32, 0.25, 2.2, 30], ['Mar', 48, 41, 0.1, 3.1, 22], ['Apr', 70, 44, 0.35, 4.4, 41], ['May', 62, 50, 0.3, 5.0, 35]]
for r, row in enumerate(rows):
    s.write_row(r, 0, row)
def ser(col, cat='A', **k):
    return dict(name=f'=Looks!${col}$1', categories=f'=Looks!${cat}$2:${cat}$6', values=f'=Looks!${col}$2:${col}$6', **k)
n = 0
def put(c, title):
    global n
    c.set_title({'name': title}); c.set_size({'width': 420, 'height': 260})
    s.insert_chart(8 + (n // 3) * 14, (n % 3) * 7, c); n += 1
c = w.add_chart({'type': 'column'}); c.add_series(ser('B', gap=60)); l = w.add_chart({'type': 'line'}); l.add_series(ser('D', y2_axis=True, marker={'type': 'circle', 'size': 6})); c.combine(l); put(c, 'Column and line, two axes')
c = w.add_chart({'type': 'line'}); c.add_series(ser('B')); c.add_series(ser('D', y2_axis=True, line={'dash_type': 'dash', 'width': 1.5})); put(c, 'Two lines, two axes')
c = w.add_chart({'type': 'column'}); c.add_series(ser('B')); x = w.add_chart({'type': 'scatter', 'subtype': 'straight_with_markers'}); x.add_series(ser('F', 'E', y2_axis=True)); c.combine(x); put(c, 'Column and scatter')
c = w.add_chart({'type': 'scatter', 'subtype': 'smooth'}); c.add_series(ser('F', 'E')); put(c, 'Smooth scatter')
c = w.add_chart({'type': 'scatter'}); c.add_series(ser('B', 'E')); c.add_series(ser('D', 'E', y2_axis=True)); put(c, 'Scatter, two axes')
c = w.add_chart({'type': 'column', 'subtype': 'stacked'}); c.add_series(ser('C', fill={'none': True}, border={'none': True})); c.add_series(ser('B', gap=30, border={'color': '#000000', 'width': 1}, points=[None, {'fill': {'color': '#FF0000'}}])); c.set_y_axis({'visible': False, 'major_gridlines': {'visible': False}}); put(c, 'Floating columns, no axis')
c = w.add_chart({'type': 'pie'}); c.add_series(ser('B', points=[{'fill': {'color': '#111111'}}, {'fill': {'color': '#888888'}}])); put(c, 'Pie points')
c = w.add_chart({'type': 'line'}); c.add_series(ser('B', smooth=True, marker={'type': 'automatic'})); c.add_series(ser('C', marker={'type': 'square', 'size': 8, 'fill': {'color': 'yellow'}, 'border': {'color': 'red'}})); c.set_chartarea({'fill': {'color': '#222244'}, 'border': {'none': True}}); c.set_plotarea({'fill': {'color': '#FFFFCC'}}); c.set_y_axis({'minor_gridlines': {'visible': True}, 'major_gridlines': {'visible': True, 'line': {'color': '#0000FF', 'width': 1.5}}}); put(c, 'Smooth, markers, areas')
c = w.add_chart({'type': 'bar'}); c.add_series(ser('B')); d = w.add_chart({'type': 'bar'}); d.add_series(ser('D', y2_axis=True, gap=400)); c.combine(d); put(c, 'Bars, two axes')
w.close()
