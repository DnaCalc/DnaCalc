#!/usr/bin/env python3
"""dc-5rwgm: build Excel-DNA samples (all that use RTD or async, and others) as Linux add-ins.

Each sample's folder is copied from a read-only clone of github.com/Excel-DNA/samples (EXCELDNA_SAMPLES, default
~/work/exceldna-samples) into $EXCELDNA_OUT/samples/<name>/src. Every project file there is retargeted: net10.0 instead of
the Windows frameworks, the ExcelDna.AddIn.Linux package (build.sh packs it into $EXCELDNA_OUT/nupkg) instead of
ExcelDna.AddIn / ExcelDna.Integration, DnaCalc.Excel.AddIn instead of ExcelDna.Interop, and a <Project>-AddIn.dna written the way the Windows package writes it (its
ExplicitExports, ExplicitRegistration and ComServer properties honoured). The packed add-in is
$EXCELDNA_OUT/samples/<name>/packed/<Assembly>.xll. Writes $EXCELDNA_OUT/samples/build.tsv: sample, result, xll or error.
Nothing in the samples clone is changed.
"""
import os
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

REPOSITORY = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OWN = "calc-form-pane/dotnet"
# (name, the sample's top folder, the add-in project inside it). The Excel-DNA samples (commit ba5732c7) that use RTD
# (ExcelRtdServer, XlCall.RTD, IRtdServer) or async (ExcelAsyncUtil.Run/Observe, native ExcelAsyncHandle, Task
# registration, QueueAsMacro), per docs/plan/exceldna-samples.tsv; the ExcelDna.Testing projects drive Excel itself and the
# Archive .dna files compile their source at load, which Excel-DNA does only on .NET Framework.
SAMPLES = [
    ("AsyncHelloWorld", "AsyncHelloWorld", "AsyncHelloWorld/AsyncHelloWorld.csproj"),
    ("AsyncBatch", "AsyncBatch", "AsyncBatch/AsyncBatch.csproj"),
    ("AsyncThreadSafe", "AsyncThreadSafe", "AsyncThreadSafe/AsyncThreadSafe.csproj"),
    ("AsyncAwaitMacro", "AsyncAwaitMacro", "AsyncAwaitMacro.csproj"),
    ("BatchedFunctionCalls", "BatchedFunctionCalls", "BatchedFunctionCalls.csproj"),
    ("HttpClient", "HttpClient", "HttpClient.csproj"),
    ("LimitedConcurrencyAsync", "LimitedConcurrencyAsync", "LimitedConcurrencyAsync.csproj"),
    ("LosslessObservable", "LosslessObservable", "LosslessObservable/LosslessObservable.csproj"),
    ("ObjectHandles", "ObjectHandles", "ObjectHandles.csproj"),
    ("Registration.Sample", "Registration", "Registration.Sample/Registration.Sample.csproj"),
    ("Registration.Sample.FSharp", "Registration", "Registration.Sample.FSharp/Registration.Sample.FSharp.fsproj"),
    ("Registration.Sample.VisualBasic", "Registration", "Registration.Sample.VisualBasic/Registration.Sample.VisualBasic.vbproj"),
    ("RtdArrayTest", "RtdArrayTest", "RtdArrayTest.csproj"),
    ("RtdClock-ExcelRtdServer", "RtdClocks", "RtdClock-ExcelRtdServer/RtdClock-ExcelRtdServer.csproj"),
    ("RtdClock-ExcelRtdServer-PreRegistered", "RtdClocks", "RtdClock-ExcelRtdServer-PreRegistered/RtdClock-ExcelRtdServer-PreRegistered.csproj"),
    ("RtdClock-IExcelObservable", "RtdClocks", "RtdClock-IExcelObservable/RtdClock-IExcelObservable.csproj"),
    ("RtdClock-Rx", "RtdClocks", "RtdClock-Rx/RtdClock-Rx.csproj"),
    ("RtdClock-Rx-Registration", "RtdClocks", "RtdClock-Rx-Registration/RtdClock-Rx-Registration.csproj"),
    ("RtdClockVB-ExcelRtdServer", "RtdClocksVB", "RtdClockVB-ExcelRtdServer/RtdClockVB-ExcelRtdServer.vbproj"),
    ("RtdPerformance-v032", "RtdPerformance", "v032/RtdPerformance-v032.csproj"),
    ("RtdPerformance-v110", "RtdPerformance", "v110/RtdPerformance-v110.csproj"),
    ("Uploader", "Uploader", "Uploader.csproj"),
    # Beyond live data and async: information functions, libraries from NuGet, plain functions.
    ("GetInfoFunctions", "GetInfoFunctions", "GetInfoFunctions.csproj"),
    ("Sample", "Testing", "TestingSample/Sample/Sample.csproj"),
    ("UsingLog4Net", "UsingLog4Net", "UsingLog4Net.csproj"),
    # DNA Calc's own examples of panes, a ribbon and events (crates/calc-form-pane/dotnet), which need no change.
    ("OrderPane", OWN, "OrderPane/OrderPane.csproj"),
    ("HtmlPaneExample", OWN, "HtmlPaneExample/HtmlPaneExample.csproj"),
    ("Data", OWN, "Data/Data.csproj"),
    ("RibbonExample", OWN, "RibbonExample/RibbonExample.csproj"),
    ("SaveCheck", OWN, "SaveCheck/SaveCheck.csproj"),
    ("WebViewPane", OWN, "WebViewPane/WebViewPane.csproj"),
    ("PortedForms", OWN, "PortedForms/PortedForms.csproj"),
]
REPLACED = {"exceldna.addin", "exceldna.integration"}
# Excel's own object library is COM. DnaCalc.Excel.AddIn has the same names (build.sh packs it from `cargo xtask object-library`).
OBJECTS = {"exceldna.interop"}


