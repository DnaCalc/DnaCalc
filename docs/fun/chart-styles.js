// Apply the colours and widths calculated by each exhibit through CSSOM.
function renderChartMarkup(container, markup) {
  container.innerHTML = markup;
  container.querySelectorAll('[data-background], [data-color], [data-width]').forEach(function (node) {
    if (node.dataset.background) node.style.background = node.dataset.background;
    if (node.dataset.color) node.style.color = node.dataset.color;
    if (node.dataset.width) node.style.width = node.dataset.width;
  });
}

// The share of answers that matched, always rounded down, so that only a full match reads 100%.
// From 99.99% on it has a third decimal. `share` in the site builder's marketing.rs does the same.
function matchShare(matched, total) {
  if (!total) return '-';
  if (matched === total) return '100%';
  var thousandths = Math.floor(matched * 100000 / total);
  return thousandths >= 99990 ? (thousandths / 1000).toFixed(3) + '%' : (Math.floor(thousandths / 10) / 100).toFixed(2) + '%';
}
