// Where the page's workbooks are in its own worker, UserForms (userform.js) and the dialog boxes of add-ins
// (dna_kit::addin_dialog) travel on a channel of their own. DNA Calc's other hosts bring the carrier themselves
// (desktop-bridge.js).
if (!window.__dnacalcFormCarrier) {
  const { port1: page, port2: worker } = new MessageChannel();
  // While an add-in's command waits for its dialog box, the worker is stopped and takes no message. It reads what the
  // page says from memory that both have: { state, length, bytes }. The page writes one piece when state is 0, then sets
  // it to 1, or to 2 for the last piece of a message. The worker sets it back to 0.
  const DIALOG = "dialog:";
  // The memory goes to the worker itself: Firefox carries none on a channel.
  const memory = window.crossOriginIsolated && window.SharedArrayBuffer ? new SharedArrayBuffer(8 + 64 * 1024) : null;
  const shared = memory && { flags: new Int32Array(memory, 0, 2), bytes: new Uint8Array(memory, 8) };
  let waiting = [];
  let pumping = 0;
  function pump() {
    pumping = 0;
    if (!waiting.length) return;
    if (Atomics.load(shared.flags, 0) === 0) {
      const piece = waiting[0].subarray(0, shared.bytes.length);
      const rest = waiting[0].subarray(piece.length);
      shared.bytes.set(piece);
      Atomics.store(shared.flags, 1, piece.length);
      Atomics.store(shared.flags, 0, rest.length ? 1 : 2);
      Atomics.notify(shared.flags, 0);
      if (rest.length) waiting[0] = rest;
      else waiting.shift();
    }
    if (waiting.length) pumping = setTimeout(pump, 4);
  }
  page.addEventListener("message", event => {
    if (event.data === DIALOG + "{}") {
      // The box is gone, and with it what the person did in it last.
      waiting = [];
    }
  });
  window.__dnacalcFormCarrier = {
    send: text => {
      if (!shared || !text.startsWith(DIALOG)) return page.postMessage(text);
      waiting.push(new TextEncoder().encode(text.slice(DIALOG.length)));
      if (!pumping) pump();
    },
    listen: receive => {
      page.addEventListener("message", event => {
        if (typeof event.data === "string") receive(event.data);
      });
      page.start();
    },
  };
  // The page gives its worker the other end before anything else, so worker.js has it when it starts.
  window.__dnacalcConnectForms = workbooks => workbooks.postMessage({ dialog: memory }, [worker]);
}
