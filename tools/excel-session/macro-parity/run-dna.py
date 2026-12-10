"""Run each parity macro on a fresh copy at Guarded, with the selected VBA backends."""
import argparse
import csv
import hashlib
import json
import shutil
import subprocess
from pathlib import Path


def invocation(binary, command, folder):
    try:
        job = subprocess.run([binary, *command], cwd=folder, capture_output=True, timeout=60, check=False)
    except subprocess.TimeoutExpired:
        return {"error": "DNA Calc exceeded 60 seconds"}
    try:
        payload = json.loads(job.stdout)
    except (ValueError, UnicodeError):
        payload = {"error": f"DNA Calc emitted no JSON (exit {job.returncode})"}
    if job.stderr:
        payload["stderr"] = job.stderr.decode(errors="replace")
    payload["exit"] = job.returncode
    return payload


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("packet", type=Path)
    parser.add_argument("output", type=Path, help="new DNA run directory")
    args = parser.parse_args()
    binary, packet, output = (path.resolve() for path in (args.binary, args.packet, args.output))
    output.mkdir()
    with (packet / "cases.tsv").open(encoding="ascii") as stream:
        cases = list(csv.DictReader(stream, delimiter="\t"))
    pinned_binary = output / "dnacalc"
    shutil.copy2(binary, pinned_binary)
    with pinned_binary.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    (output / "binary.sha256").write_text(digest + "\n")
    for backend in ("vm3", "jit"):
        for case in cases:
            group, macro = case["group"], case["macro"]
            source = packet / f"{group}.xlsm"
            if hashlib.sha256(source.read_bytes()).hexdigest() != case["input_sha256"]:
                raise ValueError(f"{source} differs from the case manifest")
            result = output / backend / f"{group}--{macro}"
            result.mkdir(parents=True)
            local_input = result / source.name
            shutil.copyfile(source, local_input)
            shutil.copyfile(packet / "stock.txt", result / "stock.txt")
            mount = result / "mounts.toml"
            mount.write_text(
                f'[[mount]]\nwindows = \'P:\\parity\'\nhost = {json.dumps(str(result))}\nmode = "read-write"\n',
                encoding="utf-8",
            )
            saved = result / "saved.xlsm"
            payload = invocation(
                pinned_binary,
                ["run", str(local_input), "--macro", f"ParityCases.{macro}", "--macro-level", "guarded",
                 "--vba-backend", backend, "--mounts", str(mount), "--sandbox", "--steps", "1000000",
                 "--out", str(saved), "--json"],
                result,
            )
            payload.update(input_sha256=case["input_sha256"], requested_backend=backend)
            if saved.exists():
                payload["saved_sha256"] = hashlib.sha256(saved.read_bytes()).hexdigest()
            (result / "run.json").write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
            print(backend, group, macro, payload.get("exit"), flush=True)
        for group in sorted({case["group"] for case in cases}):
            control = output / backend / f"{group}--baseline"
            control.mkdir()
            saved = control / "saved.xlsm"
            source = packet / f"{group}.xlsm"
            payload = invocation(pinned_binary, ["recalc", source, "--out", saved, "--json"], control)
            payload["input_sha256"] = hashlib.sha256(source.read_bytes()).hexdigest()
            if saved.exists():
                payload["saved_sha256"] = hashlib.sha256(saved.read_bytes()).hexdigest()
            (control / "run.json").write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
