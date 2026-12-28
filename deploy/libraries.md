# Publishing the libraries

`cargo xtask libraries` makes and tries the packages; the nightly build on dna-koderbot does that each night and keeps them in
`~/nightly-build/libraries`. It publishes nothing. Publishing needs the owner's yes for each place, and the account is the
owner's: an agent never gets a password or a key. The rules were checked on 27 December 2026.

A version number can be used once. None of these places takes the same version of a package again, not after a deletion either.
So each upload needs a new version. The libraries have one of their own, apart from the programs': `version` in `js/package.json`, and
the same in `DnaCalc.psd1`.

| Place | Package | The owner needs | The upload |
|---|---|---|---|
| GitHub release of `DnaCalc/DnaCalc` | all files, with `SHA256SUMS` | nothing new: a yes to a tag `libraries-v<version>` | an agent, after the yes |
| [PyPI](https://pypi.org/account/register/) | `dnacalc`: one wheel each for Linux, 64-bit and 32-bit Windows | an account with two-factor sign-in, and an API token for the whole account (a new project has no token of its own yet) | `python3 -m twine upload dnacalc-<version>-*.whl` |
| [NuGet](https://www.nuget.org/users/account/LogOn) | `DnaCalc`, then `DnaCalc.Excel` | a Microsoft account, a nuget.org account, and an API key with the scope Push and the pattern `DnaCalc*`, which lasts 30 days at most; the page Upload needs no key | on the page Upload, or `dotnet nuget push DnaCalc.<version>.nupkg --source https://api.nuget.org/v3/index.json --api-key …` |
| [npm](https://www.npmjs.com/signup) | `dnacalc` | an account with two-factor sign-in | `npm login`, then `npm publish dnacalc-<version>.tgz --access public` |
| [PowerShell Gallery](https://www.powershellgallery.com/) | `DnaCalc` | a Microsoft account, a gallery account and its API key | `Publish-PSResource -Path DnaCalc -Repository PSGallery -ApiKey …`, on the unpacked zip file |
| [crates.io](https://crates.io/) | none of these libraries: see below | a GitHub account, an e-mail address confirmed in the settings there, and an API token with the scopes `publish-new` and `publish-update` | `cargo login`, then `cargo publish` |

- **Names.** A name belongs to whoever uploads first, and none is reserved. Nobody has looked whether these are free, because a
  look can be seen by others; the owner looks when signing in. PyPI and npm take the first upload as the claim. NuGet
  also reserves a prefix such as `DnaCalc` for an owner who asks.
- **Order.** GitHub first, because the others link to it. Then NuGet, PyPI and npm in any order, and the PowerShell Gallery last.
- **Sizes.** PyPI takes files up to 100 MB and NuGet up to about 250 MB; the largest package has about 110 MB and the largest wheel 36 MB.
- **crates.io** takes Rust source, not a finished library, 10 MB for each crate, and every crate it depends on must be there too. The
  engine is many crates that change together, so Rust programs take it from the repository. A crate that stands alone can go there.
- **All files at once.** PyPI refuses more files for a release that is older than 14 days, so upload the three wheels together.
- **Later without keys.** PyPI, NuGet and npm also accept uploads straight from a GitHub workflow, with no key stored anywhere. That
  needs a workflow on GitHub, and those are switched off for this repository (owner, 2026-10-20).
- **Signing.** The Windows libraries are not signed. That does not stop a package, but Windows can warn about a downloaded DLL.
- **Licences.** Each package carries `LICENSE` and `THIRD-PARTY-NOTICES`, with the texts of every crate linked in. The code that the
  licence review named as a problem was replaced or settled (dc-ysl.2, closed).
