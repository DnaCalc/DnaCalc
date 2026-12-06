//! `crates/calc-func/batch-status.tsv` (GB.8, dc-l9913; docs/research/smart-fuzzer-plan.md,
//! section 6.2): one line per (function, batch, platform class) for a generator batch whose Excel
//! capture this engine verifies offline. It feeds the Function Bank page and `/status` the way
//! `witness-status.tsv` and `fuzz-status.tsv` do.
//!
//! A line says, with its claim: of `invocations` (of which `distinct` are distinct), the engine at
//! `engine_commit` on `platform_class` returned exactly what Excel at `excel_key` returned on every
//! row of the `chunks_captured` captured chunks except the `discrepancies` listed ones (of which
//! `distinct_discrepancies` are distinct invocations and `reasked` were confirmed singly and
//! serially). `state` is `complete` when every chunk is captured, `partial` otherwise; a chunk the
//! engine does not verify writes no line. `open_clusters` is `-`: the capture records no clusters;
//! the bank's clustering (GB.5) does.
//!
//! `cargo xtask fuzz batch run <recipe> --batch B --func F --out-dir DIR --verify-only --status`
//! writes the line, from a clean calc-func checkout only, so `engine_commit` names a commit.

use calc_verdict::batch::ValueToken;
use calc_verdict::generator::Batch;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const BATCH_STATUS: &str = "crates/calc-func/batch-status.tsv";
pub const BATCH_STATUS_HEADER: &str = "function\tbatch\trun_id\tscope\tinvocations\tdistinct\tdiscrepancies\tdistinct_discrepancies\treasked\topen_clusters\tchunks_captured\tchunks_total\tstate\texcel_key\tplatform_class\tengine_commit\tclaim";

/// One verified capture's line.
#[derive(Debug, PartialEq, Eq)]
pub struct BatchStatusLine {
    pub function: String,
    pub batch: String,
    pub run_id: String,
    pub scope: String,
    pub invocations: u64,
    pub distinct: u64,
    pub discrepancies: u64,
    pub distinct_discrepancies: u64,
    pub reasked: u64,
    pub chunks_captured: u64,
    pub chunks_total: u64,
    pub excel_key: String,
    pub platform_class: String,
    pub engine_commit: String,
    pub claim: String,
}

impl BatchStatusLine {
    /// The line of call `call` of `batch`, from its capture: the listed rows by batch index with
    /// their confirmation flag, and the number of captured chunks.
    #[allow(clippy::too_many_arguments)]
    pub fn from_capture(
        batch: &Batch,
        call: usize,
        listed: &[(u64, bool)],
        chunks_captured: u64,
        chunks_total: u64,
        excel_key: &str,
        platform_class: &str,
        engine_commit: &str,
    ) -> Result<BatchStatusLine, String> {
        let function = &batch
            .calls
            .get(call)
            .ok_or("call index out of range")?
            .function;
        let scope = batch
            .claim
            .split(':')
            .next()
            .map(str::trim)
            .filter(|scope| matches!(*scope, "exhaustive" | "sampled"))
            .ok_or_else(|| {
                format!(
                    "{}: a claim starts with exhaustive: or sampled:",
                    batch.name
                )
            })?;
        let distinct = batch
            .scan(call, true)?
            .distinct
            .ok_or("distinct count not computed")?;
        let mut identities = BTreeSet::new();
        for (index, _) in listed {
            let args: Vec<String> = batch
                .at(*index, call)?
                .iter()
                .map(|arg| ValueToken::from_generator_arg(arg).1.encode())
                .collect();
            identities.insert(args.join(" "));
        }
        Ok(BatchStatusLine {
            function: function.clone(),
            batch: batch.name.clone(),
            run_id: batch.calls[call].run_id.clone(),
            scope: scope.to_owned(),
            invocations: batch.len(),
            distinct,
            discrepancies: listed.len() as u64,
            distinct_discrepancies: identities.len() as u64,
            reasked: listed.iter().filter(|(_, reasked)| *reasked).count() as u64,
            chunks_captured,
            chunks_total,
            excel_key: excel_key.to_owned(),
            platform_class: platform_class.to_owned(),
            engine_commit: engine_commit.to_owned(),
            claim: batch.claim.replace(['\t', '\n', '\r'], " "),
        })
    }

