//! The platform class a witness judge or a generator batch ran on (PF.3, dc-cnd41;
//! docs/design/function-test-portfolio.md, section 7).
//!
//! A class is CalcFunc's x87 backend and, where the processor answers F2XM1, FYL2X, FPATAN and
//! FPTAN (the `hard` backend), the processor class of the x87 atlas: `hard/AMD-23-96` (Excel's
//! Ryzen, the reference), `hard/AMD-23-1`, `hard/INTEL-6-60`. The software models answer the same on
//! every processor, and the hybrid backends differ from them only in operations both do exactly,
//! so `hybrid-amd` and `soft-amd` are one class, and so are the two Intel ones.
//!
//! The host fingerprint and its key are the atlas's (docs/x87-atlas/HARNESS.md, section 4: vendor,
//! family, model, stepping, CPUID leaf 1 EAX, brand string, hypervisor vendor, microcode revision
//! and operating system; the key is the SHA-256 of their canonical JSON). They are read here from
//! the harness's own side: xtask-harness is native-only, and the calculation code never asks which
//! processor it runs on (the os-imports scan denies it in portable packages). The atlas's
//! `hw::fingerprint` (tools/x87-atlas, outside the workspace) reads the same fields.

use calc_verdict::sha256_hex;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The atlas fingerprint of the host, as field name and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub fields: BTreeMap<&'static str, String>,
}

/// Family, model and stepping from CPUID leaf 1 EAX, with the extended family and model applied
/// as the vendors' manuals give them (family 15 adds the extended family; families 6 and 15 take
/// the extended model).
pub fn family_model_stepping(eax: u32) -> (u32, u32, u32) {
    let base_family = (eax >> 8) & 0xf;
    let base_model = (eax >> 4) & 0xf;
    let family = if base_family == 0xf {
        base_family + ((eax >> 20) & 0xff)
    } else {
        base_family
    };
    let model = if base_family == 0xf || base_family == 6 {
        base_model | (((eax >> 16) & 0xf) << 4)
    } else {
        base_model
    };
    (family, model, eax & 0xf)
}

impl Fingerprint {
    /// A fingerprint from what CPUID and the operating system report.
    pub fn from_parts(
        vendor: &str,
        eax: u32,
        brand: &str,
        hypervisor: &str,
        microcode: &str,
        os: &str,
    ) -> Fingerprint {
        let (family, model, stepping) = family_model_stepping(eax);
        let fields = BTreeMap::from([
            ("vendor", vendor.to_owned()),
            ("family", family.to_string()),
            ("model", model.to_string()),
            ("stepping", stepping.to_string()),
            ("cpuid_1_eax", format!("{eax:08x}")),
            ("brand", brand.to_owned()),
            ("hypervisor", hypervisor.to_owned()),
            ("microcode", microcode.to_owned()),
            ("os", os.to_owned()),
        ]);
        Fingerprint { fields }
    }

    /// This host's fingerprint; `None` off x86-64, where no backend asks the processor.
    pub fn of_host() -> Option<Fingerprint> {
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::x86_64::__cpuid;
            let text = |regs: &[u32]| -> String {
                let bytes: Vec<u8> = regs.iter().flat_map(|r| r.to_le_bytes()).collect();
                String::from_utf8_lossy(&bytes)
                    .trim_matches(char::from(0))
                    .trim()
                    .to_owned()
            };
            // Every x86-64 processor has CPUID; leaves above the reported maximum are not read.
            let (l0, l1, max_ext) = (__cpuid(0), __cpuid(1), __cpuid(0x8000_0000).eax);
            let hypervisor = if (l1.ecx >> 31) & 1 == 1 {
                let h = __cpuid(0x4000_0000);
                text(&[h.ebx, h.ecx, h.edx])
            } else {
                "-".to_owned()
            };
            let brand = if max_ext >= 0x8000_0004 {
                let regs: Vec<u32> = (0x8000_0002u32..=0x8000_0004)
                    .flat_map(|leaf| {
                        let r = __cpuid(leaf);
                        [r.eax, r.ebx, r.ecx, r.edx]
                    })
                    .collect();
                text(&regs)
            } else {
                "-".to_owned()
            };
            Some(Fingerprint::from_parts(
                &text(&[l0.ebx, l0.edx, l0.ecx]),
                l1.eax,
                &brand,
                &hypervisor,
                &os_microcode().unwrap_or_else(|| "unknown".to_owned()),
                std::env::consts::OS,
            ))
        }
        #[cfg(not(target_arch = "x86_64"))]
        None
    }

    /// The atlas's processor class label: `INTEL-6-60`, `AMD-23-1`, `AMD-23-96`.
    pub fn label(&self) -> String {
        let vendor = match self.fields["vendor"].as_str() {
            "GenuineIntel" => "INTEL".to_owned(),
            "AuthenticAMD" => "AMD".to_owned(),
            other => other
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_uppercase(),
        };
        format!(
            "{vendor}-{}-{}",
            self.fields["family"], self.fields["model"]
        )
    }

    /// The atlas host key: SHA-256 of the fingerprint's canonical JSON (sorted names, no
    /// insignificant whitespace).
    pub fn host_key(&self) -> String {
        let canonical = serde_json::to_string(&self.fields).expect("text fields serialise");
        sha256_hex(canonical.as_bytes())
    }
}

