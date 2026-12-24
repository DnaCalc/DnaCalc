//! `cargo xtask workbook-fuzz files`: seeded, structure-aware fuzzing of the four untrusted file-reader
//! surfaces (`xlsx`/`xlsm`, `xlsb`, `xls` BIFF2–8, and `vbaProject.bin`, `dc-pun36`).
//!
//! Exercises the real product open/load routes (`calc_doc::open`, `calc_doc::open_with_password`,
//! `calc_doc::load`, `calc_doc::read_session`, `calc_doc::legacy_workbook_report`,
//! `calc_vba::read_office_project` + `OfficeProject::portability_report`, and
//! `calcvba_ovba::{read_project, cfb::Compound::open}`) across both outer container mutations and
//! valid-CRC/CFB repacked inner XML, XLSB record, BIFF record, and MS-OVBA stream mutations.
//! Any panic (`catch_unwind`), single-input hang (watchdog thread), or empty refusal string fails
//! the run and writes the offending payload under `<out>/crashes/`.

use calc_doc::model::value::{IdAllocator, SheetId};
use calc_doc::{
    MemorySource, OpenPolicy, PackageRead, SourceModule, SourceModuleKind, read_session,
    source_vba_package, write_vba_project,
};
use calc_vba::office::PortabilityHost;
use calc_verdict::sha256_hex;
use calcvba_ovba::cfb::{Compound, EntryKind};
use calcvba_ovba::cfb_write::{Node, write as write_cfb};
use serde_json::{Value, json};
use smart_fuzz::Rng;
use std::collections::BTreeMap;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const USAGE: &str = "cargo xtask workbook-fuzz files [--target all|xlsx|xlsb|xls|vba] \
[--seconds <S>] [--cases-per-target <N>] [--seed <N>] [--hang-ms <MS>] \
[--corpus <dir>]... [--max-corpus-files <N>] [--out <dir>] [--dump-case <target>:<index>]";

const ONECALC_SESSION_NS: &str = "https://schemas.dnacalc.com/onecalc/session/2026";
const MAX_FIXTURE_SEED_BYTES: u64 = 512 * 1024;
/// The largest corpus file kept in memory as a seed for mutation.
const MAX_CORPUS_SEED_BYTES: u64 = 2 * 1024 * 1024;
/// The largest corpus file read verbatim (one at a time, never all held at once).
const MAX_CORPUS_VERBATIM_BYTES: u64 = 64 * 1024 * 1024;
/// Corpus files per reader kept in memory as seeds for mutation.
const CORPUS_MUTATION_SEEDS: usize = 48;
const MAX_MUTATED_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReaderTarget {
    Xlsx,
    Xlsb,
    Xls,
    Vba,
}

impl ReaderTarget {
    pub const ALL: [Self; 4] = [Self::Xlsx, Self::Xlsb, Self::Xls, Self::Vba];

    pub fn name(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Xlsb => "xlsb",
            Self::Xls => "xls",
            Self::Vba => "vba",
        }
    }

    fn parse_list(spec: &str) -> Result<Vec<Self>, String> {
        if spec.eq_ignore_ascii_case("all") {
            return Ok(Self::ALL.to_vec());
        }
        let mut out = Vec::new();
        for item in spec.split(',') {
            let t = match item.trim().to_ascii_lowercase().as_str() {
                "xlsx" | "xlsm" => Self::Xlsx,
                "xlsb" => Self::Xlsb,
                "xls" | "biff" => Self::Xls,
                "vba" | "vbaproject" => Self::Vba,
                other => return Err(format!("unknown reader target {other:?}")),
            };
            if !out.contains(&t) {
                out.push(t);
            }
        }
        if out.is_empty() {
            return Err("--target requires at least one target".into());
        }
        Ok(out)
    }
}

#[derive(Clone, Debug)]
pub struct ReaderFuzzConfig {
    pub targets: Vec<ReaderTarget>,
    pub seconds: Option<u64>,
    pub cases_per_target: Option<usize>,
    pub seed: u64,
    pub hang_ms: u64,
    pub corpus_dirs: Vec<PathBuf>,
    pub max_corpus_files: usize,
    pub workspace_root: PathBuf,
    pub out_dir: PathBuf,
    /// Write the input of one case (`<out>/case-<target>-<index>.bin`) instead of running: how
    /// an input that ended the process (`<out>/progress.txt` names the last one) is recovered.
    pub dump_case: Option<(ReaderTarget, usize)>,
}

impl Default for ReaderFuzzConfig {
    fn default() -> Self {
        Self {
            targets: ReaderTarget::ALL.to_vec(),
            seconds: None,
            cases_per_target: None,
            seed: 20261206,
            hang_ms: 8_000,
            corpus_dirs: Vec::new(),
            max_corpus_files: 600,
            workspace_root: PathBuf::from("."),
            out_dir: PathBuf::from("target/fuzz/readers"),
            dump_case: None,
        }
    }
}

