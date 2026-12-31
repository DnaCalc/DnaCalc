# The .NET walkthrough stops before the first example in a fresh directory

**Dead end for a first run.** Linux x64, .NET SDK 10.0.116, both NuGet packages from `libraries-v0.3.1` (package commit `acc14436c7841b54be57c6c4e8afca6860dace9e`). Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Download both .nupkg files to one folder. Start in a fresh working directory with a clean NuGet configuration. I used only a local feed.
2. Follow `docs/guide/libraries/csharp.md` or either package’s README. Run `dotnet nuget add source /path/to/packages --name dnacalc`, substituting the absolute download directory.
3. Run `dotnet add package DnaCalc.Excel`.

**Observed** — Adding the source succeeds. The second command stops with “Could not find any project” and the current directory. The next section immediately starts using the package.

**Expected** — Tell readers to start inside an existing .NET 10 project, or create a console project first. For a standalone trial, say to put the successive examples together in Program.cs and run the project. After `dotnet new console --no-restore` the same package command worked, and all 23 output lines matched the guide.

**Reproduction** — 2/2 fresh directories with independent local package configurations. This is a missing setup step for a newcomer.
