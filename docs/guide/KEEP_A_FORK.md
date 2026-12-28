# Keep a fork of DNA Calc current

**This guide is a start, not an answer.** It holds what was tried, what we propose and what is open. Agent guidance for customizing DNA Calc points here.

A fork is welcome and needs nobody's permission: DNA Calc is MIT licensed. The hard part comes later. Our master gets many changes each day, so
a fork that isn't kept current loses the repairs, and one that is kept current can break.

## Is a fork needed at all?

The less that is forked, the less there is to keep.

| What you change | Where it lives | What an update of DNA Calc does to it |
|---|---|---|
| Colours, bars, buttons, a view made of existing parts | a JSON document | nothing: the document stays, and DNA Calc checks it when it is used |
| A program of your own beside DNA Calc | your repository, over the contract (`dnacalc serve`, the command line) | the first message agrees on a version |
| A new view | a crate in a fork ([MAKE_A_VIEW.md](MAKE_A_VIEW.md)) | you merge |
| A view of ours, the frame, the engine | changed files in a fork | you merge, and conflicts are likely |

## What is known

### Tried on 28 December 2026

Three forks were made at older commits of ours: 14 days old (7,500 of our commits behind), 3 days (2,000) and 2 days (1,300). Each had one
added view, a copy of the Model map in a crate of its own, and was merged with that day's master.

| Step | What happened |
|---|---|
| Merge | The 2 and 3 day old forks merged without a conflict. The 14 day old one had conflicts in five files, all of them lists in which views are registered. |
| Compile the view | Two errors in the oldest fork and one in each of the others: a field of `dna-kit` that had changed its type or was new. The compiler named each. |
| Start a window with it | **It stopped at once, after compiling without an error**: the copy still had our names for its block and its commands (`Block model-map is registered twice`). |
| After giving block and commands a prefix | The 152 window tests of `dna-shell` passed, in the 2 day old fork. |

An ordinary four-core machine needed under five minutes for the first compile of the view, seconds for the next ones, and six minutes to build the window
tests. The view was not looked at in a browser, and three forks made in an afternoon are not one that lived for months.

**Changing our files is another matter.** This is the share of lines that we changed ourselves, or that stand next to such a line. An edit
there conflicts with ours.

| Part | in 3 days | in 14 days |
|---|---|---|
| The Model map | 69% | 88% |
| The Notebook | 24% | 42% |
| `dna-grid`, the worksheet | 5% | 47% |
| `dna-kit` | 5% | 31% |
| `dna-shell`, the frame | 4% | 16% |
| `calc-engine` | 6% | 14% |
| `calc-skin`, the contract | 2% | 8% |

These were busy weeks for the views, so take the order as the lesson, not the numbers.

### What follows from it

- **Add, don't change.** A crate, a CSS file and the few lines that register them.
- **Copy a view to change it**, under another crate name. Give a prefix of yours to its ID, its block, its panels and every one of its commands (`acme.map`,
  `acme.model-map`, `acme.map.add`). Without it the window doesn't start. Ours have no prefix, so a later view of ours can't take your names.
- **In a list of registrations, keep both sides** of a conflict. A list that a program writes, such as `apps/dnacalc/data/installation.json`, is
  written again, never merged by hand.
- **Lean on the contract** (`calc-skin`). A variant isn't changed once it is out, only added to: all 253 entries of 25 December were still there three
  days later, among 358. `dna-kit` is not stable.
- **Don't take a number of the contract.** It went from 1.72 to 1.118 in those three days. A fork that adds a variant as 1.119 will soon meet a 1.119 of ours
  that means something else.
- **Start a window before you believe a merge.** Compiling is not enough.
- **What a view keeps in a workbook** stands under its ID, and a DNA Calc without that view carries it along.

### If you give your fork to other people

Say who it is, in one file: `crates/calc-identity/src/this.rs`. We never change that file, so it never conflicts. As it comes, it says `OURS`: a program with
that identity offers our next release as its update, and one click replaces your fork with DNA Calc. Its reports come to us, and it shares settings and
COM keys with an installed DNA Calc. `cargo xtask package` therefore refuses a clone of a fork at GitHub that still says `OURS`, or that changed only a part.

```rust
use crate::{Com, Identity};

pub const THIS: Identity = Identity {
    name: "Acme Calc",
    windows_folder: "AcmeCalc",
    linux_folder: "acmecalc",
    updates: None,   // it never looks for a newer version
    reports: None,   // and offers no "Tell us what's missing"
    com: Com {
        prog_id: "AcmeCalc.Application",
        version_prog_id: "AcmeCalc.Application.1",
        clsid: "{…}",   // two new GUIDs of your own
        libid: "{…}",
    },
};
```

For updates of your own, give a site, a download page and your public keys ([how updates work](../architecture/APP_UPDATES.md)). The Windows installer takes your
name and makes Guids of its own from it.

What still says DNA Calc or is shared: sentences inside the program, the file names of the programs, the packages' names, the Linux package's ID, the clock
add-in for Excel, `mounts.toml`, and the whole of the Formula Explorer. Tried on 28 December 2026 with "Acme Calc": the
window tests passed and the packaging accepted it. No such package was built or installed yet.

## Proposed, not yet agreed

1. **What to follow: our releases.** Each has a tag (`windows-v…`, `linux-v…`). To have a repair sooner, take the commit that dnacalc.com runs on. It is
   the field `commit` of <https://dnacalc.com/build.json>, and it passed a night of all tests. Not master, which is sometimes red.
2. **Merge, never rebase.** Merging answers each conflict once, and the fork's history stays true for whoever works from it.
3. **`FORK.md` in the root of the fork**, a name that we never use: what was changed and why, one entry for each customization, how to see that it
   still works, and the release last merged. One line in our `AGENTS.md` sends an agent there first, because the rest of that file is about our own work.
4. **What an agent does by itself:** fetch, merge on a branch, repair, compile, test, start a window, make pictures of each customization before
   and after. **Where it stops:** the person looks at the pictures, and only then the fork moves. It also stops when a customization no longer makes sense because ours
   now does the same, or when a repair would change what the customization does.
5. **What we promise: the contract, and nothing else.** No list of changes that break forks: the compiler names them, and `git log -S<name>` finds the commit that explains
   each. Such a list would be wrong the first day that somebody forgot it.
6. **What goes back:** an issue that asks for the general question which the contract lacks. A fork that can't wait adds it under a feature name of its own, with no
   number. `contract.rs` needs a small change to allow that.

## Still open

- **Files between forks.** A workbook with a formula or view that only one fork has.
- **When a fork ends.** Going back to our version without losing workbooks or settings.
- **A fork of the engine.** It gives other results than Excel on purpose. How does it keep our tests useful, and how does a workbook say who calculated it?

The guide is ready when a fork with one added view and one changed view has been brought over several weeks of our changes by an agent that had
only this page.
