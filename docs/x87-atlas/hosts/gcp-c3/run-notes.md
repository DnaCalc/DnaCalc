# gcp-c3 run notes
- machine type: c3-standard-4, spot, zone us-central1-a, project dnacalc-hw
- image: family debian-12 (debian-12-bookworm-v20261202)
- run: 2026-12-07T08:45:32Z, tool built --release --target x86_64-unknown-linux-musl at commit 11c2691e9
- cpu and microcode as the guest's /proc/cpuinfo reports them under the hypervisor:
    model name	: Intel(R) Xeon(R) Platinum 8481C CPU @ 2.70GHz
    microcode	: 0xffffffff
    os: Debian GNU/Linux 12 (bookworm)
    6.1.0-57-cloud-amd64
- files: cpu.txt selftest.txt settle.txt canary.tsv deep.tsv bench.txt (probes only; no microcode extraction, dumps, debug modes or side channels)