    pub fn state(&self) -> &'static str {
        if self.chunks_captured == self.chunks_total {
            "complete"
        } else {
            "partial"
        }
    }

    fn key(&self) -> (String, String, String) {
        (
            self.function.clone(),
            self.batch.clone(),
            self.platform_class.clone(),
        )
    }

    fn tsv(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t-\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.function,
            self.batch,
            self.run_id,
            self.scope,
            self.invocations,
            self.distinct,
            self.discrepancies,
            self.distinct_discrepancies,
            self.reasked,
            self.chunks_captured,
            self.chunks_total,
            self.state(),
            self.excel_key,
            self.platform_class,
            self.engine_commit,
            self.claim,
        )
    }
}

/// Writes `line` into `root`'s batch-status.tsv, replacing the line of the same function, batch and
/// platform class and keeping every other, in (function, batch, class) order.
pub fn write(root: &Path, line: &BatchStatusLine) -> Result<(), String> {
    let path = root.join(BATCH_STATUS);
    let mut lines: BTreeMap<(String, String, String), String> = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(&path) {
        let mut rows = text.lines();
        let header: Vec<&str> = rows.next().unwrap_or_default().split('\t').collect();
        let col = |name: &str| {
            header
                .iter()
                .position(|h| *h == name)
                .ok_or_else(|| format!("{BATCH_STATUS}: missing {name} column"))
        };
        let [function, batch, class] = [col("function")?, col("batch")?, col("platform_class")?];
        for row in rows.filter(|row| !row.is_empty()) {
            let cols: Vec<&str> = row.split('\t').collect();
            let field = |i: usize| cols.get(i).map_or_else(String::new, |s| s.to_string());
            lines.insert((field(function), field(batch), field(class)), row.to_owned());
        }
    }
    lines.insert(line.key(), line.tsv());
    let mut text = String::from(BATCH_STATUS_HEADER);
    text.push('\n');
    for row in lines.values() {
        text.push_str(row);
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_verdict::generator;

    /// GB.8: a capture's line counts distinct invocations over the whole recipe, distinct
    /// discrepancies over the listed rows' arguments (two listed rows with equal arguments are one
    /// invocation), confirmed rows apart, and its scope from the claim; a rerun replaces its own
    /// line and keeps the others.
    #[test]
    fn a_capture_line_counts_distinct_invocations_and_discrepancies() {
        let recipe = "gen 1\nbatch t/repeat\nclaim exhaustive: a twice over\ncall F(a)\na = list 1 2 1 3\nspace a";
        let batches = generator::parse(recipe).unwrap();
        let listed = [(0, true), (2, false), (3, false)];
        let line = BatchStatusLine::from_capture(
            &batches[0],
            0,
            &listed,
            1,
            1,
            &"e".repeat(64),
            "hard/AMD-23-96",
            "abcdef0123",
        )
        .unwrap();
        assert_eq!(
            (line.invocations, line.distinct, line.discrepancies, line.distinct_discrepancies, line.reasked),
            (4, 3, 3, 2, 1)
        );
        assert_eq!((line.scope.as_str(), line.state()), ("exhaustive", "complete"));
        let sampled = generator::parse(&recipe.replace("exhaustive:", "sampled:")).unwrap();
        let partial =
            BatchStatusLine::from_capture(&sampled[0], 0, &[], 1, 2, "k", "soft-amd", "c").unwrap();
        assert_eq!((partial.scope.as_str(), partial.state()), ("sampled", "partial"));
        let unclaimed = generator::parse(&recipe.replace("exhaustive:", "maybe:")).unwrap();
        assert!(BatchStatusLine::from_capture(&unclaimed[0], 0, &[], 1, 1, "k", "c", "c").is_err());

        let root = std::env::temp_dir().join(format!("xtask-batch-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(BATCH_STATUS).parent().unwrap()).unwrap();
        write(&root, &partial).unwrap();
        write(&root, &line).unwrap();
        let rerun =
            BatchStatusLine::from_capture(&batches[0], 0, &listed[..2], 1, 1, "k", "hard/AMD-23-96", "c2")
                .unwrap();
        write(&root, &rerun).unwrap();
        let text = fs::read_to_string(root.join(BATCH_STATUS)).unwrap();
        fs::remove_dir_all(&root).unwrap();
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows[0], BATCH_STATUS_HEADER);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[1],
            "F\tt/repeat\t".to_owned()
                + &batches[0].calls[0].run_id
                + "\texhaustive\t4\t3\t2\t1\t1\t-\t1\t1\tcomplete\tk\thard/AMD-23-96\tc2\texhaustive: a twice over"
        );
        assert!(rows[2].contains("\tsampled\t4\t3\t0\t0\t0\t-\t1\t2\tpartial\tk\tsoft-amd\tc\t"));
    }
}
