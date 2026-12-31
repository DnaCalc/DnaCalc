import pexpect,re,subprocess

for book in ["rule.xlsx","direct.xlsx"]:
    subprocess.run(["dnacalc","skin","validate","invoices.json","--workbook",book],check=True)
    subprocess.run(["dnacalc","print",book,"--out",book.replace(".xlsx",".png"),"--dpi","96"],check=True)
    for options in [[],["--app"]]:
        t=pexpect.spawn("dnacalc",["tui",book]+options,dimensions=(24,110),encoding="utf8",timeout=12)
        try:
            t.expect("F1 keys")
            screen=re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]","",t.before)
            print(book,options,re.findall(r"Export|Local|EUR|USD|300.00|150.00",screen))
            t.send("\x11")
            t.expect(pexpect.EOF)
        finally:
            t.close()
        assert t.exitstatus==0
