# Printing a budget to PNG swaps the Hebrew words for wages and purchases

**High — the picture assigns the amounts to the wrong expense categories.** Linux x64 CLI linux-v0.3.0, `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide and agent instructions at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh folder put the unpacked Linux CLI on PATH and copy [budget-rtl.xlsx](cases/budget-rtl.xlsx) to `budget.xlsx`. Alternatively run [budget-rtl.py](cases/budget-rtl.py) with the 0.3.1 Python wheel to create it.
2. Run `dnacalc get budget.xlsx A2 A3 C2 C3 C4 --json`. The first label is שכר (wages, 8,000). The second is רכש (purchases, 1,500). Column B gives the English words for comparison.
3. Use the print command from `docs/guide/LINUX.md` §2 with the picture option in `dnacalc --help`. Run `dnacalc print budget.xlsx --out budget.png --dpi 200` and open the picture. Try the default resolution too with `dnacalc print budget.xlsx --out default.png`.

**Observed** — Both commands succeed. Reading Hebrew from right to left, the label beside Wages says purchases and the one beside Purchases says wages. The numbers and the total of 9,500 are intact. This is [the cropped 200 dpi output](cases/budget-rtl.png).

![The two three-letter labels printed in reverse order beside the English words and amounts](cases/budget-rtl.png)

**Expected** — Printing should preserve the words that get reads. The first letter of wages, ש, must be on the right of that word. In the image it is on the left. The agent guide offers printing to make a picture. Readers need a warning to check right-to-left labels before sharing one.

**Reproduction** — 2/2 independently generated workbooks in fresh folders at each resolution. The 200 dpi outputs were byte-identical. The PDF command orders the Hebrew glyphs differently in its page data and marks both runs with ReversedChars. I could not visually verify a rendered PDF here. This report covers PNG.
