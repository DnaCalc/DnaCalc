# gcp-n2 run notes
- machine type: n2-standard-4, spot, zone us-central1-a, project dnacalc-hw
- image: family debian-12 (debian-12-bookworm-v20261202)
- run: 2026-12-07T08:42:57Z, tool built --release --target x86_64-unknown-linux-musl at commit eaa0cb5e0
- cpu and microcode as the guest's /proc/cpuinfo reports them under the hypervisor:
    model name	: Intel(R) Xeon(R) CPU @ 2.80GHz
    microcode	: 0xffffffff
    os: Debian GNU/Linux 12 (bookworm)
    6.1.0-57-cloud-amd64
- files: cpu.txt selftest.txt settle.txt canary.tsv deep.tsv bench.txt (probes only; no microcode extraction, dumps, debug modes or side channels)
