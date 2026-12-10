const assert = require("assert");
const { Excel, Office } = require("../office.js");
const { test } = require("node:test");

test("the dialog facade accepts an omitted options argument and sends parent messages", () => {
  const calls = [];
  globalThis.__dnaOfficeDialog = (url, options, done) => {
    calls.push([url, options]);
    done({status: "succeeded"});
  };
  globalThis.__dnaOfficeMessageParent = message => calls.push(message);
  try {
    Office.context.ui.displayDialogAsync("dialog.html", result => calls.push(result.status));
    Office.context.ui.messageParent("hello");
    assert.deepEqual(calls, [["dialog.html", {}], "succeeded", "hello"]);
  } finally {
    delete globalThis.__dnaOfficeDialog;
    delete globalThis.__dnaOfficeMessageParent;
  }
});

test("worksheet handlers subscribe in a batch and remove through their context", async () => {
  const operations = [];
  const transport = async (json) => {
    const {id, request} = JSON.parse(json);
    const batch = request.AutomationBatch;
    if (!batch) return JSON.stringify({Reply: {id, reply: "AutomationReleased"}});
    operations.push(...batch.ops);
    return JSON.stringify({Reply: {id, reply: {AutomationBatch: {
      batch_id: batch.batch_id, results: batch.ops.map((_, ordinal) => ({ordinal}))
    }}}});
  };
  const received = [];
  let subscription;
  await Excel.run(async ctx => {
    subscription = ctx.workbook.worksheets.getItem("Sheet1").onChanged.add(e => received.push(e.address));
    assert.equal(operations.length, 0);
    await ctx.sync();
  }, transport);
  const listen = operations.find(op => op.op === "subscribe");
  assert.equal(listen.event, "changed");
  const event = {AutomationEvent: {
    workbook: 1, worksheet: [0, 0],
    kind: {Changed: {address: {t: "text", v: "$A$1"}}},
    subscriptions: [listen.subscription]
  }};
  await globalThis.__dnaOfficeReceiveEvent(event);
  assert.deepEqual(received, ["$A$1"]);
  subscription.remove();
  await subscription.context.sync();
  assert.equal(operations.at(-1).op, "unsubscribe");
  await globalThis.__dnaOfficeReceiveEvent(event);
  assert.deepEqual(received, ["$A$1"]);
});

test("proxies queue a single batch and hydrate range values", async () => {
  const sent = [];
  const transport = async (json) => {
    const message = JSON.parse(json);
    sent.push(message.request);
    const req = message.request.AutomationBatch;
    if (!req) return JSON.stringify({ Reply: { id: message.id, reply: "AutomationReleased" } });
    const results = [];
    req.ops.forEach((op, ordinal) => {
      if (op.op === "load") results.push({ ordinal, loaded: [["values", { t: "array", rows: 1, cols: 2, v: [{ t: "r8", bits: "8000000000000000" }, { t: "empty" }] }], ["address", { t: "text", v: "Sheet1!A1:B1" }]] });
      if (op.op === "call" && op.name === "getItemOrNullObject") results.push({ ordinal, null_object: true });
    });
    return JSON.stringify({ Reply: { id: message.id, reply: { AutomationBatch: { batch_id: req.batch_id, results } } } });
  };
  let r;
  await Excel.run(async (ctx) => {
    const sheet = ctx.workbook.worksheets.getItem("Sheet1");
    r = sheet.getRange("A1:B1"); r.load("values, address");
    assert.throws(() => r.values, (e) => e.code === "PropertyNotLoaded");
    const nul = ctx.workbook.worksheets.getItemOrNullObject("Nope");
    assert.strictEqual(sent.length, 0, "no host call before sync");
    r.values = [[1, 2]];
    await ctx.sync();
    assert.strictEqual(sent.length, 1);
    assert.ok(Object.is(r.values[0][0], -0), "-0 survives");
    assert.strictEqual(r.values[0][1], "");
    assert.strictEqual(r.address, "Sheet1!A1:B1");
    assert.strictEqual(nul.isNullObject, true);
  }, transport);
  assert.strictEqual(sent[0].AutomationBatch.ops[0].op, "root");
  assert.deepStrictEqual(sent[1].AutomationRelease, { context: sent[0].AutomationBatch.context });
});

test("worker envelopes carry one sync, void calls, and explicit release", async () => {
  const sent = [];
  const transport = async (json) => {
    const message = JSON.parse(json);
    sent.push(message);
    const batch = message.request.AutomationBatch;
    const reply = batch ? {
      AutomationBatch: { batch_id: batch.batch_id, results: batch.ops.map((_, ordinal) => ({ ordinal })) },
    } : "AutomationReleased";
    return JSON.stringify({ Reply: { id: message.id, reply } });
  };
  await Excel.run(async (ctx) => {
    ctx.workbook.worksheets.getItem("Sheet1").getRange("A1").clear();
    await ctx.sync();
  }, transport);
  assert.strictEqual(sent.length, 2);
  assert.strictEqual(sent[0].request.AutomationBatch.ops.at(-1).out, undefined);
  assert.deepStrictEqual(sent[1].request.AutomationRelease, { context: sent[0].request.AutomationBatch.context });
});

