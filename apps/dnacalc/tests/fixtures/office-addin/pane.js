Office.onReady(() => {
  document.getElementById('fill').addEventListener('click', () => Excel.run(async ctx => {
    ctx.workbook.worksheets.getItem('Sheet1').getRange('B1').values = [[17]];
  }));
});