def retarget(project):
    """Rewrite one project file in the copy; returns its ExcelAddIn* properties."""
    ET.register_namespace("", "")
    text = open(project, encoding="utf-8-sig").read()
    root = ET.fromstring(text)
    props = {}
    for group in root.findall("PropertyGroup"):
        for prop in list(group):
            if prop.tag in ("TargetFramework", "TargetFrameworks", "UseWindowsForms", "UseWPF"):
                group.remove(prop)
            elif prop.tag.startswith("ExcelAddIn"):
                props[prop.tag] = (prop.text or "").strip()
    for group in root.findall("ItemGroup"):
        condition = group.get("Condition", "")
        if "net4" in condition:
            root.remove(group)
            continue
        group.attrib.pop("Condition", None)
        for item in list(group):
            if item.tag == "PackageReference" and item.get("Include", "").lower() in REPLACED:
                group.remove(item)
            elif item.tag == "PackageReference" and item.get("Include", "").lower() in OBJECTS:
                item.set("Include", "DnaCalc.Excel.AddIn")
                item.set("Version", "0.1.0-linux")
    group = ET.SubElement(root, "PropertyGroup")
    for tag, value in [("TargetFramework", "net10.0"), ("EnableWindowsTargeting", "true"), ("NoWarn", "$(NoWarn);CA1416;NU1701"),
                       ("GenerateDocumentationFile", "false")]:
        ET.SubElement(group, tag).text = value
    items = ET.SubElement(root, "ItemGroup")
    ET.SubElement(items, "PackageReference", Include="ExcelDna.AddIn.Linux", Version="0.1.0-linux")
    ET.ElementTree(root).write(project, encoding="utf-8", xml_declaration=False)
    return props


def write_dna(project, props):
    name = os.path.splitext(os.path.basename(project))[0]
    assembly = name
    dna = os.path.join(os.path.dirname(project), f"{name}-AddIn.dna")
    if os.path.exists(dna):
        return
    flag = lambda key: "true" if props.get(key, "").lower() == "true" else "false"
    with open(dna, "w", encoding="utf-8") as f:
        f.write(f'<DnaLibrary Name="{name} Add-In" RuntimeVersion="v6.0">\n'
                f'  <ExternalLibrary Path="{assembly}.dll" ExplicitExports="{flag("ExcelAddInExplicitExports")}" '
                f'ExplicitRegistration="{flag("ExcelAddInExplicitRegistration")}" ComServer="{flag("ExcelAddInComServer")}" '
                f'LoadFromBytes="true" Pack="true" />\n</DnaLibrary>\n')


def main():
    samples = os.path.expanduser(os.environ.get("EXCELDNA_SAMPLES", "~/work/exceldna-samples"))
    out = os.path.expanduser(os.environ.get("EXCELDNA_OUT", "~/work/exceldna-linux-build"))
    feed = os.path.join(out, "nupkg")
    wanted = set(sys.argv[1:])
    rows = []
    for name, top, relative in SAMPLES:
        if wanted and name not in wanted:
            continue
        base = os.path.join(out, "samples", name)
        if os.path.isdir(base):
            shutil.rmtree(base)
        src = os.path.join(base, "src")
        own = top == OWN
        top = os.path.join(REPOSITORY, "crates", top) if own else os.path.join(samples, top)
        shutil.copytree(top, src, ignore=shutil.ignore_patterns("bin", "obj", ".vs"))
        for folder, _, files in os.walk(src):
            for file in files:
                if not own and re.search(r"\.(cs|vb|fs)proj$", file):
                    project = os.path.join(folder, file)
                    props = retarget(project)
                    write_dna(project, props)
        project = os.path.join(src, relative)
        log = os.path.join(base, "build.log")
        result = subprocess.run(
            ["dotnet", "build", project, "-f", "net10.0", "-c", "Release", "-o", os.path.join(base, "bin"), "-v", "q", "-nologo",
             f"-p:RestoreSources={feed};https://api.nuget.org/v3/index.json",
             f"-p:RestorePackagesPath={os.path.join(out, 'nuget-packages')}"],
            capture_output=True, text=True, env=dict(os.environ, DOTNET_CLI_TELEMETRY_OPTOUT="1", DOTNET_NOLOGO="1"))
        open(log, "w").write(result.stdout + result.stderr)
        packed = os.path.join(base, "bin", "packed")
        xlls = sorted(os.listdir(packed)) if os.path.isdir(packed) else []
        # Our own projects name their add-in themselves.
        main = xlls[0] if own and xlls else os.path.splitext(os.path.basename(relative))[0] + ".xll"
        if result.returncode == 0 and main in xlls:
            rows.append((name, "built", os.path.join(packed, main)))
        else:
            errors = sorted({re.sub(r"^.*?: error ", "error ", l).split(" [")[0] for l in (result.stdout + result.stderr).splitlines() if ": error " in l})
            rows.append((name, "failed", "; ".join(errors[:4]) or f"exit {result.returncode}, no packed .xll"))
        print("\t".join(rows[-1]), flush=True)
    path = os.path.join(out, "samples", "build.tsv")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "a" if wanted else "w") as f:
        for row in rows:
            f.write("\t".join(row) + "\n")


if __name__ == "__main__":
    main()
