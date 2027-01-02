# Your own agent in a workbook

DNA Calc calls no AI service. If you run an agent program of your own, you can let it in to the workbook you have
open. It can propose changes, and you accept or dismiss each one. You choose how much of the workbook it may read, and at
first that is nothing.

This works in the app for Windows and for Linux, and when DNA Calc runs on your computer with `dnacalc serve`. The page on the website
has no way in for a program.

## The star in the title bar

The small star at the right end of the title bar tells you how things stand. Point at it, or press it, to open its card.

| The star | What it means |
|---|---|
| A grey outline | No agent can reach this workbook |
| An amber outline | You let an agent in. It can propose changes and can't read the workbook |
| Filled with amber | The agent can read what you chose on the card |

**Hide this icon** on the card takes the star away for good. It comes back while an agent is let in, and with **Show the agent icon** in the
search box (Alt+Q).

## Choose what it may read

| On the card | What the agent gets |
|---|---|
| **Build only** | No cells, no results, no errors. It proposes, you look, and you tell it what you see. You can let it know the names of sheets, tables and columns |
| **Chosen sheets** | The sheets you tick, and the results on them. Of other sheets it learns nothing, also not through a formula |
| **Whole workbook** | Everything, hidden sheets and the code of macros too |

**Let it call add-in functions and macros** is a separate choice, for when it tries values: such a call can be slow, cost money or reach another
computer. You can change all of this at any moment, and it holds at once. **What it received** lists what has gone to the agent.

What the agent reads goes where its own program sends it, often to an AI service. What you write to it goes there too, also with Build only.
And an agent program that may use your files or look at your screen can see the workbook that way: this card decides only about this connection.

## Connect it

**Once, for every workbook.** Add DNA Calc to your agent program as a local MCP server. MCP is the common way in which agent programs connect
to other programs. The server is the command `dnacalc mcp`, which is part of DNA Calc:

| Program | How to add it |
|---|---|
| Claude Code | `claude mcp add dnacalc -- dnacalc mcp` |
| Codex | `codex mcp add dnacalc -- dnacalc mcp` |
| Claude Desktop | Settings, Developer, Edit Config. Add the lines below, with the whole path of `dnacalc` on your computer, and start Claude Desktop again |

```json
{ "mcpServers": { "dnacalc": { "command": "dnacalc", "args": ["mcp"] } } }
```

Then, each time you want the agent in a workbook, press the star in DNA Calc and choose **Connect your agent**. The agent finds the workbook
by itself. When you connected several workbooks, it works with the last one.

**Or by an address, for one workbook.** When you press **Connect your agent**, the card also offers three lines that start Claude Code with this workbook, and
an address for other programs. They need no setting up. The first line takes away the connection of last time, the second makes the new one, and the third starts Claude Code:

```sh
claude mcp remove dnacalc
claude mcp add --transport http dnacalc "<the address>"
claude "Work with me in the workbook I have open in DNA Calc. Look at it, then wait for my messages in its chat."
```

The address is new each time you connect.

## Talk with it

You can talk in the agent's own window. Or make an Agentic view (Manage views in the view menu, then a new view from Agentic), which has a chat beside the
workbook, and ask the agent to wait for your messages there.

Programs that can show pages, such as Claude Desktop, ChatGPT and Visual Studio Code, also show what you ask about in the conversation: results, a
table, a chart, or values you can change to see what follows. DNA Calc works out the results, with the workbook's own formulas. Nothing you try there changes the
workbook. **Propose to the workbook** puts your values in front of you in DNA Calc, where you accept them.

A page can hold text, results, values to try, tables and charts, and also:

- **Cases beside each other**, such as your loan at two interest rates. Press the name of a case to try its values on the page.
- **A list as a board**, with a lane for each stage, customer or town. The cards only show. To move them, use the Board view or keep the page.
- **What happened**: what your agent read, which changes it offered, and which of them you accepted.

### A page beside the workbook

Programs without such a window, such as Claude Code in a terminal, show the page in DNA Calc, at the right of the workbook. You can also ask any
agent for it there. With **Build only** a page is always there: the agent names the cells, you see what they hold, and the agent doesn't.

- **Try a value.** Type in a field or move a slider. The results, tables and charts on the page follow, and the workbook stays as it is. **Put back**
  returns to the workbook's values. **Put in the workbook** enters what you tried, as one step that Ctrl+Z takes back.
- **Ask about a part.** Point at it and press **Ask**, or write at the bottom about the whole page. Your agent hears which part you mean when it
  waits for your messages, and can show the page again with that part changed. What you tried stays.
- **Go to the cells.** Press the name of a part.
- **Keep** makes it a page of the workbook's App, which is saved with the workbook. A comparison of cases and the list of what happened stay out, and so does a board of cells that are no table.
- **Close** takes the page away. Nothing of it stays in the workbook.

If you insert or delete rows or columns, ask the agent for the page again: it names cells by their address.

The connection also brings ready-made requests, such as "Explain this workbook" and "Look for mistakes". Claude Code lists them when you
type `/mcp__dnacalc`. [What an agent can use](agents.md) names them all, and what your agent can do besides this connection: change
macros in a file, make a view, and look up how a function behaves.

The chat says whether the agent has come in and whether it is listening. A few words stay with the page and do not go
to the agent: `accept`, `dismiss`, `undo` and `go to B5`.

## What it can and cannot do

| Tool | What it does |
|---|---|
| `look_at_workbook` | What you let it see, the add-ins, and of what it may see: sheets, tables, names, your selection and waiting proposals |
| `read_cells` | What was entered in a range, what it shows, and the exact number |
| `find_functions` | The functions of your add-ins and of the workbook, with their descriptions and where the workbook uses them |
| `try_values` | What cells would show with other values, or what a formula gives. It writes nothing |
| `show_page` | Shows cells as a page, in the agent's own window or beside the workbook |
| `read_macros` | The workbook's VBA modules and their code. A project locked for viewing stays closed |
| `propose_changes` | Puts entries, cleared cells, number formats, names or a new sheet in front of you as one proposal |
| `say` | Writes in the chat |
| `wait_for_message` | Waits for what you write and what you decide |

- It cannot write a cell, change or run a macro, save, open another file or change a setting.
- It reads what you chose on the card and nothing more.
- The address works on your computer only, for this workbook only. Anyone who has it can do what the table says, so
  keep it to yourself. It ends when you press **Disconnect**, open another workbook in the window, or close
  DNA Calc.
- A proposal that no longer fits, because you changed its cells since, cannot be accepted. Ask for a new one.

The conversation is not saved with the workbook. Accepted proposals are recorded in the workbook's agent trail unless
you turned the trail off.
