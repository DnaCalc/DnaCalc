import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

for cmd in cli("skin", "catalogue")["commands"]:
    if cmd["id"] == "grid.format-currency":
        print(cmd["label"], cmd["does"])

select = ["\x1b[C", "\x1b[B"*3]
currency = ["/", "Apply Currency Format", "\r"]
for locale in ["en-ZA", "en-GB", "de-DE", "en-US"]:
    original = locale + ".xlsx"
    for tag, keys in [("save", []), ("apply", currency),
                      ("undo", currency+["\x1a"]), ("redo", currency+["\x1a", "\x19"])]:
        name = locale + "-" + tag
        path = name + ".xlsx"
        shutil.copyfile(original, path)
        with pexpect.spawn("dnacalc", ["tui", path, "--locale", locale],
                           dimensions=(26,126), encoding="utf8", timeout=15) as term:
            term.expect_exact("F1 keys")
            for key in select + keys + ["\x13"]:
                term.send(key)
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        result = cli("get", path, "B4", "B5", "B6", "--locale", locale)
        values = [c["value"]["value"] for c in result["cells"]]
        assert values[0] == values[1] and round(values[0], 2) == 2289.67
        assert cli("diff", path, "--locale", locale)["matched"] == 3
        assert cli("print", path, "--locale", locale, "--out", name+".pdf")["pages"] == 1
        print(name, values, flush=True)
