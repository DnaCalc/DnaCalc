from io import StringIO
import json, pexpect, re, shutil, subprocess, time

def command(name):
    return ["/", name, "\r"]

def check(name, middle, from_grid=False):
    path = name + ".xlsx"
    shutil.copyfile("planner.xlsx", path)
    term = pexpect.spawn("dnacalc", ["tui", path] + ([] if from_grid else ["--app"]), dimensions=(30,120),
                         encoding="utf8", timeout=12)
    log = StringIO()
    term.logfile_read = log
    try:
        if from_grid:
            term.expect("keys")
            for key in command("Show App"):
                term.send(key)
                time.sleep(.09)
        term.expect("Tab next")
        keys = ["\t", "240000", "\t", "0.08", "\t", "16", "\r"]
        for key in keys + middle + ["\x1b[F", "\x1b[Z", "\r"]:
            term.send(key)
            time.sleep(.45 if key == "\x1b" else .09)
        term.send("\x13")
        term.expect("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    finally:
        term.close()
    assert term.exitstatus == 0
    plain = re.sub(r"\x1b(?:\[[0-9;?<>:]*[a-zA-Z]|\]0;[^\x07]*\x07)", "", log.getvalue())
    print(name, "stars", plain.count("*"), "showed grid", "Principal" in plain,
          "planner headings", plain.count("Loan planner"))
    result = subprocess.check_output(["dnacalc","get",path,"B1","B2","B3","B4","--json"])
    print([(x.get("cached",{}).get("value"), x["value"]["value"]) for x in json.loads(result)["cells"]])
    test = json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))
    print("matched",test["matched"],"of",test["formula_cells"])

check("peek", command("Show Grid") + command("Show App"))
check("stay", [])
check("calculate", ["\x1b[20~"])
check("escape", ["\x1b"] + command("Show App"), from_grid=True)
