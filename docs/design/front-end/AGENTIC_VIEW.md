# The Agentic view

Bead **dc-uzzx8**. The idea is the owner's, from 21 December 2026: an alternative or addition to Retro
with far fewer controls, updated all the time "like a super-intellisense", with a microphone and a
chat area. It asks what knowledge work in Excel looks like in 2032.

## What a person sees

- The worksheet, its sheet tabs and a short status strip. No ribbon, no menus, no formula bar.
- One panel at the right with two parts. **Suggestions** changes as the person works. **Chat** takes
  a line of text or speech.
- Every change is first a proposal. Its card shows the cells it writes and the results that change,
  from the workbook's own preview. **Accept** makes it one step in the history. **Dismiss** changes
  nothing. A card is previewed again when the workbook changes, so nobody accepts an old picture.

## How it is built

The view is a plain `dna.view/1` document and the fourth starting point of a new Custom view. It has no
code. It uses two new public blocks, `suggestions` and `chat`, that any Custom view or page can place.

| Part | Where |
|---|---|
| The document | `apps/dna-skin-runtime/data/agentic.view.json` |
| Which suggestions there are, and how a line of text is read | `apps/dna-skin-runtime/src/assistant.rs`, without a browser or a workbook |
| The two blocks, the proposal card and the microphone | `apps/dna-kit/src/assistant.rs` |

Suggestions come from four queries over the sheet at hand: the cells near the active cell, `Structure`,
`Issues` and `Deps`. This version offers to fill a formula down beside its data, add up a headed column,
repair a cell that breaks its column's formula and name an input that formulas read. It points to the
cell where an error starts.

Chat reads plain instructions with fixed forms, such as `set C2 to B2*1.15` or `sum C2:C4`. It does not
guess. For anything else it says that no agent is connected and shows what it can read. Once an agent is there, it
gets what the person writes.

## The person's own agent

The owner decided on 22 December 2026 that the chat is answered by **any agent the person brings**. DNA Calc calls
no AI service itself. The agent program connects to the open workbook, over the
[Model Context Protocol](https://modelcontextprotocol.io/specification/2026-07-28) that such programs share.
[How to connect one](../../user/your-own-agent.md).

| Part | Where |
|---|---|
| The door, the conversation, the protocol, the tools and the ready-made requests | `crates/calc-skin-host/src/agent.rs` and `agent/`, without a socket |
| The local address | HTTP: `calc-platform-desktop` `loopback.rs`. `dnacalc serve`: `apps/dnacalc/src/serve/agent.rs`. The Windows app: `apps/dna-calc-desktop/src/agent_door.rs`, which listens only while the door is open |
| What a view reads and does: `AgentChat`, `Say`, `AdmitAgent`, and since 1.125 `SetAgentRules` | `crates/calc-skin/src/chat.rs` |
| What an agent may read | `crates/calc-skin-host/src/agent/reach.rs`, which everything the door gives out asks first |
| The icon in the title bar and its card | `apps/dna-kit/src/agent_mark.rs` |
| `dnacalc mcp`, which an agent program starts, and the file it finds doors by | `apps/dnacalc/src/mcp.rs`, `calc-platform-desktop` `doors.rs` |
| The page in the agent's own window | `crates/calc-skin-host/src/agent/page.rs` and `page.html` |
| The same page beside the workbook, since 1.126: `AgentPage`, `CloseAgentPage` | `agent/page.rs` reads it, `apps/dna-kit/src/agent_page.rs` draws it |

- **Shut until opened.** The person opens the door for one workbook. Each opening has a new address that nobody can
  guess, and another workbook in the same window shuts it.
- **It proposes and never writes.** The connection has the `Propose` policy, which the host enforces. Every proposal
  is a line of the conversation with a card, and the same proposal is in the proposal review.
- **The person chooses what it reads**, for this workbook, in the card of the icon: Build only (at first), Chosen sheets or Whole workbook.
  With Build only, nothing that depends on the workbook's data goes back: no result, error or count, and not whether a proposal could be
  prepared, since a refusal is an answer too. With Chosen sheets, a formula that may read anything else is not worked out for the agent.
  A test compares all answers over two workbooks that differ only in their values.
- **The icon always tells.** Outlined while no agent can come in, amber while the door is open, filled once the agent can read something. Hidden, it stays
  hidden, except while the door is open. The card lists what went to the agent.
- **`dnacalc mcp` opens nothing.** It holds no workbook and listens nowhere. It finds the doors that are open in a file that only the
  person can read, and passes on what the agent asks. Without an open door it says what the person has to press.
- **A page in the agent's window is ours.** The agent names cells, and DNA Calc reads and draws them, by
  [MCP Apps](https://modelcontextprotocol.io/extensions/apps). The page has no address but the agent program's own messages. On it a person can
  try values and make them a proposal. Accepting stays in DNA Calc's window, because what comes through the agent's program can't be told from the agent.
- **A page beside the workbook is the person's.** It shows all cells it names, whatever the agent may read, because DNA Calc draws it and
  the person looks at it. With Build only the agent hears that the page is there, and not whether a part could be drawn. Tried values live in the page
  and are entered only by the person's press, as one step. Keep writes a page of the App, with anchors. Until then the parts are addresses, which
  do not follow inserted rows.
- **Compare, Board and What happened** are parts of a page since 1.127. A case goes on top of what the person tries. The board on such a page only shows
  cards; kept, it is the App's own board of that table. What happened lists only what the agent received and offered, which it knows already.
- **A chart of cells** is a part of an App too (`range-chart`), also for a person who builds one by hand. It needs no chart on a sheet.
- **It reads macros and does not run or change them.** `read_macros` gives the code of an unlocked project. Whether an agent may do
  more is the owner's choice, still open on 2026-12-25.
- **It listens by asking.** These protocols have no way to start an agent from outside, so the agent calls
  `wait_for_message` and is answered when the person writes or decides. The chat shows whether it is doing so.
- **No page gets in.** The server refuses any request with an `Origin` or `Sec-Fetch-Site` header, a foreign `Host`,
  or a body that is not JSON. The address holds nothing of the page's own address, which can do everything.
- **A preview reaches nothing outside.** Results are calculated in an isolated copy, without add-ins, RTD or the web.
  Where that is not possible, as with a formula that calls an add-in's function, the card shows what is written and
  says that results come after accepting, and the agent is told the same.

## Speech

The ordinary speech recognition of a browser may send the sound to the browser maker's servers. The view
therefore listens only where the browser can recognize speech on this computer
([`processLocally`](https://developer.mozilla.org/en-US/docs/Web/API/SpeechRecognition/processLocally)).
Elsewhere the microphone is disabled and says why. The browser is asked only when the person presses
Speak: a Chromium without the speech service (Playwright's headless shell 159) ends the page at that
question. Edge describes the same interface
([Microsoft](https://learn.microsoft.com/en-us/microsoft-edge/web-platform/speech-recognition-api));
WebView2 has not been tried,
so speech is off in the Windows app.

## Decisions for the owner

1. **Which agent answers the chat**: decided, see above. Whether DNA Calc ever offers a service of its own is dc-o6x1p.
2. **What must work without a network.** The first version works entirely without one, except that a
   browser may download a language once, when the person asks for it.
3. Whether speech may use a browser maker's service where recognition on the computer is not available.

## Not in this version

Suggested charts, a conversation saved with the workbook, a page instead of the grid as the main area,
and speech that is read out.
