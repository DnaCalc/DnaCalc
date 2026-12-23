"""Chart questions of dc-zjsg.6, own work: one chart per question on sheet Q and two chart sheets, written part by part so that
what a chart does not state is really absent. python make.py charts-q.xlsx"""
import sys, zipfile
NS = 'xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
rows = [['Cat'] + [f'S{i}' for i in range(1, 13)] + ['X', 'P', 'M']]
for r in range(5):
    rows.append(['abcde'[r]] + [r * 2 + 3 * i + (r % 2) * 3 for i in range(1, 13)] + [[1.5, 2.2, 3.1, 4.4, 9.0][r], 4, 4 if r != 1 else -4])
col = lambda k: 'ABCDEFGHIJKLMNOP'.index(k)
def data(tag, k, text=False):
    kind = 'str' if text else 'num'
    pts = ''.join(f'<c:pt idx="{i}"><c:v>{rows[i + 1][col(k)]}</c:v></c:pt>' for i in range(5))
    fmt = '' if text else '<c:formatCode>General</c:formatCode>'
    return f'<c:{tag}><c:{kind}Ref><c:f>Q!${k}$2:${k}$6</c:f><c:{kind}Cache>{fmt}<c:ptCount val="5"/>{pts}</c:{kind}Cache></c:{kind}Ref></c:{tag}>'
def ser(i, k, xy=False, look='', tail=''):
    name = f'<c:tx><c:strRef><c:f>Q!${k}$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{rows[0][col(k)]}</c:v></c:pt></c:strCache></c:strRef></c:tx>'
    d = data('xVal', 'N') + data('yVal', k) if xy else data('cat', 'A', True) + data('val', k)
    return f'<c:ser><c:idx val="{i}"/><c:order val="{i}"/>{name}{look}{d}{tail}</c:ser>'
ln = lambda w: f'<c:spPr><a:ln w="{w * 12700}"/></c:spPr>'
ax = lambda a, b: f'<c:axId val="{a}"/><c:axId val="{b}"/>'
def line(ss, a=(1, 2), marker=True, group='standard'): return f'<c:lineChart><c:grouping val="{group}"/>{ss}{"<c:marker val=%s1%s/>" % (chr(34), chr(34)) if marker else ""}{ax(*a)}</c:lineChart>'
def scatter(ss, a=(1, 2), style='lineMarker'): return f'<c:scatterChart><c:scatterStyle val="{style}"/>{ss}{ax(*a)}</c:scatterChart>'
def bars(ss, a=(1, 2), d='col', group='clustered', gap=150): return f'<c:barChart><c:barDir val="{d}"/><c:grouping val="{group}"/>{ss}<c:gapWidth val="{gap}"/>{"<c:overlap val=%s100%s/>" % (chr(34), chr(34)) if "tacked" in group else ""}{ax(*a)}</c:barChart>'
def area(ss, a=(1, 2), group='standard'): return f'<c:areaChart><c:grouping val="{group}"/>{ss}{ax(*a)}</c:areaChart>'
def axis(kind, me, other, pos, deleted=0, grid='', crosses='autoZero'): return f'<c:{kind}><c:axId val="{me}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="{deleted}"/><c:axPos val="{pos}"/>{grid}<c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="{other}"/><c:crosses val="{crosses}"/>{CB if kind == "valAx" else ""}</c:{kind}>'
CB = "<c:crossBetween val=\"between\"/>"; GRID = '<c:majorGridlines/>'; BOTH = GRID + '<c:minorGridlines/>'
def axes(x='catAx', dx=0, dy=0, grid=GRID, swap=False): return axis(x, 1, 2, 'l' if swap else 'b', dx) + axis('valAx', 2, 1, 'b' if swap else 'l', dy, grid)
def second(x='catAx'): return axis(x, 3, 4, 'b', 1) + axis('valAx', 4, 3, 'r', 0, '', 'max')
charts = []
def put(title, plots, ax): charts.append((title, f'{HEAD}<c:chartSpace {NS}><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:rPr lang="en-US" sz="1000"/><a:t>{title}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/>{plots}{ax}</c:plotArea><c:legend><c:legendPos val="r"/><c:overlay val="0"/></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart></c:chartSpace>'))
all12 = 'BCDEFGHIJKLM'; many = lambda ks, xy=False, look='', tail='': ''.join(ser(i, k, xy, look, tail) for i, k in enumerate(ks))
NOSM = '<c:smooth val="0"/>'; NOMARK = '<c:marker><c:symbol val="none"/></c:marker>'
def data2(k): return data('xVal', 'N').replace('$N$', '$O$') + data('yVal', k)
serX = lambda i, k: ser(i, k, True, tail=NOSM).replace(data('xVal', 'N'), data('xVal', 'M'))
OFF = '<c:varyColors val="0"/>'
put('1d line, c:marker val 0', line(many('BC', tail=NOSM)).replace('<c:marker val="1"/>', '<c:marker val="0"/>'), axes())
put('3d scatter, second X has 36 to 45, deleted', scatter(ser(0, 'B', True, tail=NOSM)) + scatter(serX(1, 'E'), (3, 4)), axes('valAx') + second('valAx'))
put('3e the same, second X shown', scatter(ser(0, 'B', True, tail=NOSM)) + scatter(serX(1, 'E'), (3, 4)), axes('valAx') + second('valAx').replace('<c:delete val="1"/>', '<c:delete val="0"/>'))
put('3f lines, second X deleted', line(ser(0, 'B', tail=NOSM)) + line(ser(1, 'E', tail=NOSM), (3, 4)), axes() + second())
put('9a line, varyColors 0', line(ser(0, 'B', tail=NOSM)).replace('<c:ser>', OFF + '<c:ser>', 1), axes())
put('9b column, varyColors absent, a negative value', bars(ser(0, 'P')), axes())
put('9c column, varyColors 0, invertIfNegative 0', bars(ser(0, 'P', look='<c:invertIfNegative val="0"/>')).replace('<c:ser>', OFF + '<c:ser>', 1), axes())
n = len(charts); put('Fit: zoomToFit', bars(ser(0, 'B')), axes()); put('NoFit: no zoomToFit', bars(ser(0, 'B')), axes())
R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'; M = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
rels = lambda items: f'{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(f'<Relationship Id="rId{i + 1}" Type="{R}/{t}" Target="{p}"/>' for i, (t, p) in enumerate(items)) + '</Relationships>'
frame = lambda i, t: f'<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{i + 2}" name="{t.split()[0]}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId{i + 1}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/>'
XDR = f'xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{R}"'
ext = '<xdr:ext cx="4800000" cy="3000000"/>'
grid = ''.join(f'<xdr:oneCellAnchor><xdr:from><xdr:col>{i % 3 * 9}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{8 + i // 3 * 17}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>{ext}{frame(i, t)}</xdr:oneCellAnchor>' for i, (t, _) in enumerate(charts[:n]))
def cell(r, c, v):
    at = f'{"ABCDEFGHIJKLMNOP"[c]}{r + 1}'
    return f'<c r="{at}" t="inlineStr"><is><t>{v}</t></is></c>' if isinstance(v, str) else f'<c r="{at}"><v>{v}</v></c>'
