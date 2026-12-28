# DNA Calc on every system

GitHub lends public repositories its standard machines at no cost. Govert asked on 28 December 2026 to make maximal use of them for
testing on Windows, Linux and the Mac. This page says what runs there and how to start and read it.

There is no Excel on these machines. So a run does not say whether DNA Calc matches Excel, except where Excel's answers are already
kept in this repository. It says whether DNA Calc is the same everywhere.

## The systems

| Name | Machine at GitHub | Processor |
|---|---|---|
| `windows-x64` | `windows-2025` | Intel or AMD |
| `windows-arm64` | `windows-11-arm` | ARM |
| `linux-x64` | `ubuntu-24.04` | Intel or AMD. The others are compared with it |
| `linux-arm64` | `ubuntu-24.04-arm` | ARM |
| `mac-arm64` | `macos-26` | Apple M |
| `mac-x64` | `macos-26-intel` | Intel |

## The workflows

| Workflow | What for |
|---|---|
| `every-system` | All tests, on each system. The commands are in `tools/xtask/src/systems.rs`; the workflow holds no test logic |
| `mac-numerics` | The last bits of the functions on the Mac, a program of its own |
| `dotnet-for-add-ins` | Which .NET add-ins get on a Windows machine without .NET |
| `ci` | The old check of every push. It stays switched off |

Start one by hand and read its page under Actions:

```sh
gh api -X POST repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/dispatches -f ref=master -f 'inputs[parts]=tests'
```

The part `libraries` tries the packages of a release, `inputs[source]`. To try packages before they are released, give a commit and
let it make them first:

```sh
gh api -X POST repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/dispatches -f ref=master -f 'inputs[parts]=libraries' \
  -f 'inputs[source]=<commit>' -f 'inputs[build]=true'
```

The job "the systems compared" has the result: how many tests passed on each system, and each test that failed with the systems it
failed on. A test that failed once and then passed alone is listed under "now and then". `failures.md` in the files of each job has the reasons.

## Rules

- Everything in a run can be read by anyone. Only our own code and test data that is already public: no real workbooks of other
  people, no formulas that crash Excel, nothing from a private repository, no names or addresses.
- No secrets and no signing keys. Nothing is released or published from there.
- Never on a pull request, and not on a push.
- Only the standard machines. The larger ones cost money.
- An account has 20 machines at once, 5 of them Macs, and 6 hours for a job. `every-system` takes at most two Macs and `mac-numerics` three.
