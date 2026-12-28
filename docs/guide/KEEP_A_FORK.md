# Keep a fork of DNA Calc current

**This guide is a start, not an answer.** It holds the little that is known and the questions that a proper guide has to settle. Govert asked on
28 December 2026 for a guide of its own, because this matters for every kind of customization and isn't simple. Agent guidance for customizing
DNA Calc should point here and nowhere else.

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

From making our own views, not yet from a fork that lived for months:

- **Add, don't change.** A crate, a CSS file and the few lines that register them should merge easily. A change inside another view or `dna-kit`
  won't for long.
- **Copy a view to change it**, under another crate name and another ID. Both then stand in the menu.
- **Give IDs a prefix of yours** (`acme.what-if`). Ours have none, so a later view of ours can't take your name.
- **Lean on the contract** (`calc-skin`). A variant isn't changed once it is out, only added to, and each says since which version it exists.
  `dna-kit` is not stable, and nothing says yet what changed in it.
- **What a view keeps in a workbook** stands under its ID, and a DNA Calc without that view carries it along.

## What has to be figured out

1. **What to follow.** Master, a release, or a branch made for forks? How often?
2. **What we promise.** Which parts are stable, for how long, and where a change that breaks a fork is announced. Is there a list of such changes
   that an agent can read?
3. **How to merge.** Merge or rebase, and one commit per customization or a set of patches. The lists that every view must be put in (about ten
   places) are where two forks and we would meet; can they become one?
4. **How to know that it still works.** Which checks a fork runs after a merge, how long they take on an ordinary computer, and how the fork's own
   scenarios are played with them.
5. **What an agent does by itself.** A routine that fetches, merges, repairs, checks, shows pictures and asks, with a clear point where it stops.
   Where does the fork write down what it changed and why, so that the next agent knows?
6. **How people get it.** Building and signing, the name of the program, and the updater: a fork must not be replaced by our next version, nor
   offer ours as its own.
7. **What goes back.** From other people's agents we take reports and suggestions, not code. So how does a fork that needs a new question in the
   contract get it?
8. **Files between forks.** A workbook with formulas, views or contract additions that only one fork has.
9. **When a fork ends.** Going back to our version without losing workbooks or settings.

The guide is ready when a fork with one added view and one changed view has been brought over several weeks of our changes by an agent that had
only this page.