CT = 'application/vnd.openxmlformats-officedocument.'
over = [('/xl/workbook.xml', CT + 'spreadsheetml.sheet.main+xml'), ('/xl/worksheets/sheet1.xml', CT + 'spreadsheetml.worksheet+xml')] + [(f'/xl/chartsheets/sheet{i}.xml', CT + 'spreadsheetml.chartsheet+xml') for i in (1, 2)] + [(f'/xl/drawings/drawing{i}.xml', CT + 'drawing+xml') for i in (1, 2, 3)] + [(f'/xl/charts/chart{i + 1}.xml', CT + 'drawingml.chart+xml') for i in range(len(charts))]
with zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('[Content_Types].xml', HEAD + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>' + ''.join(f'<Override PartName="{p}" ContentType="{t}"/>' for p, t in over) + '</Types>')
    z.writestr('_rels/.rels', rels([('officeDocument', 'xl/workbook.xml')]))
    z.writestr('xl/workbook.xml', f'{HEAD}<workbook xmlns="{M}" xmlns:r="{R}"><sheets><sheet name="Q" sheetId="1" r:id="rId1"/><sheet name="Fit" sheetId="2" r:id="rId2"/><sheet name="NoFit" sheetId="3" r:id="rId3"/></sheets></workbook>')
    z.writestr('xl/_rels/workbook.xml.rels', rels([('worksheet', 'worksheets/sheet1.xml'), ('chartsheet', 'chartsheets/sheet1.xml'), ('chartsheet', 'chartsheets/sheet2.xml')]))
    z.writestr('xl/worksheets/sheet1.xml', f'{HEAD}<worksheet xmlns="{M}" xmlns:r="{R}"><sheetData>' + ''.join(f'<row r="{r + 1}">' + ''.join(cell(r, c, v) for c, v in enumerate(row)) + '</row>' for r, row in enumerate(rows)) + '</sheetData><drawing r:id="rId1"/></worksheet>')
    z.writestr('xl/worksheets/_rels/sheet1.xml.rels', rels([('drawing', '../drawings/drawing1.xml')]))
    z.writestr('xl/drawings/drawing1.xml', f'{HEAD}<xdr:wsDr {XDR}>{grid}</xdr:wsDr>'); z.writestr('xl/drawings/_rels/drawing1.xml.rels', rels([('chart', f'../charts/chart{i + 1}.xml') for i in range(n)]))
    for i in (0, 1):
        z.writestr(f'xl/chartsheets/sheet{i + 1}.xml', f'{HEAD}<chartsheet xmlns="{M}" xmlns:r="{R}"><sheetViews><sheetView {"zoomToFit=%s1%s " % (chr(34), chr(34)) if i == 0 else ""}workbookViewId="0"/></sheetViews><drawing r:id="rId1"/></chartsheet>')
        z.writestr(f'xl/chartsheets/_rels/sheet{i + 1}.xml.rels', rels([('drawing', f'../drawings/drawing{i + 2}.xml')]))
        z.writestr(f'xl/drawings/drawing{i + 2}.xml', f'{HEAD}<xdr:wsDr {XDR}><xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="9300000" cy="6070000"/>{frame(0, charts[n + i][0])}</xdr:absoluteAnchor></xdr:wsDr>')
        z.writestr(f'xl/drawings/_rels/drawing{i + 2}.xml.rels', rels([('chart', f'../charts/chart{n + i + 1}.xml')]))
    for i, (_, x) in enumerate(charts): z.writestr(f'xl/charts/chart{i + 1}.xml', x)