/// The microcode revision as the operating system reports it to user mode (Linux: /proc/cpuinfo).
fn os_microcode() -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("microcode"))?;
    Some(line.split(':').nth(1)?.trim().to_owned())
}

/// The platform class of a run with `backend` (`calc_func::x87_backend_name()`) on the host with
/// `fingerprint`: `hard/<label>` where the processor answers the four, the software model's class
/// otherwise.
pub fn class(backend: &str, fingerprint: Option<&Fingerprint>) -> String {
    match backend {
        "hard" => format!(
            "hard/{}",
            fingerprint.map_or_else(|| "unknown".to_owned(), Fingerprint::label)
        ),
        "hybrid-amd" | "soft-amd" => "soft-amd".to_owned(),
        "hybrid-intel" | "soft-intel" => "soft-intel".to_owned(),
        other => other.to_owned(),
    }
}

/// The platform of a run for its report: class, backend, host key and fingerprint.
pub fn report(backend: &str, fingerprint: Option<&Fingerprint>) -> Value {
    json!({
        "class": class(backend, fingerprint),
        "backend": backend,
        "host_key": fingerprint.map(Fingerprint::host_key),
        "fingerprint": fingerprint.map(|f| &f.fields),
    })
}

/// The class of a run of this process's own CalcFunc on this host.
pub fn this_process() -> (String, Value) {
    let fingerprint = Fingerprint::of_host();
    let backend = calc_func::x87_backend_name();
    (
        class(backend, fingerprint.as_ref()),
        report(backend, fingerprint.as_ref()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three hosts of the atlas's records (docs/x87-atlas/hosts/*/settle.txt): their CPUID
    /// leaf 1 EAX gives the class labels the design uses.
    #[test]
    fn the_atlas_hosts_get_their_class_labels() {
        for (eax, vendor, label, stepping) in [
            (0x000306c1, "GenuineIntel", "INTEL-6-60", "1"),
            (0x00800f12, "AuthenticAMD", "AMD-23-1", "2"),
            (0x00860f01, "AuthenticAMD", "AMD-23-96", "1"),
        ] {
            let fp = Fingerprint::from_parts(vendor, eax, "brand", "-", "0x1", "linux");
            assert_eq!(fp.label(), label);
            assert_eq!(fp.fields["stepping"], stepping);
            assert_eq!(class("hard", Some(&fp)), format!("hard/{label}"));
            assert_eq!(class("hybrid-amd", Some(&fp)), "soft-amd");
            assert_eq!(class("soft-amd", Some(&fp)), "soft-amd");
            assert_eq!(class("hybrid-intel", Some(&fp)), "soft-intel");
            assert_eq!(class("soft-intel", None), "soft-intel");
        }
        assert_eq!(class("hard", None), "hard/unknown");
    }

    /// The key is the SHA-256 of the sorted, compact JSON of the nine fields, so a change of any
    /// field (here the microcode revision, which a hypervisor can hide) is a new host key.
    #[test]
    fn the_host_key_hashes_the_canonical_fingerprint() {
        let koderbot = Fingerprint::from_parts(
            "GenuineIntel",
            0x000306c1,
            "Intel Core Processor (Haswell, no TSX)",
            "KVMKVMKVM",
            "0x1",
            "linux",
        );
        let canonical = r#"{"brand":"Intel Core Processor (Haswell, no TSX)","cpuid_1_eax":"000306c1","family":"6","hypervisor":"KVMKVMKVM","microcode":"0x1","model":"60","os":"linux","stepping":"1","vendor":"GenuineIntel"}"#;
        assert_eq!(koderbot.host_key(), sha256_hex(canonical.as_bytes()));
        let other = Fingerprint::from_parts(
            "GenuineIntel",
            0x000306c1,
            "Intel Core Processor (Haswell, no TSX)",
            "KVMKVMKVM",
            "0x2",
            "linux",
        );
        assert_ne!(koderbot.host_key(), other.host_key());
        assert_eq!(koderbot.label(), other.label());
        let report = report("hard", Some(&koderbot));
        assert_eq!(report["class"], "hard/INTEL-6-60");
        assert_eq!(report["host_key"], koderbot.host_key());
        assert_eq!(report["fingerprint"]["cpuid_1_eax"], "000306c1");
    }

    /// The harness links CalcFunc with its default features: on x86-64 the processor answers the
    /// four, and the class names this host's processor.
    #[test]
    fn this_process_names_its_backend_and_host() {
        let (class, report) = this_process();
        #[cfg(target_arch = "x86_64")]
        {
            assert_eq!(report["backend"], "hard");
            let label = Fingerprint::of_host().unwrap().label();
            assert_eq!(class, format!("hard/{label}"));
            assert_eq!(report["host_key"].as_str().map(str::len), Some(64));
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            assert_eq!(report["backend"], "soft-amd");
            assert_eq!(class, "soft-amd");
            assert!(report["host_key"].is_null());
        }
    }
}
