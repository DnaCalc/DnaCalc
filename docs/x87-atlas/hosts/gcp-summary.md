# x87 atlas on six Google Cloud CPU families (bead dc-gj1cr.12)

Spot VMs `<family>-standard-4`, project dnacalc-hw, us-central1-a, Debian 12 (debian-12-bookworm-v20261202), static musl
build of `tools/x87-atlas` run by `tools/x87-atlas/gcp/run-gcp.sh`. Every VM was deleted by the script; the final
`gcloud compute instances list` printed "Listed 0 items". No family was skipped. `selftest` passed on all six
(30 fixed facts, 72,000 exact rows). Guests report microcode 0xffffffff (the hypervisor hides it).

| host dir | machine | CPU as cpuid reports it (family/model/stepping) |
|---|---|---|
| gcp-n2 | n2 | Intel Xeon @ 2.80GHz, 6/85/7 (Cascade Lake) |
| gcp-n2d | n2d | AMD EPYC 7B13, 25/1/0 (Milan, Zen 3) |
| gcp-c3 | c3 | Intel Xeon Platinum 8481C, 6/143/8 (Sapphire Rapids) |
| gcp-c3d | c3d | AMD EPYC 9B14, 25/17/1 (Genoa, Zen 4) |
| gcp-c4 | c4 | Intel Xeon Platinum 8581C, 6/207/2 (model 207 is Emerald Rapids, not Granite Rapids as the bead guessed) |
| gcp-c4d | c4d | AMD EPYC 9B45, 26/2/1 (Turin, Zen 5) |

## Which hosts give identical answer digests

Canary: the 862 (instruction, set, control word) digest lines every host has (kode-fi and xladn hold the older 862-line
version; the others 886). Deep: the 1,024 walks that eight hosts have (dna-firehorse and kode-fi/xladn have no deep.tsv).
Settle: the table with `#` lines removed.

Groups (all digests equal inside a group, for the instruction named):

| group | hosts | canary | deep | settle |
|---|---|---|---|---|
| A | dna-firehorse (EPYC Rome), windows-ryzen-4800h, gcp-n2d, gcp-c3d, gcp-c4d | one answer set | (4800h, n2d, c3d, c4d) one set | one |
| B | gcp-n2, gcp-c3, gcp-c4 | one set, differs from A on F2XM1, FCOS, FPATAN, FPTAN, FSIN, FSINCOS, FYL2X, FYL2XP1 | (with dna-koderbot) one set | one |
| C | dna-koderbot (Haswell), xladn | same as B on F2XM1, FCOS, FPATAN, FSIN, FYL2X, FYL2XP1; differs from B on FPTAN and FSINCOS | same as B | differs from B |
| D | kode-fi (EPYC Rome, older 862-line canary) | same as A except FPTAN and FSINCOS | none | differs from A |

Per instruction, canary (862 common lines):

| instruction | lines | identical across all 11 hosts? | split |
|---|---|---|---|
| F2XM1 | 13 | no | {A + kode-fi} vs {B + C} |
| FCOS | 14 | no | {A + kode-fi} vs {B + C} |
| FSIN | 14 | no | {A + kode-fi} vs {B + C} |
| FPATAN | 15 | no | {A + kode-fi} vs {B + C} |
| FYL2X | 15 | no | {A + kode-fi} vs {B + C} |
| FYL2XP1 | 13 | no | {A + kode-fi} vs {B + C} |
| FPTAN | 14 | no | A ; B ; C ; kode-fi (four answers) |
| FSINCOS | 14 | no | A ; B ; C ; kode-fi (four answers) |
| the other 66 of the 74 (FADD, FMUL, FDIV, FPREM, FPREM1, FRNDINT, FSCALE, FABS, FCHS, FCOM, FCOMI, FLD*, FILD*, FIADD*, FISTP*, FISTTP*, FBLD, FBSTP, the memory forms and the constants) | 6-12 each | yes | none |

Deep (FYL2X, FPTAN; 256 walks each): {gcp-c3d, gcp-c4d, gcp-n2d, windows-ryzen-4800h} equal; {gcp-n2, gcp-c3, gcp-c4,
dna-koderbot} equal; the two sets differ on both instructions.

## Reading

- Vendor decides the transcendental answers, not the generation: the three Google Intel parts (Cascade Lake, Sapphire
  Rapids, Emerald Rapids) agree with each other and with Haswell (dna-koderbot) on F2XM1, FSIN, FCOS, FPATAN, FYL2X,
  FYL2XP1 and on FYL2X/FPTAN deep; the three Google AMD parts (Zen 3, 4, 5) agree with Zen 2 (dna-firehorse, Ryzen 4800H)
  on all of them. So Zen 2 to Zen 5 and Haswell to Emerald Rapids each give one answer set on those six instructions.
- FPTAN and FSINCOS split Haswell/xladn from the newer Intel parts (gcp-n2/c3/c4), so Intel is not one set for those two.
  The kode-fi difference on FPTAN/FSINCOS is against a canary of the older version; whether it is the host or the
  version is not decided here.
- Everything else (arithmetic, comparison, load, store, constants, scale, remainder, rounding) is identical on all 11 hosts.

Comparison script: the digests are the `hw_digest` (canary) and `answer_digest` (deep) columns of each host's tsv.
