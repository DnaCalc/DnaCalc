"""Which mutation breaks which promise.

For every model of a target directory, each Broken*/Finding* config is run once per invariant and once
per temporal property, with that promise alone. A promise no config breaks is marked.

    python3 -I promise-table.py E2-circular [E1-recalculation ...] [--timeout 10]

An invariant counts as broken on exit 12, a property on exit 13. A run that does not end within the
timeout is listed as such: it shows nothing either way. Needs `everystate` on the PATH.
"""
import glob
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.abspath(__file__))
KEYS = ("SPECIFICATION", "CONSTANTS", "CONSTANT", "INVARIANTS", "INVARIANT", "PROPERTIES", "PROPERTY",
        "CONSTRAINT", "CONSTRAINTS", "CHECK_DEADLOCK", "INIT", "NEXT", "SYMMETRY", "VIEW", "ACTION_CONSTRAINT")
PROMISES = ("INVARIANTS", "INVARIANT", "PROPERTIES", "PROPERTY")


def sections(text):
    """The config as (keyword, lines) pairs, comments and blank lines dropped."""
    out = []
    for line in text.split("\n"):
        stripped = line.strip()
        if not stripped or stripped.startswith("\\*"):
            continue
        first = stripped.split()[0]
        if first in KEYS:
            out.append((first, [line]))
        elif out:
            out[-1][1].append(line)
    return out


def names(secs, kinds):
    return [word for key, lines in secs if key in kinds for word in " ".join(lines).split()[1:]]


def table(directory, timeout):
    os.chdir(os.path.join(ROOT, directory))
    models = sorted(t[:-4] for t in glob.glob("*.tla"))
    configs = sorted(c[:-4] for c in glob.glob("*.cfg"))

    def model_of(config):
        if len(models) == 1:
            return models[0]
        return max((m for m in models if config.startswith(m)), key=len, default="")

    for model in models:
        mine = [c for c in configs if model_of(c) == model]
        invariants, properties = [], []
        for config in mine:
            secs = sections(open(config + ".cfg").read())
            invariants += [n for n in names(secs, PROMISES[:2]) if n not in invariants]
            properties += [n for n in names(secs, PROMISES[2:]) if n not in properties]
        mutations = [c for c in mine if "Broken" in c or "Finding" in c]
        broke = {n: [] for n in invariants + properties}
        unknown = {n: [] for n in invariants + properties}
        for config in mutations:
            kept = [lines for key, lines in sections(open(config + ".cfg").read())
                    if key not in PROMISES and key != "CHECK_DEADLOCK"]
            for name in invariants + properties:
                body = [line for lines in kept for line in lines]
                body += ["INVARIANTS" if name in invariants else "PROPERTIES", "  " + name, "CHECK_DEADLOCK FALSE"]
                with tempfile.NamedTemporaryFile("w", suffix=".cfg", delete=False) as handle:
                    handle.write("\n".join(body) + "\n")
                try:
                    code = subprocess.run(["everystate", "-workers", "4", "-config", handle.name, model + ".tla"],
                                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                          timeout=timeout).returncode
                except subprocess.TimeoutExpired:
                    code = None
                os.unlink(handle.name)
                if code == (12 if name in invariants else 13):
                    broke[name].append(config)
                elif code is None:
                    unknown[name].append(config)
                elif code not in (0, 12, 13):
                    print(f"  !! {config} with {name} alone: exit {code}", flush=True)
        print(f"== {directory} {model}", flush=True)
        for name in invariants + properties:
            late = f" (not ended in {timeout} s: {', '.join(unknown[name])})" if unknown[name] else ""
            mark = "" if broke[name] else "   <-- no mutation shown to break this"
            print(f"  {name}: {', '.join(broke[name]) or '-'}{late}{mark}", flush=True)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    limit = 10
    if "--timeout" in arguments:
        at = arguments.index("--timeout")
        limit = int(arguments[at + 1])
        del arguments[at:at + 2]
    for target in arguments:
        table(target.rstrip("/"), limit)
