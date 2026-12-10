Office.actions.associate('refresh', async event => {
  await Excel.run(async ctx => {
    ctx.workbook.worksheets.getItem('Sheet1').getRange('D1').values = [[31]];
  });
  event.completed();
});

Office.onReady(async () => {
  await Excel.run(async ctx => {
    ctx.workbook.worksheets.getItem('Sheet1').onChanged.add(event => {
      document.getElementById('changed').textContent = event.address;
    });
  });
  document.getElementById('fill').addEventListener('click', () => Excel.run(async ctx => {
    ctx.workbook.worksheets.getItem('Sheet1').getRange('B1').values = [[17]];
  }));
  document.getElementById('dialog').addEventListener('click', () => {
    Office.context.ui.displayDialogAsync('dialog.html', result => {
      if (result.status !== 'succeeded') {
        document.getElementById('dialog-answer').textContent = result.error.message;
        return;
      }
      result.value.addEventHandler(Office.EventType.DialogMessageReceived, event => {
        document.getElementById('dialog-answer').textContent = event.message;
        result.value.close();
      });
      result.value.messageChild('DNA Calc');
    });
  });
  document.body.dataset.ready = 'true';
});
