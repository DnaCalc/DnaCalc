// Where the page's workbooks are in its own worker, UserForms (userform.js) travel on a channel of
// their own. DNA Calc's other hosts bring the carrier themselves (desktop-bridge.js).
if (!window.__dnacalcFormCarrier) {
  const { port1: page, port2: worker } = new MessageChannel();
  window.__dnacalcFormCarrier = {
    send: text => page.postMessage(text),
    listen: receive => {
      page.addEventListener("message", event => receive(event.data));
      page.start();
    },
  };
  // The page gives its worker the other end before anything else, so worker.js has it when it starts.
  window.__dnacalcConnectForms = workbooks => workbooks.postMessage("forms", [worker]);
}
