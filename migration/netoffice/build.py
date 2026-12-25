#!/usr/bin/env python3
"""Fetch NetOffice's Excel samples and build them as they are: python3 build.py <folder>

Needs git and a .NET SDK, on Windows or Linux. Their projects are of the old form, which only Visual Studio builds, so each gets one
of today's form beside it with the same sources, resources, names and NetOffice version. <folder>/addins.tsv lists what was
built: the add-in's ProgID, class id, class, assembly name and file, and the controls for its task panes as class|class id."""
import json, os, re, subprocess, sys, uuid
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
NS = "{http://schemas.microsoft.com/developer/msbuild/2003}"
PROJECT = """<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net472</TargetFramework>
    <OutputType>Library</OutputType>
    <PlatformTarget>AnyCPU</PlatformTarget>
    <RootNamespace>{root}</RootNamespace>
    <AssemblyName>{name}</AssemblyName>
    <GenerateAssemblyInfo>false</GenerateAssemblyInfo>
    <EnableDefaultItems>false</EnableDefaultItems>
    <AutoGenerateBindingRedirects>false</AutoGenerateBindingRedirects>
    <GenerateResourceUsePreserializedResources>true</GenerateResourceUsePreserializedResources>
    <IntermediateOutputPath>dnacalc/obj/</IntermediateOutputPath>
    <OutputPath>dnacalc/bin/</OutputPath>
    <AppendTargetFrameworkToOutputPath>false</AppendTargetFrameworkToOutputPath>
    <NoWarn>$(NoWarn);NU1701;NU1702;MSB3277;CS0618;NETSDK1137</NoWarn>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Microsoft.NETFramework.ReferenceAssemblies" Version="1.0.3" PrivateAssets="all" />
    <PackageReference Include="System.Resources.Extensions" Version="8.0.0" />
{packages}
    <Reference Include="System.Windows.Forms" />
    <Reference Include="System.Drawing" />
{references}
{items}
  </ItemGroup>
</Project>
"""


def run(*command, **more):
    subprocess.run(command, check=True, **more)


def main(folder):
    folder = os.path.abspath(folder)
    said = json.load(open(os.path.join(HERE, "samples.json"), encoding="utf-8"))
    source = os.path.join(folder, "Samples")
    if not os.path.isdir(source):
        run("git", "init", "-q", source)
        run("git", "-C", source, "fetch", "-q", "--depth", "1", said["repository"], said["commit"])
    run("git", "-C", source, "checkout", "-q", "-f", said["commit"])
    built = []
    for path in said["projects"]:
        path = os.path.join(source, *path.split("/"))
        at = os.path.dirname(path)
        old = ET.parse(path)
        one = lambda tag: next(e.text for e in old.iter(NS + tag) if e.text)
        items = []
        for kind in ("Compile", "EmbeddedResource"):
            for item in old.iter(NS + kind):
                name = item.get("Include")
                here = name.replace("\\", os.sep)
                code = here[:-5] + ".cs"
                more = f' DependentUpon="{os.path.basename(code)}"' if here.endswith(".resx") and os.path.exists(os.path.join(at, code)) else ""
                items.append(f'    <{kind} Include="{here}"{more} />')
        packages = [f'    <PackageReference Include="{p.get("id")}" Version="{p.get("version")}" />'
                    for p in ET.parse(os.path.join(at, "packages.config")).iter("package")]
        references = [f'    <Reference Include="{r.get("Include")}" />' for r in old.iter(NS + "Reference")
                      if r.get("Include") in ("System.Web", "System.Data", "System.Xml", "System.Configuration")]
        if any(r.get("Include").lower().startswith("extensibility") for r in old.iter(NS + "Reference")):
            items.append(f'    <Compile Include="{os.path.join(HERE, "Extensibility.cs")}" />')
        name = one("AssemblyName")
        project = os.path.join(at, "dnacalc.csproj")
        with open(project, "w", encoding="utf-8") as out:
            out.write(PROJECT.format(root=one("RootNamespace"), name=name, packages="\n".join(packages),
                                     references="\n".join(references), items="\n".join(items)))
        run("dotnet", "build", project, "-c", "Release", "-v", "q", "-nologo", stdout=sys.stderr)
        code = open(os.path.join(at, "Addin.cs"), encoding="utf-8-sig").read()
        space = re.search(r"namespace\s+([\w.]+)", code).group(1)
        version = re.search(r'^\[assembly: AssemblyVersion\("([\d.]+)"\)', open(os.path.join(at, "Properties", "AssemblyInfo.cs"), encoding="utf-8-sig").read(), re.M).group(1)
        # regasm would register these too, with a class id that .NET makes from the name. Any other does as well.
        controls = [f"{space}.{found}|{str(uuid.uuid5(uuid.NAMESPACE_DNS, space + '.' + found)).upper()}" for file in sorted(os.listdir(at)) if file.endswith(".cs")
                    for found in re.findall(r"class (\w+)\s*:\s*(?:System\.Windows\.Forms\.)?UserControl", open(os.path.join(at, file), encoding="utf-8-sig").read())]
        built.append((re.search(r'ProgId\("([^"]+)"\)', code).group(1), re.search(r'Guid\("([^"]+)"\)', code).group(1).upper(),
                      space + ".Addin", f"{name}, Version={version}, Culture=neutral, PublicKeyToken=null",
                      os.path.join(at, "dnacalc", "bin", name + ".dll"), " ".join(controls)))
    with open(os.path.join(folder, "addins.tsv"), "w", encoding="utf-8") as out:
        out.writelines("\t".join(row) + "\n" for row in built)
    print(open(os.path.join(folder, "addins.tsv"), encoding="utf-8").read(), end="")


main(*sys.argv[1:])
