# The C# guide's Excel-DNA names fail to compile after installing the recommended package

**Dead end for reusing Excel-DNA code.** Linux x64, .NET 10. Both NuGet packages from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. C# guide at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. In an empty folder run `dotnet new console --no-restore`. Use a NuGet configuration with external sources cleared. Put the two released .nupkg files in a separate folder.
2. As in `docs/guide/libraries/csharp.md`, run `dotnet nuget add source /path/to/packages --name dnacalc` with that folder's absolute path. In the project file put `<ExcelDnaNames>true</ExcelDnaNames>` inside the PropertyGroup per “With Excel-DNA”. Run `dotnet add package DnaCalc.Excel`.
3. Use [Aliases.cs](cases/Aliases.cs) as Program.cs. Run `dotnet run`. This tests the guide's division error with the short name and checks the two other types.
4. In the same project run `dotnet add package DnaCalc`, then `dotnet run` again.

**Observed** — The first build fails with CS0246 for all three names, ExcelError, ExcelEmpty and ExcelMissing. Both libraries have been restored. The second run prints True three times without any change to the program or the property.

**Expected** — The guide says DnaCalc.Excel brings in DnaCalc and that the property makes the three names available. It should mention that enabling those names needs a direct reference to DnaCalc as well. Only after step 4 did the generated NuGet targets import the package's `build/DnaCalc.targets`, which reads that property and supplies the aliases.

**Reproduction** — 2/2 independent fresh projects, each with its own local package cache. Both controls passed. This happens after creating a working project and is separate from [the missing project step](dotnet-first-project.md).
