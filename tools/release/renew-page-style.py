"""Gives a page that was built before the style sheets and boot.js of this checkout, for a trial that needs no new program.

  python tools/release/renew-page-style.py <folder of the page>
"""
import pathlib, sys

page, root = pathlib.Path(sys.argv[1]), pathlib.Path(__file__).resolve().parents[2]
web = root / "apps/dna-calc-preview/web"
# The order of tools/xtask-harness/src/app.rs, after dna-strand's own sheet, which only the program can write.
named = [root / "apps/dna-formula-ui/web/css/formula-field.css", root / "apps/dna-kit/web/formula.css", root / "apps/dna-kit/web/page.css"]
styles = [style.read_text(encoding="utf-8") for style in named + sorted((web / "css").glob("*.css"))]
sheet = (page / "app.css").read_text(encoding="utf-8")
start = sheet.index(styles[0][:200])
(page / "app.css").write_text(sheet[:start] + "".join(styles), encoding="utf-8", newline="")
(page / "boot.js").write_bytes((web / "boot.js").read_bytes())