test("a rejected sync reports the revision of its committed edit", async () => {
  const transport = async (json) => {
    const message = JSON.parse(json);
    const batch = message.request.AutomationBatch;
    const reply = batch ? {
      AutomationBatch: {
        batch_id: batch.batch_id,
        results: [],
        error: {
          code: "ApiNotFound",
          message: "synchronous calculation is unfinished",
          ordinal: batch.ops.findIndex(op => op.op === "set"),
          committed: true,
          committed_revision: 17,
        },
      },
    } : "AutomationReleased";
    return JSON.stringify({ Reply: { id: message.id, reply } });
  };
  await assert.rejects(Excel.run(async (ctx) => {
    ctx.workbook.worksheets.getItem("Sheet1").getRange("A1").formulas = [["=AsyncEcho(1)"]];
    await ctx.sync();
  }, transport), error => {
    assert.strictEqual(error.code, "ApiNotFound");
    assert.strictEqual(error.debugInfo.committedRevision, 17);
    return true;
  });
});

test("a rejected Excel.run callback discards unsubmitted operations", async () => {
  const sent = [];
  const transport = async (json) => {
    const message = JSON.parse(json);
    sent.push(message.request);
    const batch = message.request.AutomationBatch;
    const reply = batch
      ? { AutomationBatch: { batch_id: batch.batch_id, results: [] } }
      : "AutomationReleased";
    return JSON.stringify({ Reply: { id: message.id, reply } });
  };
  let context;
  await assert.rejects(Excel.run(async (ctx) => {
    context = ctx;
    ctx.workbook.worksheets.getItem("Sheet1").getRange("A1").values = [[4]];
    throw new Error("callback failed");
  }, transport), /callback failed/);
  await context.sync();
  assert.deepStrictEqual(sent, [{ AutomationRelease: { context: context._id } }]);
});

test("Excel.run reuses the context of one object, an array, or a context", async () => {
  const sent = [];
  const transport = async (json) => {
    const message = JSON.parse(json);
    const batch = message.request.AutomationBatch;
    sent.push(batch);
    return JSON.stringify({ Reply: { id: message.id, reply: {
      AutomationBatch: {
        batch_id: batch.batch_id,
        results: batch.ops.map((op, ordinal) => ({
          ordinal, loaded: op.op === "load" ? [["name", { t: "text", v: "Sheet1" }]] : [],
        })),
      },
    } } });
  };
  const context = new Excel.RequestContext(transport);
  const sheets = context.workbook.worksheets;
  const first = sheets.getItem("Sheet1");
  const second = sheets.getItem("Sheet1");
  context.trackedObjects.add(first);
  context.trackedObjects.add(second);

  for (const previous of [first, [first, second], context]) {
    assert.strictEqual(await Excel.run(previous, async (ctx) => {
      assert.strictEqual(ctx, context);
      first.load("name");
      return 13;
    }), 13);
  }
  assert.strictEqual(first.name, "Sheet1");
  assert.ok(sent.every(batch => batch.context === sent[0].context && batch.final_release));
  assert.deepStrictEqual(sent.slice(1).map(batch => batch.ops.map(op => op.op)), [["load"], ["load"]]);
});

test("Excel.run rejects objects from different contexts before invoking the batch", async () => {
  const left = new Excel.RequestContext();
  const right = new Excel.RequestContext();
  let entered = false;
  await assert.rejects(Excel.run([left.workbook, right.workbook], () => {
    entered = true;
  }), e => e.code === "InvalidObjectPath");
  assert.strictEqual(entered, false);
});

test("Excel.run re-roots ctx.workbook after final_release on reused contexts", async () => {
  const sent = [];
  const transport = async (json) => {
    const message = JSON.parse(json);
    const batch = message.request.AutomationBatch;
    if (batch) sent.push(batch);
    const reply = batch
      ? { AutomationBatch: { batch_id: batch.batch_id, results: batch.ops.map((_, ordinal) => ({ ordinal })) } }
      : "AutomationReleased";
    return JSON.stringify({ Reply: { id: message.id, reply } });
  };
  let sheet;
  await Excel.run(async (ctx) => {
    sheet = ctx.workbook.worksheets.getItem("Sheet1");
    ctx.trackedObjects.add(sheet);
    await ctx.sync();
  }, transport);
  await Excel.run(sheet, async (ctx) => {
    ctx.workbook.worksheets.getItem("Sheet1").getRange("A1").clear();
  });
  assert.strictEqual(sent.length, 2);
  assert.strictEqual(sent[0].ops[0].op, "root");
  assert.strictEqual(sent[1].ops[0].op, "root");
  assert.strictEqual(sent[1].ops[0].out, sheet.context.workbook._handle);
  assert.strictEqual(sent[1].ops[1].op, "get");
  assert.strictEqual(sent[1].ops[1].target, sheet.context.workbook._handle);
});
