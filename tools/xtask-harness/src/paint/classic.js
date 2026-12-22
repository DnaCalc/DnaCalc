// What the mounted Classic grid shows, for `cargo xtask app paint-compare`. Read-only: it reads the
// drawn table and changes nothing. Rectangles are CSS pixels from the grid's own corner.
const grid = document.querySelector('[data-dnacalc=grid]');
const table = grid?.querySelector('table[role=grid]');
if (!table) throw Error('The Classic grid shows no worksheet');
const corner = grid.getBoundingClientRect();
const from = element => {
  const r = element.getBoundingClientRect();
  return {x: r.left - corner.left, y: r.top - corner.top, w: r.width, h: r.height};
};
const columnNumber = letters => [...letters].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0);
const col_headers = [...table.querySelectorAll('thead th[data-sheet-column]')]
  .map(th => ({col: columnNumber(th.dataset.sheetColumn), label: th.dataset.sheetColumn, rect: from(th)}));
const row_headers = [...table.querySelectorAll('tbody tr[aria-rowindex]')]
  .map(tr => ({row: Number(tr.getAttribute('aria-rowindex')), rect: from(tr.querySelector('th'))}));
// The comparison takes A1 as the origin, so the sheet must not be scrolled.
const heading = from(table.querySelector('.dna-sheet-corner'));
const first = {col: Math.min(...col_headers.map(c => c.col)), row: Math.min(...row_headers.map(r => r.row))};
const at = {x: col_headers.find(c => c.col === first.col).rect.x, y: row_headers.find(r => r.row === first.row).rect.y};
if (grid.scrollLeft !== 0 || grid.scrollTop !== 0
  || Math.abs(at.x - heading.x - heading.w) > 1 || Math.abs(at.y - heading.y - heading.h) > 1)
  throw Error('The worksheet is scrolled: ' + JSON.stringify({first, at, heading, scroll: [grid.scrollLeft, grid.scrollTop]}));
// A cell's own text, without its markers, its fill handle and the copies the grid measures with.
const displayed = td => {
  const copy = td.cloneNode(true);
  copy.querySelectorAll('[aria-hidden=true],[role=img],[data-dna-editor],.dna-width-probe').forEach(e => e.remove());
  return copy.textContent;
};
const alignments = ['left', 'center', 'right', 'fill', 'justify', 'across', 'distributed'];
const cells = [...table.querySelectorAll('td[data-cell]')].map(td => {
  const [, letters, row] = td.dataset.cell.match(/^([A-Z]+)([0-9]+)$/);
  const has = name => td.classList.contains(name), text = displayed(td), css = getComputedStyle(td);
  const horizontal = alignments.find(name => has('dna-align-' + name));
  const kind = has('dna-number') ? 'number' : has('dna-error') ? 'error'
    : horizontal === 'center' && /^(TRUE|FALSE)$/.test(text) ? 'logical' : 'text';
  return {address: td.dataset.cell, row: Number(row), col: columnNumber(letters), rect: from(td),
    row_span: td.rowSpan, col_span: td.colSpan,
    shown: {text, kind, provenance: td.dataset.provenance, formula: null,
      style: {horizontal, family: css.fontFamily}}};
}).filter(cell => cell.shown.text !== '');
const names = ['worksheetShape', 'worksheetPicture', 'worksheetChart', 'worksheetControl'];
// Classic keeps a hidden, empty frame for an object it cannot paint, to select it by. That is not a
// drawn object: left out here, the comparison reports the object as missing.
const shapes = [...grid.querySelectorAll('.dna-sheet-object')].filter(e => e.style.display !== 'none').map(e => {
  const key = names.find(n => e.dataset[n] !== undefined), css = getComputedStyle(e);
  const turn = css.transform === 'none' ? null : new DOMMatrix(css.transform);
  return {name: e.dataset[key], kind: key?.replace('worksheet', '').toLowerCase(),
    bbox: e.getBoundingClientRect().toJSON(), width: parseFloat(css.width), height: parseFloat(css.height),
    rotation: turn ? Math.atan2(turn.b, turn.a) * 180 / Math.PI : 0};
});
return {
  plan: {cells, col_headers, row_headers,
    viewport: {width: grid.clientWidth, height: grid.clientHeight, scroll_x: 0, scroll_y: 0},
    scale: Number(document.querySelector('.dna-sheet-content').style.getPropertyValue('--dna-worksheet-scale'))},
  layer_rect: corner.toJSON(), dpr: devicePixelRatio, stamp: window.__dnaProbe().stamp, shapes,
  fonts: [...new Set(cells.map(c => c.shown.style.family))]
    .map(family => ({family, loaded: document.fonts.check('11px ' + family)})),
};