pub fn parse_args(raw: &[String]) -> Result<ReaderFuzzConfig, String> {
    let mut cfg = ReaderFuzzConfig::default();
    let mut it = raw.iter();
    while let Some(arg) = it.next() {
        let mut next_val = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--target" => cfg.targets = ReaderTarget::parse_list(&next_val()?)?,
            "--seconds" => {
                let s: u64 = next_val()?
                    .parse()
                    .map_err(|_| "--seconds needs a positive integer")?;
                if s == 0 {
                    return Err("--seconds must be > 0".into());
                }
                cfg.seconds = Some(s);
            }
            "--cases-per-target" => {
                let n: usize = next_val()?
                    .parse()
                    .map_err(|_| "--cases-per-target needs a positive integer")?;
                if n == 0 {
                    return Err("--cases-per-target must be > 0".into());
                }
                cfg.cases_per_target = Some(n);
            }
            "--seed" => {
                cfg.seed = next_val()?
                    .parse()
                    .map_err(|_| "--seed needs an unsigned integer")?;
            }
            "--hang-ms" => {
                let ms: u64 = next_val()?
                    .parse()
                    .map_err(|_| "--hang-ms needs a positive integer")?;
                if ms < 50 {
                    return Err("--hang-ms must be >= 50".into());
                }
                cfg.hang_ms = ms;
            }
            "--corpus" => cfg.corpus_dirs.push(PathBuf::from(next_val()?)),
            "--max-corpus-files" => {
                cfg.max_corpus_files = next_val()?
                    .parse()
                    .map_err(|_| "--max-corpus-files needs an integer")?;
            }
            "--out" => cfg.out_dir = PathBuf::from(next_val()?),
            "--dump-case" => {
                let value = next_val()?;
                let (target, index) = value
                    .split_once(':')
                    .ok_or("--dump-case needs <target>:<index>")?;
                let targets = ReaderTarget::parse_list(target)?;
                let [target] = targets[..] else {
                    return Err("--dump-case names one target".into());
                };
                let index = index
                    .parse()
                    .map_err(|_| "--dump-case needs a case index")?;
                cfg.dump_case = Some((target, index));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if cfg.seconds.is_none() && cfg.cases_per_target.is_none() {
        cfg.cases_per_target = Some(600);
    }
    Ok(cfg)
}

#[derive(Clone, Debug, Default)]
pub struct TargetStats {
    pub seeds: usize,
    /// Corpus files sampled for this reader, each read verbatim.
    pub corpus_files: usize,
    pub unpacked_seeds: usize,
    pub verbatim_executed: usize,
    pub mutated_executed: usize,
    pub opened_ok: usize,
    pub loaded_ok: usize,
    pub typed_refusals: usize,
    pub panics: usize,
    pub hangs: usize,
    /// Cases whose resident memory grew past [`MEMORY_LIMIT_BYTES`] (Linux).
    pub memory: usize,
    /// Cases that took over an eighth of the hang limit (each in `slow.jsonl`).
    pub slow: usize,
    pub empty_refusals: usize,
    pub max_case_ms: f64,
    pub elapsed_seconds: f64,
    pub stream_sha256: String,
}

impl TargetStats {
    pub fn total_executed(&self) -> usize {
        self.verbatim_executed + self.mutated_executed
    }

    pub fn failed(&self) -> usize {
        self.panics + self.hangs + self.memory + self.empty_refusals
    }

    fn to_json(&self) -> Value {
        json!({
            "seeds": self.seeds,
            "corpus_files": self.corpus_files,
            "unpacked_seeds": self.unpacked_seeds,
            "verbatim_executed": self.verbatim_executed,
            "mutated_executed": self.mutated_executed,
            "total_executed": self.total_executed(),
            "opened_ok": self.opened_ok,
            "loaded_ok": self.loaded_ok,
            "typed_refusals": self.typed_refusals,
            "panics": self.panics,
            "hangs": self.hangs,
            "memory": self.memory,
            "slow": self.slow,
            "empty_refusals": self.empty_refusals,
            "max_case_ms": self.max_case_ms,
            "elapsed_seconds": self.elapsed_seconds,
            "stream_sha256": self.stream_sha256,
        })
    }
}

#[derive(Clone, Debug)]
pub struct CrashRecord {
    pub target: String,
    pub kind: String,
    pub case_index: usize,
    pub sha256: String,
    pub detail: String,
    pub artifact: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ReaderFuzzReport {
    pub seed: u64,
    pub hang_ms: u64,
    pub elapsed_seconds: f64,
    pub by_target: BTreeMap<String, TargetStats>,
    pub crashes: Vec<CrashRecord>,
}

impl ReaderFuzzReport {
    pub fn ok(&self) -> bool {
        self.crashes.is_empty() && self.by_target.values().all(|s| s.failed() == 0)
    }

    pub fn total_executed(&self) -> usize {
        self.by_target
            .values()
            .map(TargetStats::total_executed)
            .sum()
    }
}

#[derive(Clone)]
struct Seed {
    label: String,
    bytes: Vec<u8>,
    from_corpus: bool,
}

#[derive(Clone)]
struct UnpackedZipSeed {
    parts: Vec<(String, Vec<u8>)>,
}

#[derive(Clone)]
struct UnpackedCfbSeed {
    streams: Vec<(String, Vec<u8>)>,
}

struct SeedPools {
    raw: BTreeMap<ReaderTarget, Vec<Seed>>,
    /// The sampled corpus files of each reader, read verbatim one at a time.
    corpus: BTreeMap<ReaderTarget, Vec<PathBuf>>,
    zip_parts: BTreeMap<ReaderTarget, Vec<UnpackedZipSeed>>,
    cfb_streams: BTreeMap<ReaderTarget, Vec<UnpackedCfbSeed>>,
}

// ---------------------------------------------------------------------------
// Minimal CRC-32 and stored-ZIP packer for valid-CRC inner-part fuzzing
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn pack_stored_zip(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    let count = parts.len().min(u16::MAX as usize);
    for (name, payload) in parts.iter().take(count) {
        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let crc = crc32(payload);
        let len = payload.len() as u32;

        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        for field in [20u16, 0, 0, 0, 0x21] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        for field in [crc, len, len] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        for field in [20u16, 20, 0, 0, 0, 0x21] {
            central.extend_from_slice(&field.to_le_bytes());
        }
        for field in [crc, len, len] {
            central.extend_from_slice(&field.to_le_bytes());
        }
        for field in [name_bytes.len() as u16, 0, 0, 0, 0] {
            central.extend_from_slice(&field.to_le_bytes());
        }
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    for field in [0u16, 0, count as u16, count as u16] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Extract uncompressed ZIP entries directly from a seed archive (works for both `.xlsx` and `.xlsb`
/// before XLSB conversion rewrites `.bin` parts into `.xml`).
fn extract_zip_parts(archive: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    if archive.len() < 22 || &archive[..4] != b"PK\x03\x04" {
        return None;
    }
    let search_from = archive.len().saturating_sub(65_557);
    let eocd = (search_from..=archive.len() - 22)
        .rev()
        .find(|&at| archive[at..at + 4] == [0x50, 0x4B, 0x05, 0x06])?;
    let count = usize::from(u16::from_le_bytes([archive[eocd + 10], archive[eocd + 11]]));
    let cd_offset = u32::from_le_bytes(archive[eocd + 16..eocd + 20].try_into().ok()?) as usize;
    if cd_offset >= eocd || count == 0 || count > 256 {
        return None;
    }
    let mut parts = Vec::with_capacity(count);
    let mut at = cd_offset;
    for _ in 0..count {
        if at + 46 > eocd || archive[at..at + 4] != [0x50, 0x4B, 0x01, 0x02] {
            return None;
        }
        let method = u16::from_le_bytes([archive[at + 10], archive[at + 11]]);
        let comp_size = u32::from_le_bytes(archive[at + 20..at + 24].try_into().ok()?) as usize;
        let uncomp_size = u32::from_le_bytes(archive[at + 24..at + 28].try_into().ok()?) as usize;
        let name_len = usize::from(u16::from_le_bytes([archive[at + 28], archive[at + 29]]));
        let extra_len = usize::from(u16::from_le_bytes([archive[at + 30], archive[at + 31]]));
        let comment_len = usize::from(u16::from_le_bytes([archive[at + 32], archive[at + 33]]));
        let local = u32::from_le_bytes(archive[at + 42..at + 46].try_into().ok()?) as usize;
        let name_end = at.checked_add(46)?.checked_add(name_len)?;
        if name_end > eocd || uncomp_size > 1_048_576 {
            return None;
        }
        let name = std::str::from_utf8(&archive[at + 46..name_end])
            .ok()?
            .to_owned();
        if local + 30 > archive.len() || archive[local..local + 4] != [0x50, 0x4B, 0x03, 0x04] {
            return None;
        }
        let l_name = usize::from(u16::from_le_bytes([
            archive[local + 26],
            archive[local + 27],
        ]));
        let l_extra = usize::from(u16::from_le_bytes([
            archive[local + 28],
            archive[local + 29],
        ]));
        let start = local
            .checked_add(30)?
            .checked_add(l_name)?
            .checked_add(l_extra)?;
        let end = start.checked_add(comp_size)?;
        let raw = archive.get(start..end)?;
        let decoded = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 1_048_576).ok()?,
            _ => return None,
        };
        parts.push((name, decoded));
        at = name_end.checked_add(extra_len)?.checked_add(comment_len)?;
    }
    Some(parts)
}

fn extract_cfb_streams(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let cfb = Compound::open(bytes).ok()?;
    let mut streams = Vec::new();
    for entry in cfb.entries() {
        if entry.kind == EntryKind::Stream && entry.size <= 1_048_576 {
            let data = cfb.read_entry(entry).ok()?;
            streams.push((entry.path.clone(), data));
        }
    }
    (!streams.is_empty()).then_some(streams)
}

fn pack_cfb_streams(streams: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    fn insert(nodes: &mut Vec<(String, Node)>, parts: &[&str], data: Vec<u8>) {
        let Some((first, rest)) = parts.split_first() else {
            return;
        };
        if rest.is_empty() {
            if !nodes.iter().any(|(n, _)| n.eq_ignore_ascii_case(first)) {
                nodes.push(((*first).to_owned(), Node::Stream(data)));
            }
            return;
        }
        let pos = match nodes
            .iter()
            .position(|(n, node)| n.eq_ignore_ascii_case(first) && matches!(node, Node::Storage(_)))
        {
            Some(pos) => pos,
            None => {
                if nodes.iter().any(|(n, _)| n.eq_ignore_ascii_case(first)) {
                    return;
                }
                nodes.push(((*first).to_owned(), Node::Storage(Vec::new())));
                nodes.len() - 1
            }
        };
        if let Node::Storage(kids) = &mut nodes[pos].1 {
            insert(kids, rest, data);
        }
    }
    let mut root = Vec::new();
    for (path, data) in streams {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if !parts.is_empty() {
            insert(&mut root, &parts, data.clone());
        }
    }
    write_cfb(root)
}

// ---------------------------------------------------------------------------
// Seed collection (built-ins + workspace tests/ fixtures + read-only corpus)
// ---------------------------------------------------------------------------

fn builtin_seeds() -> Vec<(ReaderTarget, Seed)> {
    let mut out = Vec::new();
    let modules = [
        SourceModule {
            name: "Mod1",
            kind: SourceModuleKind::Standard,
            source: "Public Function Twice(x As Double) As Double\r\n    Twice = x * 2\r\nEnd Function\r\n",
        },
        SourceModule {
            name: "Cls1",
            kind: SourceModuleKind::Class,
            source: "Public Value As Long\r\n",
        },
    ];
    if let Ok(vba) = write_vba_project(&modules) {
        out.push((
            ReaderTarget::Vba,
            Seed {
                label: "builtin:vbaProject.bin".into(),
                bytes: vba,
                from_corpus: false,
            },
        ));
    }
    if let Ok(xlsm) = source_vba_package(&modules) {
        out.push((
            ReaderTarget::Xlsx,
            Seed {
                label: "builtin:source_vba.xlsm".into(),
                bytes: xlsm,
                from_corpus: false,
            },
        ));
    }
    // Minimal raw BIFF4 worksheet stream + BIFF8 compound file
    let biff4 = [
        &[0x09, 0x04, 0x06, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00][..],
        &[0x42, 0x00, 0x02, 0x00, 0xE4, 0x04][..],
        &[0x03, 0x02, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00][..],
        &1.5f64.to_le_bytes()[..],
        &[0x0A, 0x00, 0x00, 0x00][..],
    ]
    .concat();
    out.push((
        ReaderTarget::Xls,
        Seed {
            label: "builtin:raw_biff4.xls".into(),
            bytes: biff4,
            from_corpus: false,
        },
    ));
    if let Some(cfb_xls) = pack_cfb_streams(&[(
        "Workbook".into(),
        [
            &[
                0x09, 0x08, 0x10, 0x00, 0x00, 0x06, 0x05, 0x00, 0xBB, 0x0D, 0xCC, 0x07, 0, 0, 0, 0,
                0, 0, 0, 0,
            ][..],
            &[
                0x85, 0x00, 0x08, 0x00, 0x2A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, b'S',
            ][..],
            &[0x0A, 0x00, 0x00, 0x00][..],
            &[
                0x09, 0x08, 0x10, 0x00, 0x00, 0x06, 0x10, 0x00, 0xBB, 0x0D, 0xCC, 0x07, 0, 0, 0, 0,
                0, 0, 0, 0,
            ][..],
            &[0x03, 0x02, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x00][..],
            &42.0f64.to_le_bytes()[..],
            &[0x0A, 0x00, 0x00, 0x00][..],
        ]
        .concat(),
    )]) {
        out.push((
            ReaderTarget::Xls,
            Seed {
                label: "builtin:biff8.xls".into(),
                bytes: cfb_xls,
                from_corpus: false,
            },
        ));
    }
    // Minimal XLSB package
    let wb_bin = [
        &[0x83, 0x01, 0x00][..], // BrtBeginBook
        &[0x8F, 0x01, 0x00][..], // BrtBeginBundleShs
        &[
            0x9C, 0x01, 0x16, 0, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, b'r', 0, b'I', 0, b'd', 0, b'1',
            0, 1, 0, 0, 0, b'S', 0,
        ][..], // BrtBundleSh
        &[0x90, 0x01, 0x00][..], // BrtEndBundleShs
        &[0x84, 0x01, 0x00][..], // BrtEndBook
    ]
    .concat();
    let sh_bin = [
        &[0x81, 0x01, 0x00][..], // BrtBeginSheet
        &[0x91, 0x01, 0x00][..], // BrtBeginSheetData
        &[
            0x00, 0x11, 0, 0, 0, 0, 0, 0, 0, 0, 0x2C, 0x01, 0, 0, 0, 0, 0, 0, 0,
        ][..], // BrtRowHdr
        &[
            0x05, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xF0, 0x3F,
        ][..], // BrtCellReal 1.0
        &[0x92, 0x01, 0x00][..], // BrtEndSheetData
        &[0x82, 0x01, 0x00][..], // BrtEndSheet
    ]
    .concat();
    let xlsb_parts = vec![
        (
            "[Content_Types].xml".into(),
            br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/><Override PartName="/xl/worksheets/sheet1.bin" ContentType="application/vnd.ms-excel.worksheet"/></Types>"#.to_vec(),
        ),
        (
            "_rels/.rels".into(),
            br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.bin"/></Relationships>"#.to_vec(),
        ),
        (
            "xl/_rels/workbook.bin.rels".into(),
            br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#.to_vec(),
        ),
        ("xl/workbook.bin".into(), wb_bin),
        ("xl/worksheets/sheet1.bin".into(), sh_bin),
    ];
    out.push((
        ReaderTarget::Xlsb,
        Seed {
            label: "builtin:minimal.xlsb".into(),
            bytes: pack_stored_zip(&xlsb_parts),
            from_corpus: false,
        },
    ));
    out
}

fn classify_path(path: &Path) -> Option<ReaderTarget> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xlam" | "xltx" | "xltm" => Some(ReaderTarget::Xlsx),
        "xlsb" => Some(ReaderTarget::Xlsb),
        "xls" => Some(ReaderTarget::Xls),
        "bin"
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("vba")) =>
        {
            Some(ReaderTarget::Vba)
        }
        _ => None,
    }
}

fn collect_paths(dir: &Path, under_tests_only: bool, out: &mut Vec<(ReaderTarget, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            let name = entry.file_name();
            if name == "target" || name == ".git" || name == "node_modules" {
                continue;
            }
            subdirs.push(path);
        } else if ft.is_file() {
            if under_tests_only && !path.components().any(|c| c.as_os_str() == "tests") {
                continue;
            }
            if let Some(target) = classify_path(&path) {
                files.push((target, path));
            }
        }
    }
    subdirs.sort();
    files.sort_by(|a, b| a.1.cmp(&b.1));
    out.extend(files);
    for sub in subdirs {
        collect_paths(&sub, under_tests_only, out);
    }
}

