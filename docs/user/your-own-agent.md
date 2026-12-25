# Your own agent in a workbook

DNA Calc calls no AI service. If you run an agent program of your own, you can let it in to the workbook you have
open. It can read the workbook, talk with you in the chat and propose changes. You accept or dismiss each proposal.

This works in the app for Windows and for Linux, and when DNA Calc runs on your computer with `dnacalc serve`. The page on the website
has no way in for a program.

## Connect it

1. Start the app, or start `dnacalc serve` and open the address it prints.
2. Make an Agentic view: Manage views in the view menu, then a new view from Agentic. Any view with the Chat part works too.
3. Press **Connect your agent** above the chat. An address appears, such as `http://127.0.0.1:8123/agent/…`.
4. Give that address to your agent program as an MCP server over HTTP. For Claude Code:

   ```sh
   claude mcp add --transport http dnacalc "<the address>"
   ```

   The address is new each time you connect. If Claude Code says that `dnacalc` already exists, run
   `claude mcp remove dnacalc` first.

5. Tell the agent, in its own window, to work with the workbook and wait for your messages. From then on you can
   write in the workbook's chat.

The chat says whether the agent has come in and whether it is listening. A few words stay with the page and do not go
to the agent: `accept`, `dismiss`, `undo` and `go to B5`.

## What it can and cannot do

| Tool | What it does |
|---|---|
| `look_at_workbook` | Sheets and their used ranges, names, your selection, and waiting proposals |
| `read_cells` | What was entered in a range and what it shows |
| `propose_changes` | Puts entries, cleared cells, number formats, names or a new sheet in front of you as one proposal |
| `say` | Writes in the chat |
| `wait_for_message` | Waits for what you write and what you decide |

- It cannot write a cell, save, open another file, run a macro or change a setting.
- It can read every sheet of the workbook, hidden ones too. What it reads goes where your agent program sends it, often
  to an AI service. Connect it only to a workbook that may go there.
- The address works on your computer only, for this workbook only. Anyone who has it can do what the table says, so
  keep it to yourself. It ends when you press **Disconnect**, open another workbook in the window, or close
  DNA Calc.
- A proposal that no longer fits, because you changed its cells since, cannot be accepted. Ask for a new one.

The conversation is not saved with the workbook. Accepted proposals are recorded in the workbook's agent trail unless
you turned the trail off.
