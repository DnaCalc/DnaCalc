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
guess. For anything else it says that no agent is connected and shows what it can read.

An agent that reaches the workbook in another way already has its own path: it submits a proposal, and a
person decides on it in the proposal review. The suggestions block says when such a proposal waits.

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

1. **Which agent answers the chat**, whose account pays for it, and what of the workbook it may see
   (dc-o6x1p). Nothing is sent anywhere until this is decided.
2. **What must work without a network.** The first version works entirely without one, except that a
   browser may download a language once, when the person asks for it.
3. Whether speech may use a browser maker's service where recognition on the computer is not available.

## Not in this version

Suggested charts, a conversation saved with the workbook, a page instead of the grid as the main area,
and speech that is read out.