fn harvest_seeds(cfg: &ReaderFuzzConfig) -> SeedPools {
    let mut raw: BTreeMap<ReaderTarget, Vec<Seed>> = BTreeMap::new();
    for t in ReaderTarget::ALL {
        raw.insert(t, Vec::new());
    }
    for (t, seed) in builtin_seeds() {
        raw.get_mut(&t).unwrap().push(seed);
    }

    // 1. Deterministic sample of workspace `tests/` fixtures across `crates/` and `tools/`.
    let mut fixture_paths = Vec::new();
    for top in ["crates", "tools"] {
        let dir = cfg.workspace_root.join(top);
        if dir.is_dir() {
            collect_paths(&dir, true, &mut fixture_paths);
        }
    }
    let mut by_target_paths: BTreeMap<ReaderTarget, Vec<PathBuf>> = BTreeMap::new();
    for (t, p) in fixture_paths {
        by_target_paths.entry(t).or_default().push(p);
    }
    for (t, paths) in by_target_paths {
        let cap = 72usize;
        let stride = (paths.len() / cap).max(1);
        for p in paths.into_iter().step_by(stride).take(cap) {
            let Ok(meta) = fs::metadata(&p) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_FIXTURE_SEED_BYTES {
                continue;
            }
            if let Ok(bytes) = fs::read(&p) {
                let label = p
                    .strip_prefix(&cfg.workspace_root)
                    .unwrap_or(&p)
                    .display()
                    .to_string();
                maybe_extract_vba_seed(
                    &label,
                    &bytes,
                    false,
                    raw.get_mut(&ReaderTarget::Vba).unwrap(),
                );
                raw.get_mut(&t).unwrap().push(Seed {
                    label,
                    bytes,
                    from_corpus: false,
                });
            }
        }
    }

    // 2. Deterministic sample of any user-supplied read-only `--corpus` directories: every
    // sampled file is read verbatim, and the first few of each reader also seed mutation.
    let mut rng = Rng::tagged(cfg.seed, "readers/corpus-sample");
    let mut corpus: BTreeMap<ReaderTarget, Vec<PathBuf>> = BTreeMap::new();
    for corpus_dir in &cfg.corpus_dirs {
        let mut found = Vec::new();
        collect_paths(corpus_dir, false, &mut found);
        if found.is_empty() || cfg.max_corpus_files == 0 {
            continue;
        }
        // Partial Fisher-Yates deterministic sample up to `max_corpus_files`.
        let take = cfg.max_corpus_files.min(found.len());
        for i in 0..take {
            let j = i + rng.below(found.len() - i);
            found.swap(i, j);
        }
        for (t, p) in found.into_iter().take(take) {
            let Ok(meta) = fs::metadata(&p) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_CORPUS_VERBATIM_BYTES {
                continue;
            }
            let paths = corpus.entry(t).or_default();
            if paths.len() < CORPUS_MUTATION_SEEDS
                && meta.len() <= MAX_CORPUS_SEED_BYTES
                && let Ok(bytes) = fs::read(&p)
            {
                let label = format!("corpus:{}", p.display());
                maybe_extract_vba_seed(
                    &label,
                    &bytes,
                    true,
                    raw.get_mut(&ReaderTarget::Vba).unwrap(),
                );
                raw.get_mut(&t).unwrap().push(Seed {
                    label,
                    bytes,
                    from_corpus: true,
                });
            }
            paths.push(p);
        }
    }

    // 3. Pre-unpack inner ZIP parts and CFB streams for fast structure-aware mutation.
    let mut zip_parts: BTreeMap<ReaderTarget, Vec<UnpackedZipSeed>> = BTreeMap::new();
    let mut cfb_streams: BTreeMap<ReaderTarget, Vec<UnpackedCfbSeed>> = BTreeMap::new();
    for t in [ReaderTarget::Xlsx, ReaderTarget::Xlsb] {
        let unpacked = raw[&t]
            .iter()
            .take(64)
            .filter_map(|s| extract_zip_parts(&s.bytes).map(|parts| UnpackedZipSeed { parts }))
            .collect();
        zip_parts.insert(t, unpacked);
    }
    for t in [ReaderTarget::Xls, ReaderTarget::Vba] {
        let unpacked = raw[&t]
            .iter()
            .take(64)
            .filter_map(|s| {
                extract_cfb_streams(&s.bytes).map(|streams| UnpackedCfbSeed { streams })
            })
            .collect();
        cfb_streams.insert(t, unpacked);
    }

    SeedPools {
        raw,
        corpus,
        zip_parts,
        cfb_streams,
    }
}

fn maybe_extract_vba_seed(label: &str, bytes: &[u8], from_corpus: bool, vba_out: &mut Vec<Seed>) {
    if vba_out.len() >= 192 {
        return;
    }
    if let Some(parts) = extract_zip_parts(bytes) {
        for (name, payload) in parts {
            if name.to_ascii_lowercase().ends_with("vbaproject.bin") && !payload.is_empty() {
                vba_out.push(Seed {
                    label: format!("{label}#{name}"),
                    bytes: payload,
                    from_corpus,
                });
                return;
            }
        }
    } else if let Ok(cfb) = Compound::open(bytes)
        && let Ok(Some(sub)) = cfb.extract_storage("_VBA_PROJECT_CUR")
    {
        vba_out.push(Seed {
            label: format!("{label}#_VBA_PROJECT_CUR"),
            bytes: sub,
            from_corpus,
        });
    }
}

// ---------------------------------------------------------------------------
// Byte-level & Structure-aware Mutators
// ---------------------------------------------------------------------------

const INTERESTING_U16: [u16; 12] = [0, 1, 2, 7, 8, 9, 12, 0x00FF, 0x3FFF, 0x4000, 0x7FFF, 0xFFFF];
const INTERESTING_U32: [u32; 16] = [
    0,
    1,
    16_383,
    16_384,
    65_535,
    65_536,
    1_048_575,
    1_048_576,
    0x4000_0000,
    0x7FF0_0000, // RK +Inf
    0x7FF8_0000, // RK qNaN
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFC,
    0xFFFF_FFFE,
    0xFFFF_FFFF,
];
const INTERESTING_U64: [u64; 8] = [
    0,
    0x8000_0000_0000_0000, // -0.0
    0x7FF0_0000_0000_0000, // +Inf
    0xFFF0_0000_0000_0000, // -Inf
    0x7FF8_0000_0000_0000, // qNaN
    0x7FF0_0000_0000_0001, // sNaN
    0x7FE0_0000_0000_0000, // near DBL_MAX
    0xFFFF_FFFF_FFFF_FFFF,
];

