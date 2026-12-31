import json
import pexpect
import shutil
import subprocess

down, right = "\x1b[B", "\x1b[C"
refresh = ["/", "Reapply Filter", "\r"]
for name in ("receipts", "table"):
    for action, keys in (
        ("date", []),
        ("edit", ["350", "\r"]),
        ("down", [down, "350", "\r"]),
        ("undo", ["350", "\r", "\x1a"]),
        ("redo", ["350", "\r", "\x1a", "\x19"]),
        ("probe", ["\x1b;"]),
    ):
        path = name + "-" + action + ".xlsx"
        shutil.copyfile(name + ".xlsx", path)
        with pexpect.spawn("dnacalc", ["tui",path,"--locale","en-GB"], dimensions=(26,126),
                           timeout=12, encoding="utf8") as term:
            term.expect("F1 keys")
            for key in [down, "30/03/2028", "\t"] + refresh + keys:
                term.send(key)
            if action == "probe":
                term.expect("found")
            term.send("\x13")
            term.expect("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0

        def cli(cmd, *args):
            return json.loads(subprocess.check_output(
                ["dnacalc",cmd,path,*args,"--locale","en-GB","--json"]))

        cells = cli("get","A3","B3","B4","B6","B7","B8")["cells"]
        print(path, [cell["value"]["value"] for cell in cells], flush=True)
        assert cli("diff")["matched"] == 3
        cli("print","--out",path + ".pdf")