fn mutate_raw_bytes(buf: &mut Vec<u8>, rng: &mut Rng) {
    if buf.is_empty() {
        buf.extend_from_slice(&rng.next_u64().to_le_bytes());
        return;
    }
    let ops = 1 + rng.below(6);
    for _ in 0..ops {
        if buf.is_empty() {
            break;
        }
        match rng.below(8) {
            // Bit flip
            0 => {
                let at = rng.below(buf.len());
                buf[at] ^= 1u8 << rng.below(8);
            }
            // Byte overwrite
            1 => {
                let at = rng.below(buf.len());
                buf[at] = (rng.next_u64() & 0xFF) as u8;
            }
            // Interesting u16 overwrite
            2 if buf.len() >= 2 => {
                let at = rng.below(buf.len() - 1);
                let v = *rng.pick(&INTERESTING_U16);
                buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
            }
            // Interesting u32 / RK overwrite
            3 if buf.len() >= 4 => {
                let at = rng.below(buf.len() - 3);
                let v = *rng.pick(&INTERESTING_U32);
                buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            // Interesting IEEE-754 u64 (NaN/Inf/-0.0) overwrite
            4 if buf.len() >= 8 => {
                let at = rng.below(buf.len() - 7);
                let v = *rng.pick(&INTERESTING_U64);
                buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
            }
            // Truncate
            5 => {
                let new_len = rng.below(buf.len());
                buf.truncate(new_len);
            }
            // Delete slice
            6 if buf.len() > 4 => {
                let start = rng.below(buf.len() - 1);
                let max_del = (buf.len() - start).min(64);
                let del = 1 + rng.below(max_del);
                buf.drain(start..start + del);
            }
            // Duplicate / insert small chunk
            _ if buf.len() + 64 <= MAX_MUTATED_BYTES => {
                let src = rng.below(buf.len());
                let len = 1 + rng.below((buf.len() - src).min(48));
                let chunk = buf[src..src + len].to_vec();
                let dst = rng.below(buf.len() + 1);
                buf.splice(dst..dst, chunk);
            }
            _ => {}
        }
    }
}

const XML_SNIPPETS: &[&[u8]] = &[
    b"4294967295",
    b"1048577",
    // The last row's index and a million: a chart point or `ptCount` that far (dc-pun36).
    b"1048575",
    b"1000000",
    b"0",
    b"-1",
    b"NaN",
    b"INF",
    b"-INF",
    b"XFD1048577",
    b"ZZZ9999999",
    b"_xFFFF_",
    b"_xD800_",
    b"<!DOCTYPE x [<!ENTITY a \"b\">]>",
    b"<extLst><ext/></extLst>",
    b"<autoSortScope/>",
    b"t=\"shared\" si=\"4294967295\"",
    b"t=\"array\" ref=\"XFD1048576:A1\"",
    b"t=\"dataTable\" ref=\"A1:XFD1048576\" r1=\"XFD1048577\"",
];

fn mutate_xml_part(xml: &mut Vec<u8>, rng: &mut Rng) {
    if xml.is_empty() {
        xml.extend_from_slice(*rng.pick(XML_SNIPPETS));
        return;
    }
    let ops = 1 + rng.below(4);
    for _ in 0..ops {
        match rng.below(4) {
            // Replace a quoted attribute value `"..."` with a hostile XML snippet
            0 => {
                let quotes: Vec<usize> = xml
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &b)| (b == b'"').then_some(i))
                    .collect();
                if quotes.len() >= 2 {
                    let pair = rng.below(quotes.len() / 2) * 2;
                    let (a, b) = (quotes[pair], quotes[pair + 1]);
                    if a < b && xml.len() + 64 <= MAX_MUTATED_BYTES {
                        let snippet = *rng.pick(XML_SNIPPETS);
                        xml.splice(a + 1..b, snippet.iter().copied());
                    }
                } else {
                    mutate_raw_bytes(xml, rng);
                }
            }
            // Splice a snippet at a `<` tag boundary
            1 => {
                let tags: Vec<usize> = xml
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &b)| (b == b'<').then_some(i))
                    .collect();
                if !tags.is_empty() && xml.len() + 64 <= MAX_MUTATED_BYTES {
                    let at = *rng.pick(&tags);
                    let snippet = *rng.pick(XML_SNIPPETS);
                    xml.splice(at..at, snippet.iter().copied());
                }
            }
            // Truncate mid-stream to exercise unexpected XML EOF
            2 if rng.percent(35) => {
                let cut = rng.below(xml.len());
                xml.truncate(cut);
            }
            _ => mutate_raw_bytes(xml, rng),
        }
    }
}

fn encode_xlsb_record(kind: u16, body: &[u8], out: &mut Vec<u8>) {
    if kind < 0x80 {
        out.push(kind as u8);
    } else {
        out.push(((kind & 0x7F) as u8) | 0x80);
        out.push((kind >> 7) as u8);
    }
    let mut size = body.len();
    loop {
        let mut b = (size & 0x7F) as u8;
        size >>= 7;
        if size > 0 {
            b |= 0x80;
        }
        out.push(b);
        if size == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
}

fn decode_xlsb_records(data: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < data.len() && out.len() < 4096 {
        let mut kind = 0u32;
        for k in 0..2 {
            let b = *data.get(at)?;
            at += 1;
            kind |= u32::from(b & 0x7F) << (7 * k);
            if b & 0x80 == 0 {
                break;
            }
        }
        let mut size = 0usize;
        for k in 0..4 {
            let b = *data.get(at)?;
            at += 1;
            size |= usize::from(b & 0x7F) << (7 * k);
            if b & 0x80 == 0 {
                break;
            }
        }
        let end = at.checked_add(size)?;
        if end > data.len() {
            return None;
        }
        out.push((kind as u16, data[at..end].to_vec()));
        at = end;
    }
    (!out.is_empty()).then_some(out)
}

fn synthesize_hostile_xlsb_record(rng: &mut Rng) -> (u16, Vec<u8>) {
    match rng.below(6) {
        // BrtFmlaNum (9) with random Rgce/RgbExtra tokens
        0 => {
            let mut b = Vec::new();
            b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes()); // col
            b.extend_from_slice(&0u32.to_le_bytes()); // style
            b.extend_from_slice(&(*rng.pick(&INTERESTING_U64)).to_le_bytes()); // cached f64
            b.extend_from_slice(&(rng.next_u64() as u16).to_le_bytes()); // flags
            let cce = 1 + rng.below(32);
            let cb = rng.below(24);
            b.extend_from_slice(&(cce as u32).to_le_bytes());
            for _ in 0..cce {
                b.push((rng.next_u64() & 0xFF) as u8);
            }
            b.extend_from_slice(&(cb as u32).to_le_bytes());
            for _ in 0..cb {
                b.push((rng.next_u64() & 0xFF) as u8);
            }
            (9, b)
        }
        // BrtRowHdr (0) with spans
        1 => {
            let mut b = Vec::new();
            b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&300u16.to_le_bytes());
            b.push(0);
            b.extend_from_slice(&0xFFFFu16.to_le_bytes());
            b.extend_from_slice(&1u32.to_le_bytes());
            b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
            b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
            (0, b)
        }
        // BrtCellRk (2) or BrtCellReal (5)
        2 => {
            let mut b = (*rng.pick(&INTERESTING_U32)).to_le_bytes().to_vec();
            b.extend_from_slice(&0u32.to_le_bytes());
            if rng.percent(50) {
                b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
                (2, b)
            } else {
                b.extend_from_slice(&(*rng.pick(&INTERESTING_U64)).to_le_bytes());
                (5, b)
            }
        }
        // BrtWsDim (148) / BrtMergeCell (176) / BrtTable (428)
        3 => {
            let kind = *rng.pick(&[148u16, 176, 428, 471]);
            let mut b = Vec::new();
            for _ in 0..9 {
                b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
            }
            (kind, b)
        }
        // BrtColInfo (60) / BrtPane (151) / BrtSel (152)
        4 => {
            let kind = *rng.pick(&[60u16, 137, 151, 152]);
            let mut b = Vec::new();
            for _ in 0..8 {
                b.extend_from_slice(&(*rng.pick(&INTERESTING_U32)).to_le_bytes());
            }
            (kind, b)
        }
        _ => {
            let kind = (rng.next_u64() & 0x07FF) as u16;
            let len = rng.below(40);
            let body: Vec<u8> = (0..len).map(|_| (rng.next_u64() & 0xFF) as u8).collect();
            (kind, body)
        }
    }
}

fn mutate_xlsb_part(part: &mut Vec<u8>, rng: &mut Rng) {
    if rng.percent(30) {
        mutate_raw_bytes(part, rng);
        return;
    }
    let Some(mut recs) = decode_xlsb_records(part) else {
        mutate_raw_bytes(part, rng);
        return;
    };
    let ops = 1 + rng.below(4);
    for _ in 0..ops {
        if recs.is_empty() {
            break;
        }
        match rng.below(4) {
            0 => {
                let idx = rng.below(recs.len());
                mutate_raw_bytes(&mut recs[idx].1, rng);
            }
            1 if recs.len() < 4096 => {
                let idx = rng.below(recs.len() + 1);
                recs.insert(idx, synthesize_hostile_xlsb_record(rng));
            }
            2 if recs.len() > 1 => {
                let idx = rng.below(recs.len());
                recs.remove(idx);
            }
            _ => {
                let idx = rng.below(recs.len());
                recs[idx].0 ^= 1u16 << rng.below(11);
            }
        }
    }
    part.clear();
    for (kind, body) in recs {
        if part.len() + body.len() + 8 > MAX_MUTATED_BYTES {
            break;
        }
        encode_xlsb_record(kind, &body, part);
    }
}

fn mutate_biff_stream(stream: &mut Vec<u8>, rng: &mut Rng) {
    if rng.percent(30) {
        mutate_raw_bytes(stream, rng);
        return;
    }
    let mut recs = Vec::new();
    let mut at = 0usize;
    while at + 4 <= stream.len() && recs.len() < 4096 {
        let id = u16::from_le_bytes([stream[at], stream[at + 1]]);
        let len = usize::from(u16::from_le_bytes([stream[at + 2], stream[at + 3]]));
        let end = (at + 4).saturating_add(len).min(stream.len());
        recs.push((id, stream[at + 4..end].to_vec()));
        at = end;
    }
    if recs.is_empty() {
        mutate_raw_bytes(stream, rng);
        return;
    }
    let ops = 1 + rng.below(4);
    for _ in 0..ops {
        match rng.below(5) {
            0 => {
                let idx = rng.below(recs.len());
                mutate_raw_bytes(&mut recs[idx].1, rng);
            }
            // Inject hostile BIFF records (FORMULA, SST, CONTINUE, FILEPASS, MSODRAWING, HLINK, DV, AUTOFILTER)
            1 if recs.len() < 4096 => {
                let id = *rng.pick(&[
                    0x0006u16, 0x0018, 0x002F, 0x003C, 0x009E, 0x00BD, 0x00EB, 0x00EC, 0x00FC,
                    0x01B0, 0x01B1, 0x01B8, 0x01BE, 0x0203, 0x0221, 0x027E, 0x04BC,
                ]);
                let len = rng.below(64);
                let mut body: Vec<u8> = (0..len).map(|_| (rng.next_u64() & 0xFF) as u8).collect();
                mutate_raw_bytes(&mut body, rng);
                let idx = rng.below(recs.len() + 1);
                recs.insert(idx, (id, body));
            }
            // Deeply nested OfficeArt container record (MSODRAWING / MSODRAWINGGROUP)
            2 if recs.len() < 4096 => {
                let depth = 1 + rng.below(120);
                let mut atom = Vec::new();
                for _ in 0..depth {
                    let mut next = 0x000Fu16.to_le_bytes().to_vec();
                    next.extend_from_slice(&0xF003u16.to_le_bytes());
                    next.extend_from_slice(&(atom.len() as u32).to_le_bytes());
                    next.extend_from_slice(&atom);
                    atom = next;
                }
                let id = if rng.percent(50) { 0x00EBu16 } else { 0x00EC };
                let idx = rng.below(recs.len() + 1);
                recs.insert(idx, (id, atom));
            }
            3 if recs.len() > 1 => {
                recs.remove(rng.below(recs.len()));
            }
            _ => {
                let idx = rng.below(recs.len());
                recs[idx].0 ^= 1u16 << rng.below(12);
            }
        }
    }
    stream.clear();
    for (id, body) in recs {
        let take = body.len().min(u16::MAX as usize);
        if stream.len() + take + 4 > MAX_MUTATED_BYTES {
            break;
        }
        stream.extend_from_slice(&id.to_le_bytes());
        stream.extend_from_slice(&(take as u16).to_le_bytes());
        stream.extend_from_slice(&body[..take]);
    }
}

fn mutate_vba_streams(streams: &mut Vec<(String, Vec<u8>)>, rng: &mut Rng) {
    if streams.is_empty() {
        return;
    }
    let idx = rng.below(streams.len());
    let (path, data) = &mut streams[idx];
    let lower = path.to_ascii_lowercase();
    if lower.ends_with("vba/dir") && rng.percent(50) {
        if let Ok(mut decompressed) = calcvba_ovba::compress::decompress(data, 512 * 1024) {
            mutate_raw_bytes(&mut decompressed, rng);
            *data = calcvba_ovba::compress::compress(&decompressed);
            return;
        }
    }
    mutate_raw_bytes(data, rng);
}

fn generate_candidate(target: ReaderTarget, pools: &SeedPools, rng: &mut Rng) -> (String, Vec<u8>) {
    let raw_pool = &pools.raw[&target];
    match target {
        ReaderTarget::Xlsx => {
            let unpacked = &pools.zip_parts[&target];
            if !unpacked.is_empty() && rng.percent(68) {
                let mut parts = rng.pick(unpacked).parts.clone();
                let count = 1 + rng.below(2);
                for _ in 0..count {
                    let idx = rng.below(parts.len());
                    mutate_xml_part(&mut parts[idx].1, rng);
                }
                return ("repacked:xlsx-xml".into(), pack_stored_zip(&parts));
            }
        }
        ReaderTarget::Xlsb => {
            let unpacked = &pools.zip_parts[&target];
            if !unpacked.is_empty() && rng.percent(75) {
                let mut parts = rng.pick(unpacked).parts.clone();
                let bin_indices: Vec<usize> = parts
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (n, _))| n.ends_with(".bin").then_some(i))
                    .collect();
                let idx = if !bin_indices.is_empty() && rng.percent(85) {
                    *rng.pick(&bin_indices)
                } else {
                    rng.below(parts.len())
                };
                mutate_xlsb_part(&mut parts[idx].1, rng);
                return ("repacked:xlsb-records".into(), pack_stored_zip(&parts));
            }
        }
        ReaderTarget::Xls => {
            let unpacked = &pools.cfb_streams[&target];
            if !unpacked.is_empty() && rng.percent(70) {
                let mut streams = rng.pick(unpacked).streams.clone();
                let idx = rng.below(streams.len());
                mutate_biff_stream(&mut streams[idx].1, rng);
                if let Some(packed) = pack_cfb_streams(&streams) {
                    return ("repacked:xls-biff".into(), packed);
                }
            }
        }
        ReaderTarget::Vba => {
            let unpacked = &pools.cfb_streams[&target];
            if !unpacked.is_empty() && rng.percent(70) {
                let mut streams = rng.pick(unpacked).streams.clone();
                mutate_vba_streams(&mut streams, rng);
                if let Some(packed) = pack_cfb_streams(&streams) {
                    return ("repacked:vba-cfb".into(), packed);
                }
            }
        }
    }
    let chosen = rng.pick(raw_pool);
    let mut bytes = chosen.bytes.clone();
    if bytes.len() > MAX_MUTATED_BYTES {
        bytes.truncate(MAX_MUTATED_BYTES);
    }
    mutate_raw_bytes(&mut bytes, rng);
    (chosen.label.clone(), bytes)
}

// ---------------------------------------------------------------------------
// Target Execution Routes (Real Product Paths)
// ---------------------------------------------------------------------------

/// How far one case may grow the resident memory (its peak over the memory before it) before
/// it is a finding: an input that asks for more is an allocation a reader does not bound.
const MEMORY_LIMIT_BYTES: u64 = 2 << 30;

/// Resets the process's peak resident memory (Linux `clear_refs` 5) and gives the resident
/// memory now, the base a case's peak is measured from; `None` where that is not possible.
#[cfg(target_os = "linux")]
fn reset_peak_memory() -> Option<u64> {
    fs::write("/proc/self/clear_refs", "5").ok()?;
    proc_status_bytes("VmRSS:")
}

/// The process's peak resident memory since [`reset_peak_memory`].
#[cfg(target_os = "linux")]
fn peak_memory() -> Option<u64> {
    proc_status_bytes("VmHWM:")
}

#[cfg(target_os = "linux")]
fn proc_status_bytes(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(field))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(not(target_os = "linux"))]
fn reset_peak_memory() -> Option<u64> {
    None
}

#[cfg(not(target_os = "linux"))]
fn peak_memory() -> Option<u64> {
    None
}

#[derive(Default)]
struct CaseOutcome {
    opened_ok: bool,
    loaded_ok: bool,
    typed_refusal: bool,
    empty_refusal: bool,
    /// Each route the case ran and its milliseconds, in order.
    phases: Vec<(&'static str, f64)>,
}

/// The route the running case is in, for the watchdog's report of a hang.
static PHASE: Mutex<&'static str> = Mutex::new("");

/// Runs one route of a case, recording its time and naming it as the running one.
fn timed<T>(out: &mut CaseOutcome, phase: &'static str, route: impl FnOnce() -> T) -> T {
    if let Ok(mut running) = PHASE.lock() {
        *running = phase;
    }
    let started = Instant::now();
    let result = route();
    out.phases
        .push((phase, started.elapsed().as_secs_f64() * 1000.0));
    result
}

fn check_err_display(err: &dyn std::fmt::Display, outcome: &mut CaseOutcome) {
    let text = err.to_string();
    if text.trim().is_empty() {
        outcome.empty_refusal = true;
    } else {
        outcome.typed_refusal = true;
    }
}

/// The largest input whose loaded workbook the lazily read routes run on: they read parts again,
/// which a large corpus file would pay for many times over.
const MAX_LAZY_ROUTE_BYTES: usize = 4 << 20;

/// The routes a host calls on a loaded workbook after the load, each reading parts again: the
/// calculation chain, the review people, and the workbook's and the first sheets' metadata checks
/// that rename, insert, delete and sort ask before they edit (they answer a value, never a
/// refusal, so a hostile part can only make them panic or hang); then a save of the workbook.
fn lazy_routes(out: &mut CaseOutcome, loaded: &calc_doc::LoadedWorkbook, bytes: &[u8]) {
    if bytes.len() > MAX_LAZY_ROUTE_BYTES {
        return;
    }
    timed(out, "lazy_routes", || {
        let _ = loaded.calc_chain();
        let _ = loaded.review_people();
        let _ = loaded.sheet_reference_metadata_supported();
        let _ = loaded.structure_protected();
        for sheet in loaded.sheets().iter().take(4) {
            let id = sheet.id();
            let _ = loaded.unread_sheet_reference(id, &["Sheet1".to_owned()]);
            let _ = loaded.cell_shift_metadata_supported(id, false);
            let _ = loaded.cell_sort_metadata_supported(id, true);
            let _ = loaded.sheet_places(id);
            let _ = loaded.review_drawing_shared(id);
        }
    });
    // Saving the workbook as opened (no edit): the route a host takes for Save after it opens a file.
    let saved = timed(out, "save", || {
        let snapshot = loaded.snapshot(loaded.model());
        let plan = calc_doc::prepare_save(&snapshot, &calc_doc::SavePolicy::default())
            .map_err(|e| e.to_string())?;
        let mut written = Vec::new();
        calc_doc::write(plan, &mut written).map_err(|e| e.to_string())?;
        Ok::<_, String>(written.len())
    });
    if let Err(error) = saved {
        check_err_display(&error, out);
    }
}

fn execute_target(target: ReaderTarget, bytes: &[u8], case_index: usize) -> CaseOutcome {
    let mut out = CaseOutcome::default();
    match target {
        ReaderTarget::Xlsx => {
            let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
            match timed(&mut out, "open", || {
                calc_doc::open(source, &OpenPolicy::default())
            }) {
                Ok(doc) => {
                    out.opened_ok = true;
                    let mut ids = IdAllocator::<SheetId>::new();
                    match timed(&mut out, "load", || calc_doc::load(&doc, &mut ids)) {
                        Ok(loaded) => {
                            out.loaded_ok = true;
                            lazy_routes(&mut out, &loaded, bytes);
                            if let Err(e) = timed(&mut out, "vba_project", || {
                                loaded.vba_project(&Default::default())
                            }) {
                                check_err_display(&e, &mut out);
                            }
                            if let Err(e) = timed(&mut out, "vba_document_names", || {
                                loaded.vba_document_names()
                            }) {
                                check_err_display(&e, &mut out);
                            }
                            for &cache_id in loaded.pivot_caches().caches.keys().take(4) {
                                if let Err(e) = timed(&mut out, "pivot_records", || {
                                    loaded.pivot_records(cache_id, 64)
                                }) {
                                    let text = format!("{e:?}");
                                    if text.trim().is_empty() {
                                        out.empty_refusal = true;
                                    } else {
                                        out.typed_refusal = true;
                                    }
                                }
                            }
                        }
                        Err(e) => check_err_display(&e, &mut out),
                    }
                }
                Err(e) => check_err_display(&e, &mut out),
            }
            if case_index % 4 == 0
                && let Err(e) = timed(&mut out, "read_session", || {
                    read_session(bytes.to_vec(), ONECALC_SESSION_NS)
                })
            {
                check_err_display(&e, &mut out);
            }
        }
        ReaderTarget::Xlsb => {
            let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
            match timed(&mut out, "open", || {
                calc_doc::open(source, &OpenPolicy::default())
            }) {
                Ok(doc) => {
                    out.opened_ok = true;
                    let mut ids = IdAllocator::<SheetId>::new();
                    match timed(&mut out, "load", || calc_doc::load(&doc, &mut ids)) {
                        Ok(loaded) => {
                            out.loaded_ok = true;
                            lazy_routes(&mut out, &loaded, bytes);
                            if let Err(e) = timed(&mut out, "vba_project", || {
                                loaded.vba_project(&Default::default())
                            }) {
                                check_err_display(&e, &mut out);
                            }
                            for &cache_id in loaded.pivot_caches().caches.keys().take(4) {
                                if let Err(e) = timed(&mut out, "pivot_records", || {
                                    loaded.pivot_records(cache_id, 64)
                                }) {
                                    let text = format!("{e:?}");
                                    if text.trim().is_empty() {
                                        out.empty_refusal = true;
                                    } else {
                                        out.typed_refusal = true;
                                    }
                                }
                            }
                        }
                        Err(e) => check_err_display(&e, &mut out),
                    }
                }
                Err(e) => check_err_display(&e, &mut out),
            }
        }
        ReaderTarget::Xls => {
            const PASSWORDS: [Option<&str>; 6] = [
                None,
                Some(""),
                Some("ab"),
                Some("pass"),
                Some("VelvetSweatshop"),
                Some("12345678901234"),
            ];
            let pw = PASSWORDS[case_index % PASSWORDS.len()];
            let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
            match timed(&mut out, "open", || {
                calc_doc::open_with_password(source, &OpenPolicy::default(), pw)
            }) {
                Ok(doc) => {
                    out.opened_ok = true;
                    let mut ids = IdAllocator::<SheetId>::new();
                    match timed(&mut out, "load", || calc_doc::load(&doc, &mut ids)) {
                        Ok(loaded) => {
                            out.loaded_ok = true;
                            lazy_routes(&mut out, &loaded, bytes);
                            for &cache_id in loaded.pivot_caches().caches.keys().take(4) {
                                if let Err(e) = timed(&mut out, "pivot_records", || {
                                    loaded.pivot_records(cache_id, 64)
                                }) {
                                    let text = format!("{e:?}");
                                    if text.trim().is_empty() {
                                        out.empty_refusal = true;
                                    } else {
                                        out.typed_refusal = true;
                                    }
                                }
                            }
                        }
                        Err(e) => check_err_display(&e, &mut out),
                    }
                }
                Err(e) => check_err_display(&e, &mut out),
            }
            if case_index % 4 == 0 {
                let report_src: Arc<dyn PackageRead> = Arc::new(MemorySource::new(bytes.to_vec()));
                if let Err(e) = timed(&mut out, "legacy_report", || {
                    calc_doc::legacy_workbook_report(report_src, &OpenPolicy::default())
                }) {
                    check_err_display(&e, &mut out);
                }
            }
        }
        ReaderTarget::Vba => {
            match timed(&mut out, "cfb", || Compound::open(bytes)) {
                Ok(cfb) => {
                    for entry in cfb.entries().iter().take(32) {
                        if entry.kind == EntryKind::Stream
                            && let Err(e) = cfb.read_entry(entry)
                        {
                            if e.0.trim().is_empty() {
                                out.empty_refusal = true;
                            } else {
                                out.typed_refusal = true;
                            }
                        }
                    }
                }
                Err(e) => {
                    if e.0.trim().is_empty() {
                        out.empty_refusal = true;
                    } else {
                        out.typed_refusal = true;
                    }
                }
            }
            match timed(&mut out, "ovba", || calcvba_ovba::read_project(bytes)) {
                Ok(ovba) => {
                    for m in ovba.modules().iter().take(16) {
                        if let Err(e) = ovba.source(m) {
                            check_err_display(&e, &mut out);
                        }
                    }
                }
                Err(e) => check_err_display(&e, &mut out),
            }
            match timed(&mut out, "office_project", || {
                calc_vba::read_office_project(bytes)
            }) {
                Ok(project) => {
                    out.opened_ok = true;
                    if case_index % 4 == 0 {
                        match timed(&mut out, "portability_report", || {
                            project.portability_report(PortabilityHost::Windows)
                        }) {
                            Ok(_) => out.loaded_ok = true,
                            Err(e) => {
                                if e.trim().is_empty() {
                                    out.empty_refusal = true;
                                } else {
                                    out.typed_refusal = true;
                                }
                            }
                        }
                    } else {
                        out.loaded_ok = true;
                    }
                    if case_index % 8 == 0
                        && let Err(e) = timed(&mut out, "to_blob", || project.to_blob())
                        && e.trim().is_empty()
                    {
                        out.empty_refusal = true;
                    }
                }
                Err(e) => {
                    if e.trim().is_empty() {
                        out.empty_refusal = true;
                    } else {
                        out.typed_refusal = true;
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Watchdog, Crash Artifact Persistence & Runner
// ---------------------------------------------------------------------------

struct ActiveCase {
    target: String,
    case_index: usize,
    seed_label: String,
    bytes: Vec<u8>,
}

fn save_crash(
    out_dir: &Path,
    target: &str,
    kind: &str,
    case_index: usize,
    seed_label: &str,
    bytes: &[u8],
    detail: &str,
) -> CrashRecord {
    let crashes_dir = out_dir.join("crashes");
    let _ = fs::create_dir_all(&crashes_dir);
    let sha = sha256_hex(bytes);
    let stem = format!("{kind}-{target}-{case_index:06}-{}", &sha[..12]);
    let bin_path = crashes_dir.join(format!("{stem}.bin"));
    let meta_path = crashes_dir.join(format!("{stem}.json"));
    let _ = fs::write(&bin_path, bytes);
    let meta = json!({
        "target": target,
        "kind": kind,
        "case_index": case_index,
        "seed_label": seed_label,
        "sha256": sha,
        "bytes": bytes.len(),
        "detail": detail,
    });
    let _ = fs::write(
        meta_path,
        serde_json::to_string_pretty(&meta).unwrap_or_default() + "\n",
    );
    CrashRecord {
        target: target.to_owned(),
        kind: kind.to_owned(),
        case_index,
        sha256: sha,
        detail: detail.to_owned(),
        artifact: bin_path,
    }
}

fn panic_payload_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

/// The input case `index` of `target` is in a run of `cfg`: the verbatim seeds first, in the
/// order the run takes them, then the mutated inputs, regenerated from the run's seed.
fn case_input(
    pools: &SeedPools,
    cfg: &ReaderFuzzConfig,
    target: ReaderTarget,
    index: usize,
) -> Option<(String, Vec<u8>)> {
    let fixtures: Vec<&Seed> = pools.raw[&target]
        .iter()
        .filter(|s| !s.from_corpus)
        .take(24)
        .collect();
    let corpus = pools.corpus.get(&target).map_or(&[][..], Vec::as_slice);
    let verbatim = fixtures.len() + corpus.len();
    if let Some(seed) = fixtures.get(index) {
        return Some((seed.label.clone(), seed.bytes.clone()));
    }
    if index < verbatim {
        let path = &corpus[index - fixtures.len()];
        return fs::read(path)
            .ok()
            .map(|bytes| (format!("corpus:{}", path.display()), bytes));
    }
    let mut rng = Rng::tagged(cfg.seed, &format!("readers/{}", target.name()));
    let mut case = None;
    for _ in verbatim..=index {
        case = Some(generate_candidate(target, pools, &mut rng));
    }
    case
}

pub fn execute_reader_fuzz(cfg: &ReaderFuzzConfig) -> Result<ReaderFuzzReport, String> {
    fs::create_dir_all(&cfg.out_dir).map_err(|e| format!("{}: {e}", cfg.out_dir.display()))?;
    let started = Instant::now();
    let pools = harvest_seeds(cfg);
    if let Some((target, index)) = cfg.dump_case {
        let (label, bytes) = case_input(&pools, cfg, target, index)
            .ok_or_else(|| format!("{} has no case {index}", target.name()))?;
        let path = cfg
            .out_dir
            .join(format!("case-{}-{index}.bin", target.name()));
        fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "READER FUZZ CASE {} #{index} ({label}) -> {}",
            target.name(),
            path.display()
        );
        return Ok(ReaderFuzzReport {
            seed: cfg.seed,
            hang_ms: cfg.hang_ms,
            elapsed_seconds: started.elapsed().as_secs_f64(),
            by_target: BTreeMap::new(),
            crashes: Vec::new(),
        });
    }
    let progress = cfg.out_dir.join("progress.txt");

    let stop_watchdog = Arc::new(AtomicBool::new(false));
    let active_started_ms = Arc::new(AtomicU64::new(0));
    let active_case: Arc<Mutex<Option<ActiveCase>>> = Arc::new(Mutex::new(None));
    let panic_loc: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let watchdog_stop = Arc::clone(&stop_watchdog);
    let watchdog_started = Arc::clone(&active_started_ms);
    let watchdog_case = Arc::clone(&active_case);
    let watchdog_out = cfg.out_dir.clone();
    let hang_ms = cfg.hang_ms;
    let origin_instant = Instant::now();

    let watchdog = std::thread::spawn(move || {
        while !watchdog_stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            let case_start = watchdog_started.load(Ordering::Acquire);
            if case_start == 0 {
                continue;
            }
            let now_ms = origin_instant.elapsed().as_millis() as u64 + 1;
            if now_ms.saturating_sub(case_start) > hang_ms
                && let Ok(guard) = watchdog_case.lock()
                && let Some(active) = guard.as_ref()
            {
                let phase = PHASE.lock().map(|p| *p).unwrap_or("");
                let rec = save_crash(
                    &watchdog_out,
                    &active.target,
                    "hang",
                    active.case_index,
                    &active.seed_label,
                    &active.bytes,
                    &format!("exceeded {hang_ms} ms watchdog timeout in {phase}"),
                );
                eprintln!(
                    "READER FUZZ HANG: target={} case={} sha256={} saved={}",
                    rec.target,
                    rec.case_index,
                    rec.sha256,
                    rec.artifact.display()
                );
                std::process::exit(1);
            }
        }
    });

    // Panics on this thread are the reader's, recorded with their location; any other thread's
    // panic (another test in the same process) goes to the hook that was installed before.
    let prev_hook: Arc<dyn Fn(&panic::PanicHookInfo<'_>) + Sync + Send> = panic::take_hook().into();
    let loc_capture = Arc::clone(&panic_loc);
    let fuzz_thread = std::thread::current().id();
    let others = Arc::clone(&prev_hook);
    panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() != fuzz_thread {
            return others(info);
        }
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_owned());
        if let Ok(mut slot) = loc_capture.lock() {
            *slot = Some(format!("{loc}: {info}"));
        }
    }));

    let per_target_budget = cfg
        .seconds
        .map(|total| Duration::from_secs_f64((total as f64) / (cfg.targets.len().max(1) as f64)));

    let mut by_target = BTreeMap::new();
    let mut crashes = Vec::new();

    for &target in &cfg.targets {
        let target_start = Instant::now();
        let mut stats = TargetStats {
            seeds: pools.raw[&target].len(),
            corpus_files: pools.corpus.get(&target).map_or(0, Vec::len),
            unpacked_seeds: pools
                .zip_parts
                .get(&target)
                .map_or(0, Vec::len)
                .max(pools.cfb_streams.get(&target).map_or(0, Vec::len)),
            ..TargetStats::default()
        };
        let mut rng = Rng::tagged(cfg.seed, &format!("readers/{}", target.name()));
        let mut stream_sha = calc_verdict::Sha256::new();

        let mut run_one = |stats: &mut TargetStats,
                           seed_label: &str,
                           bytes: Vec<u8>,
                           case_index: usize,
                           is_verbatim: bool| {
            let digest = sha256_hex(&bytes);
            stream_sha.update(digest.as_bytes());
            stream_sha.update(b"\n");
            // What `--dump-case` needs if this case ends the process (an abort, out of memory).
            let _ = fs::write(
                &progress,
                format!("{} {case_index} {seed_label}\n", target.name()),
            );

            if let Ok(mut guard) = active_case.lock() {
                *guard = Some(ActiveCase {
                    target: target.name().to_owned(),
                    case_index,
                    seed_label: seed_label.to_owned(),
                    bytes: bytes.clone(),
                });
            }
            if let Ok(mut slot) = panic_loc.lock() {
                *slot = None;
            }
            let start_stamp = origin_instant.elapsed().as_millis() as u64 + 1;
            active_started_ms.store(start_stamp, Ordering::Release);
            let memory_base = reset_peak_memory();
            let call_start = Instant::now();

            let caught = panic::catch_unwind(AssertUnwindSafe(|| {
                execute_target(target, &bytes, case_index)
            }));

            let elapsed_ms = call_start.elapsed().as_secs_f64() * 1000.0;
            active_started_ms.store(0, Ordering::Release);
            if elapsed_ms > stats.max_case_ms {
                stats.max_case_ms = elapsed_ms;
            }
            if is_verbatim {
                stats.verbatim_executed += 1;
            } else {
                stats.mutated_executed += 1;
            }

            match caught {
                Ok(outcome) => {
                    // A case taking an eighth of the hang limit is logged with its routes' times.
                    if elapsed_ms * 8.0 > cfg.hang_ms as f64 {
                        stats.slow += 1;
                        let line = json!({
                            "target": target.name(),
                            "case_index": case_index,
                            "seed_label": seed_label,
                            "ms": elapsed_ms,
                            "phases": outcome.phases.iter().map(|(p, ms)| json!([p, ms])).collect::<Vec<_>>(),
                        });
                        if let Ok(mut file) = fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(cfg.out_dir.join("slow.jsonl"))
                        {
                            use std::io::Write as _;
                            let _ = writeln!(file, "{line}");
                        }
                    }
                    if outcome.opened_ok {
                        stats.opened_ok += 1;
                    }
                    if outcome.loaded_ok {
                        stats.loaded_ok += 1;
                    }
                    if outcome.typed_refusal {
                        stats.typed_refusal_inc();
                    }
                    if outcome.empty_refusal {
                        stats.empty_refusals += 1;
                        if crashes.len() < 16 {
                            crashes.push(save_crash(
                                &cfg.out_dir,
                                target.name(),
                                "empty-refusal",
                                case_index,
                                seed_label,
                                &bytes,
                                "reader returned an empty refusal message",
                            ));
                        }
                    }
                    if let Some(base) = memory_base
                        && let Some(peak) = peak_memory()
                        && peak.saturating_sub(base) > MEMORY_LIMIT_BYTES
                    {
                        stats.memory += 1;
                        if crashes.len() < 16 {
                            crashes.push(save_crash(
                                &cfg.out_dir,
                                target.name(),
                                "memory",
                                case_index,
                                seed_label,
                                &bytes,
                                &format!(
                                    "resident memory grew by {} bytes, limit {MEMORY_LIMIT_BYTES}",
                                    peak - base
                                ),
                            ));
                        }
                    }
                    if elapsed_ms > cfg.hang_ms as f64 {
                        stats.hangs += 1;
                        if crashes.len() < 16 {
                            crashes.push(save_crash(
                                &cfg.out_dir,
                                target.name(),
                                "hang",
                                case_index,
                                seed_label,
                                &bytes,
                                &format!("case took {elapsed_ms:.1} ms > {} ms", cfg.hang_ms),
                            ));
                        }
                    }
                }
                Err(payload) => {
                    stats.panics += 1;
                    let msg = panic_loc
                        .lock()
                        .ok()
                        .and_then(|mut g| g.take())
                        .unwrap_or_else(|| panic_payload_message(payload));
                    if crashes.len() < 32 {
                        crashes.push(save_crash(
                            &cfg.out_dir,
                            target.name(),
                            "panic",
                            case_index,
                            seed_label,
                            &bytes,
                            &msg,
                        ));
                    }
                }
            }
        };

        // 1. Run the built-ins and the first fixtures verbatim, then every sampled corpus file
        // (read one at a time).
        let mut idx = 0usize;
        for seed in pools.raw[&target]
            .iter()
            .filter(|s| !s.from_corpus)
            .take(24)
        {
            run_one(&mut stats, &seed.label, seed.bytes.clone(), idx, true);
            idx += 1;
        }
        for path in pools.corpus.get(&target).into_iter().flatten() {
            if let Ok(bytes) = fs::read(path) {
                run_one(
                    &mut stats,
                    &format!("corpus:{}", path.display()),
                    bytes,
                    idx,
                    true,
                );
            }
            idx += 1;
        }

        // 2. Run structure-aware + container mutations until case count and/or time slice completes.
        loop {
            let cases_done = stats.mutated_executed;
            let case_goal_met = cfg.cases_per_target.is_none_or(|want| cases_done >= want);
            let time_goal_met =
                per_target_budget.is_none_or(|budget| target_start.elapsed() >= budget);
            if case_goal_met && time_goal_met {
                break;
            }
            let (label, candidate) = generate_candidate(target, &pools, &mut rng);
            run_one(&mut stats, &label, candidate, idx, false);
            idx += 1;
        }

        stats.elapsed_seconds = target_start.elapsed().as_secs_f64();
        stats.stream_sha256 = stream_sha.finish_hex();
        by_target.insert(target.name().to_owned(), stats);
    }

    panic::set_hook(Box::new(move |info| prev_hook(info)));
    stop_watchdog.store(true, Ordering::Relaxed);
    let _ = watchdog.join();

    let report = ReaderFuzzReport {
        seed: cfg.seed,
        hang_ms: cfg.hang_ms,
        elapsed_seconds: started.elapsed().as_secs_f64(),
        by_target,
        crashes,
    };
    write_report(&cfg.out_dir, cfg, &report)?;
    Ok(report)
}

impl TargetStats {
    fn typed_refusal_inc(&mut self) {
        self.typed_refusals += 1;
    }
}

fn write_report(
    out_dir: &Path,
    cfg: &ReaderFuzzConfig,
    report: &ReaderFuzzReport,
) -> Result<(), String> {
    let targets_json: BTreeMap<&str, Value> = report
        .by_target
        .iter()
        .map(|(k, v)| (k.as_str(), v.to_json()))
        .collect();
    let crashes_json: Vec<Value> = report
        .crashes
        .iter()
        .map(|c| {
            json!({
                "target": c.target,
                "kind": c.kind,
                "case_index": c.case_index,
                "sha256": c.sha256,
                "detail": c.detail,
                "artifact": c.artifact.display().to_string(),
            })
        })
        .collect();
    let doc = json!({
        "format": "dnacalc-reader-fuzz/1",
        "seed": report.seed,
        "seconds_requested": cfg.seconds,
        "cases_per_target_requested": cfg.cases_per_target,
        "hang_ms": report.hang_ms,
        "corpus_dirs": cfg.corpus_dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>(),
        "elapsed_seconds": report.elapsed_seconds,
        "total_executed": report.total_executed(),
        "ok": report.ok(),
        "targets": targets_json,
        "crashes": crashes_json,
    });
    fs::write(
        out_dir.join("summary.json"),
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| format!("write summary.json: {e}"))?;

    let mut md = format!(
        "# File-Reader Fuzz Report (seed `{}`)\n\n- Status: **{}**\n- Total executed: `{}` in `{:.2}s` (hang limit `{} ms`)\n\n",
        report.seed,
        if report.ok() { "PASS" } else { "FAIL" },
        report.total_executed(),
        report.elapsed_seconds,
        report.hang_ms,
    );
    md.push_str("| Target | Seeds | Verbatim | Mutated | Opened | Loaded | Typed Refusals | Panics | Hangs | Empty Refusals | Max ms |\n");
    md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    for (name, st) in &report.by_target {
        md.push_str(&format!(
            "| `{name}` | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.1} |\n",
            st.seeds,
            st.verbatim_executed,
            st.mutated_executed,
            st.opened_ok,
            st.loaded_ok,
            st.typed_refusals,
            st.panics,
            st.hangs,
            st.empty_refusals,
            st.max_case_ms,
        ));
    }
    if !report.crashes.is_empty() {
        md.push_str("\n## Crashes / Hangs\n\n");
        for c in &report.crashes {
            md.push_str(&format!(
                "- `{}` `{}` case `{}` (`{}`): {} -> `{}`\n",
                c.target,
                c.kind,
                c.case_index,
                &c.sha256[..12],
                c.detail,
                c.artifact.display()
            ));
        }
    }
    fs::write(out_dir.join("report.md"), md).map_err(|e| format!("write report.md: {e}"))?;
    Ok(())
}

/// The sweep's `reader-fuzz` step: the seeds of the workspace's `tests/` fixtures, 400 mutated
/// inputs per reader. It runs as a child process (`workbook-fuzz files`), since a hang ends the process
/// it is found in, and the sweep goes on to its other steps.
pub fn run_sweep_step(workspace_root: &Path, out_dir: &Path) -> (bool, String) {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return (false, format!("cannot name this xtask's executable: {e}")),
    };
    let _ = fs::remove_dir_all(out_dir);
    let status = std::process::Command::new(exe)
        .current_dir(workspace_root)
        .args([
            "workbook-fuzz",
            "files",
            "--cases-per-target",
            "400",
            "--seed",
            "20261206",
            "--out",
        ])
        .arg(out_dir)
        .status();
    let status = match status {
        Ok(status) => status,
        Err(e) => return (false, format!("cannot run workbook-fuzz files: {e}")),
    };
    let summary = fs::read_to_string(out_dir.join("summary.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let crashes = fs::read_dir(out_dir.join("crashes"))
        .map(|dir| {
            dir.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "bin"))
                .count()
        })
        .unwrap_or(0);
    match summary {
        Some(summary) if status.success() => (
            summary["ok"] == json!(true),
            format!(
                "{} inputs ({:.1}s), {crashes} crashes; {}/summary.json",
                summary["total_executed"],
                summary["elapsed_seconds"].as_f64().unwrap_or(0.0),
                out_dir.display()
            ),
        ),
        _ => (
            false,
            format!(
                "workbook-fuzz files ended {status}; {crashes} crash inputs under {}/crashes",
                out_dir.display()
            ),
        ),
    }
}

pub fn run(raw: &[String]) -> ExitCode {
    let mut cfg = match parse_args(raw) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("workbook-fuzz files: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Ok(cwd) = std::env::current_dir() {
        cfg.workspace_root = cwd;
    }
    match execute_reader_fuzz(&cfg) {
        Ok(rep) => {
            for (name, st) in &rep.by_target {
                println!(
                    "READER FUZZ {name}: seeds={} corpus={} verbatim={} mutated={} opened={} loaded={} refusals={} panics={} hangs={} memory={} slow={} empty_refusals={} max_ms={:.1} ({:.2}s)",
                    st.seeds,
                    st.corpus_files,
                    st.verbatim_executed,
                    st.mutated_executed,
                    st.opened_ok,
                    st.loaded_ok,
                    st.typed_refusals,
                    st.panics,
                    st.hangs,
                    st.memory,
                    st.slow,
                    st.empty_refusals,
                    st.max_case_ms,
                    st.elapsed_seconds
                );
            }
            if rep.ok() {
                println!(
                    "READER FUZZ RESULT passed: {} total inputs in {:.2}s (out {})",
                    rep.total_executed(),
                    rep.elapsed_seconds,
                    cfg.out_dir.display()
                );
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "READER FUZZ RESULT failed: {} crashes/hangs across {} inputs (see {}/crashes)",
                    rep.crashes.len(),
                    rep.total_executed(),
                    cfg.out_dir.display()
                );
                for c in &rep.crashes {
                    eprintln!(
                        "  [{} {} #{}] {} -> {}",
                        c.target,
                        c.kind,
                        c.case_index,
                        c.detail,
                        c.artifact.display()
                    );
                }
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("workbook-fuzz files: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The memory finding measures one case's growth: a 64 MiB buffer written after the reset
    /// shows in the peak over the base. The peak is the whole process's, so the measurement runs
    /// in a child test process of its own, away from the other tests' allocations and resets.
    #[cfg(target_os = "linux")]
    #[test]
    fn peak_memory_measures_growth_since_the_reset() {
        const CHILD: &str = "DNACALC_PEAK_MEMORY_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let base = reset_peak_memory().expect("Linux resets the peak resident memory");
            let buffer = vec![1u8; 64 << 20];
            let peak = peak_memory().expect("VmHWM");
            assert!(
                peak.saturating_sub(base) >= 60 << 20,
                "base {base}, peak {peak}"
            );
            assert_eq!(buffer.iter().map(|&b| u64::from(b)).sum::<u64>(), 64 << 20);
            return;
        }
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name = format!("{module}::peak_memory_measures_growth_since_the_reset");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name.as_str(), "--exact", "--test-threads=1", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{}\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// A workbook the xlsx, xlsb and xls routes load also runs the routes a host reads lazily
    /// after the load (calculation chain, review people, the edit metadata checks) and a save.
    #[test]
    fn loaded_workbooks_run_the_lazily_read_routes() {
        let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        for (target, path) in [
            (
                ReaderTarget::Xlsx,
                "crates/calc-doc/tests/fixtures/cdoc_m1_1/package.xlsx",
            ),
            (
                ReaderTarget::Xlsb,
                "crates/calc-doc/tests/fixtures/vba_udf_names/collision.xlsb",
            ),
            (
                ReaderTarget::Xls,
                "crates/calc-doc/tests/fixtures/dc_4j0e/FormsWorkbook.xls",
            ),
        ] {
            let bytes = fs::read(root.join(path)).unwrap();
            let out = execute_target(target, &bytes, 1);
            assert!(out.loaded_ok, "{path} loads");
            for route in ["lazy_routes", "save"] {
                assert!(
                    out.phases.iter().any(|(phase, _)| *phase == route),
                    "{path} {route}: {:?}",
                    out.phases
                );
            }
        }
    }

    #[test]
    fn reader_fuzz_is_deterministic_and_exercises_all_four_targets() {
        let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let d1 = std::env::temp_dir().join(format!("dnacalc-reader-fuzz-1-{}", std::process::id()));
        let d2 = std::env::temp_dir().join(format!("dnacalc-reader-fuzz-2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d1);
        let _ = fs::remove_dir_all(&d2);

        let cfg1 = ReaderFuzzConfig {
            targets: ReaderTarget::ALL.to_vec(),
            seconds: None,
            cases_per_target: Some(40),
            seed: 77711,
            // The watchdog ends the whole process when a case passes hang_ms (a hang cannot be
            // interrupted otherwise), which in `cargo test` stops every test at once with no failure
            // named. This test checks determinism, not speed: its slowest case takes 0.65 s alone in
            // a debug build, but passed 5 s under six parallel workspace test runs (2026-12-19,
            // vba case 4, auto-range-06.xlsm's vbaProject.bin in portability_report), so the budget
            // is wide enough for any load.
            hang_ms: 120_000,
            corpus_dirs: Vec::new(),
            max_corpus_files: 0,
            workspace_root: root,
            out_dir: d1.clone(),
            dump_case: None,
        };
        let mut cfg2 = cfg1.clone();
        cfg2.out_dir = d2.clone();

        let r1 = execute_reader_fuzz(&cfg1).expect("run 1");
        let r2 = execute_reader_fuzz(&cfg2).expect("run 2");
        assert!(r1.ok(), "reader fuzz found crashes: {:?}", r1.crashes);
        assert!(r2.ok());
        for t in ReaderTarget::ALL {
            let s1 = &r1.by_target[t.name()];
            let s2 = &r2.by_target[t.name()];
            assert_eq!(s1.mutated_executed, 40, "{} mutated count", t.name());
            assert_eq!(
                s1.stream_sha256,
                s2.stream_sha256,
                "{} deterministic stream",
                t.name()
            );
            assert!(
                s1.typed_refusals > 0,
                "{} produced typed refusals",
                t.name()
            );
        }
        assert!(d1.join("summary.json").is_file());
        assert!(d1.join("report.md").is_file());
        // `--dump-case` regenerates exactly the inputs the run took, in its order.
        let pools = harvest_seeds(&cfg1);
        for t in ReaderTarget::ALL {
            let stats = &r1.by_target[t.name()];
            let mut replay = calc_verdict::Sha256::new();
            for index in 0..stats.total_executed() {
                let (_, bytes) = case_input(&pools, &cfg1, t, index).expect("case");
                replay.update(sha256_hex(&bytes).as_bytes());
                replay.update(b"\n");
            }
            assert_eq!(
                replay.finish_hex(),
                stats.stream_sha256,
                "{} replay",
                t.name()
            );
        }
        let _ = fs::remove_dir_all(&d1);
        let _ = fs::remove_dir_all(&d2);
    }
}
