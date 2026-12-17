//! Formula-route canary tests for `docs/semantics/numbers-at-the-edges.md` (dc-vs2xl.5).
//!
//! Every test runs through calc-fml's public pipeline (`parse_formula`, `compile`, `instantiate`,
//! `evaluate`) natively and on wasm32.

use calc_fml::reference::{
    CellRun, ExternalBookRef, FormulaAnchor, NameDefinition, NameScope, ReferenceNotation,
    SpillExtent, TableLookup,
};
use calc_fml::{
    CalcEnvironment, EvalFault, EvalFrame, EvalScratch, FactRead, FormulaEvaluationContext,
    PlanCache, ReadDenial, ReadRequest, ReferenceCatalog, ReferenceReader, compile, evaluate,
    instantiate, parse_formula,
};
use calc_func::locale::{DateSystem, LocaleId, format_profile};
use calc_func::value::{
    CalcValue, CellKey, CoreRef, GridArea, IdAllocator, NumericMode, SheetId, WorksheetErrorCode,
};
use std::collections::BTreeMap;
use std::ops::ControlFlow;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test;

struct EmptyCatalog;

impl ReferenceCatalog for EmptyCatalog {
    fn sheet_named(&self, _: &str) -> Option<SheetId> {
        None
    }

    fn defined_name(&self, _: &str, _: NameScope) -> NameDefinition {
        NameDefinition::Unknown
    }

    fn table(&self, _: &str) -> TableLookup {
        TableLookup::NotModelled
    }

    fn table_containing(&self, _: CellKey) -> TableLookup {
        TableLookup::NotModelled
    }

    fn sheet_span(&self, _: SheetId, _: SheetId) -> Option<Vec<SheetId>> {
        None
    }

    fn unknown_calls_are_names(&self) -> bool {
        false
    }

    fn workbook_name(&self) -> Option<&str> {
        None
    }

    fn external_sheet(&self, _: &ExternalBookRef, _: &str) -> Option<SheetId> {
        None
    }

    fn external_function_target(&self, _: &ExternalBookRef) -> Option<String> {
        None
    }
}

struct CellMap {
    cells: BTreeMap<CellKey, CalcValue>,
}

impl ReferenceReader for CellMap {
    fn can_reuse_reads(&self) -> bool {
        true
    }

    fn read_denial(&self) -> Option<ReadDenial> {
        None
    }

    fn read_fact(&mut self, _: FactRead) {}

    fn spill_extent(&mut self, _: CellKey) -> SpillExtent {
        SpillExtent::NotModelled
    }

    fn subtotal_exclusions(&mut self, _: GridArea) -> Option<calc_func::SubtotalExclusions> {
        None
    }

    fn read_area(
        &mut self,
        _: ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        let empty = CalcValue::empty();
        for row in area.first().row()..=area.last().row() {
            for col in area.first().column()..=area.last().column() {
                let key = CellKey::new(area.sheet(), row, col).expect("in area");
                let value = self.cells.get(&key).unwrap_or(&empty);
                if sink(CellRun::Values(std::slice::from_ref(value))).is_break() {
                    return;
                }
            }
        }
    }
}

fn eval_formula(formula: &str) -> Result<CalcValue, EvalFault> {
    eval_formula_with_cells(formula, BTreeMap::new())
}

fn eval_formula_with_cells(
    formula: &str,
    cells: BTreeMap<CellKey, CalcValue>,
) -> Result<CalcValue, EvalFault> {
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let sheet = ids.issue().expect("sheet id");
    let anchor = FormulaAnchor::new(CellKey::new(sheet, 1, 8).expect("H1"));
    let mut cache = PlanCache::new();
    let plan = compile(
        &parse_formula(formula),
        ReferenceNotation::A1,
        anchor,
        &EmptyCatalog,
        &mut cache,
    )
    .expect("formula compiles");
    let instance = instantiate(&plan, anchor);
    let mut reader = CellMap { cells };
    let mut scratch = EvalScratch::new();
    let mut env = CalcEnvironment::dates(DateSystem::System1900);
    env.profile = Some(format_profile(LocaleId::EnUs));
    let mut ctx = FormulaEvaluationContext::new(
        &NumericMode::Fast,
        &mut reader,
        Some(env),
        None,
        ReadRequest::DEPENDENCY,
    );
    evaluate(EvalFrame::new(&instance, &mut scratch), &mut ctx)
}

fn assert_bits(formula: &str, expected_bits: u64) {
    let got = eval_formula(formula).unwrap_or_else(|fault| {
        panic!("expected 0x{expected_bits:016x} for {formula}, got fault {fault:?}")
    });
    match got.core_ref() {
        CoreRef::Number(n) => assert_eq!(
            n.to_bits(),
            expected_bits,
            "formula {formula}: got 0x{:016x}, expected 0x{expected_bits:016x}",
            n.to_bits()
        ),
        other => panic!("formula {formula}: expected number 0x{expected_bits:016x}, got {other:?}"),
    }
}

/// dc-vs2xl.3, Excel 16.0.20625.20142: these trigonometric calls preserve signed
/// subnormals at their output, including when a caller rescales the result.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn trigonometric_calls_publish_signed_subnormals() {
    let normal = "POWER(2,-1022)";
    let adjacent = "POWER(2,-1022)*(1+2^-52)";
    let cases = [
        (format!("{adjacent}-{normal}"), 0x0000_0000_0000_0001),
        (format!("{normal}-{adjacent}"), 0x8000_0000_0000_0001),
        (format!("2*{normal}-{adjacent}"), 0x000f_ffff_ffff_ffff),
        (format!("{adjacent}-2*{normal}"), 0x800f_ffff_ffff_ffff),
    ];
    for function in ["SIN", "TAN", "ATAN"] {
        for (producer, bits) in &cases {
            assert_bits(&format!("={function}({producer})"), *bits);
            let scaled = f64::from_bits(*bits) * 2_f64.powi(100);
            assert_bits(
                &format!("=({function}({producer}))*2^100"),
                scaled.to_bits(),
            );
        }
    }
}

#[allow(dead_code)]
fn assert_error(formula: &str, expected: WorksheetErrorCode) {
    let got = eval_formula(formula).unwrap_or_else(|fault| {
        panic!("expected error {expected:?} for {formula}, got fault {fault:?}")
    });
    assert_eq!(got, CalcValue::error(expected), "formula {formula}");
}

#[allow(dead_code)]
fn assert_logical(formula: &str, expected: bool) {
    let got = eval_formula(formula).unwrap_or_else(|fault| {
        panic!("expected logical {expected} for {formula}, got fault {fault:?}")
    });
    assert_eq!(got, CalcValue::logical(expected), "formula {formula}");
}

#[allow(dead_code)]
fn assert_text(formula: &str, expected: &str) {
    let got = eval_formula(formula).unwrap_or_else(|fault| {
        panic!("expected text {expected:?} for {formula}, got fault {fault:?}")
    });
    assert_eq!(
        got,
        CalcValue::text(calc_func::value::ExcelText::from_interop_assignment(expected)),
        "formula {formula}"
    );
}

/// dc-ddpgx: unary minus respects the positive subnormal transition at 2^-1026
/// (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.NEGATE).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_ddpgx_unary_minus_subnormal_transition() {
    // Positive subnormals below 2^-1026 (0x0000_0000_0000_0001..=0x0000_ffff_ffff_ffff)
    // keep their positive bits under unary minus.
    assert_bits(
        "=-((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))",
        0x0000_0000_0000_0001,
    );
    assert_bits("=-EXP(-745)", 0x0000_0000_0000_0001);
    assert_bits(
        "=-((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022))",
        0x0000_ffff_ffff_ffff,
    );
    // At and above 2^-1026 (0x0001_0000_0000_0000..=0x000f_ffff_ffff_ffff), unary minus sets sign.
    assert_bits(
        "=-((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))",
        0x8001_0000_0000_0000,
    );
    assert_bits(
        "=-((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))",
        0x800f_ffff_ffff_ffff,
    );
    // Negative subnormals of any magnitude negate to positive.
    assert_bits(
        "=-(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52))))",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=-(POWER(2,-1022)-(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52))))",
        0x0000_ffff_ffff_ffff,
    );
    assert_bits(
        "=-(POWER(2,-1022)-(POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52))))",
        0x0001_0000_0000_0000,
    );
    assert_bits(
        "=-(POWER(2,-1022)-(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52))))",
        0x000f_ffff_ffff_ffff,
    );
    // Double unary minus on -u1 stays +u1 because the inner result is +u1 < 2^-1026.
    assert_bits(
        "=--(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52))))",
        0x0000_0000_0000_0001,
    );
    // Negative zero stays +0.
    assert_bits("=-(0)", 0x0000_0000_0000_0000);
    assert_bits("=-0", 0x0000_0000_0000_0000);
}

/// dc-ftmyh: SIGN transitions from 0 to +1 at positive 2^-1026 and returns -1 for all negative
/// subnormals (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.SIGN).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_ftmyh_sign_subnormal_transition() {
    // Positive subnormals below 2^-1026 give 0.
    assert_bits(
        "=SIGN(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0000,
    );
    assert_bits("=SIGN(EXP(-745))", 0x0000_0000_0000_0000);
    assert_bits("=SIGN(-EXP(-745))", 0x0000_0000_0000_0000);
    assert_bits(
        "=SIGN(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0000,
    );
    // Positive subnormals at or above 2^-1026 give +1.
    assert_bits(
        "=SIGN(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)))",
        0x3ff0_0000_0000_0000,
    );
    assert_bits(
        "=SIGN(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x3ff0_0000_0000_0000,
    );
    // All negative subnormals give -1.
    assert_bits(
        "=SIGN((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))))",
        0xbff0_0000_0000_0000,
    );
    assert_bits(
        "=SIGN((POWER(2,-1022)-(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))))",
        0xbff0_0000_0000_0000,
    );
    assert_bits(
        "=SIGN((POWER(2,-1022)-(POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))))",
        0xbff0_0000_0000_0000,
    );
    assert_bits("=SIGN(-0)", 0x0000_0000_0000_0000);
}

/// dc-ftgsr: division treats any computed subnormal divisor as zero (#DIV/0!), while a subnormal
/// numerator divided by a normal produces the quotient (flushed if subnormal)
/// (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.DIVISOR).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_ftgsr_subnormal_divisor_is_div0() {
    // Subnormal divisors of either sign and any magnitude give #DIV/0!, regardless of numerator.
    assert_error("=1/EXP(-745)", WorksheetErrorCode::Div0);
    assert_error(
        "=POWER(2,-1022)/((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=POWER(2,-1022)/((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=POWER(2,-1022)/(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52))))",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=0/((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))/((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))",
        WorksheetErrorCode::Div0,
    );
    // Normal divisor at the boundary succeeds.
    assert_bits(
        "=POWER(2,-1022)/((POWER(2,-1022)*(1+(67108864*2^26+0)*2^(-52)))-POWER(2,-1022))",
        0x3ff0_0000_0000_0000,
    );
    // Subnormal numerator divided by normal: normal result kept, subnormal result flushed to +0.
    assert_bits(
        "=((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))/(2^(-100))",
        0x0310_0000_0000_0000,
    );
    assert_bits(
        "=((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))/POWER(2,-4)",
        0x0010_0000_0000_0000,
    );
    assert_bits(
        "=((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022))/POWER(2,-4)",
        0x0000_0000_0000_0000,
    );
}

/// dc-2lipd: percent operator accepts computed subnormal operands and flushes subnormal results
/// to +0 (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.PRODUCT-ORDER).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_2lipd_percent_accepts_subnormals() {
    assert_bits(
        "=((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))%",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))%",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52))))%",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52))))%",
        0x0000_0000_0000_0000,
    );
    // Boundary around 100 * 2^-1022.
    assert_bits("=(100*POWER(2,-1022))%", 0x0010_0000_0000_0000);
    assert_bits("=(-100*POWER(2,-1022))%", 0x8010_0000_0000_0000);
    assert_bits(
        "=(100*POWER(2,-1022)*(1-POWER(2,-52)))%",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=(-100*POWER(2,-1022)*(1-POWER(2,-52)))%",
        0x0000_0000_0000_0000,
    );
}

/// dc-qxb8i: worksheet POWER (and ^) accept computed subnormal bases and exponents, matching
/// Excel 16.0.20625.20142 / AMD Ryzen 7 4800H (NUM.SUBNORMAL.ARGUMENT, NUM.SUBNORMAL.POWER-PATH).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_qxb8i_power_subnormal_base() {
    // Subnormal base with exponent 1 flushes to +0 (both POWER and ^).
    assert_bits(
        "=POWER((2*POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))),1)",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=((2*POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))))^1",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=POWER((POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))),1)",
        0x0000_0000_0000_0000,
    );
    // Exponent 0 transitions at positive 2^-1026 (hi16 == 0 gives #NUM!, else 1).
    assert_error(
        "=POWER(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),0)",
        WorksheetErrorCode::Num,
    );
    assert_error(
        "=(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)))^0",
        WorksheetErrorCode::Num,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),0)",
        0x3ff0_0000_0000_0000,
    );
    assert_bits(
        "=POWER((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),0)",
        0x3ff0_0000_0000_0000,
    );
    // Half powers take sqrt directly, even below 2^-1026.
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),0.5)",
        0x1e60_0000_0000_0000,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),-0.5)",
        0x6180_0000_0000_0000,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),0.5)",
        0x1fdf_ffff_ffff_fff0,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),-0.5)",
        0x6000_0000_0000_0008,
    );
    assert_error(
        "=POWER((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),0.5)",
        WorksheetErrorCode::Num,
    );
    // Negative integer exponents of subnormal bases give #DIV/0!.
    assert_error(
        "=POWER(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),-1)",
        WorksheetErrorCode::Div0,
    );
    // Non-half fractional exponents: hi16 == 0 returns base for y > 0 and #DIV/0! for y < 0.
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),0.99)",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),0.99)",
        0x0000_ffff_ffff_ffff,
    );
    assert_error(
        "=POWER(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),-1/3)",
        WorksheetErrorCode::Div0,
    );
    // At or above 2^-1026 (and negative odd roots), fractional log/exp path runs and retains subnormals.
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),0.99)",
        0x0073_28df_6e1f_ea1e,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),1.0001)",
        0x000e_e7e1_3882_34e9,
    );
    assert_bits(
        "=POWER(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),1.01)",
        0x0000_036f_2bc7_1be8,
    );
    assert_bits(
        "=POWER((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),1/3)",
        0xa990_0000_0000_0042,
    );
    assert_bits(
        "=POWER((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),-1/3)",
        0xd64f_ffff_ffff_ff7c,
    );
    // Subnormal exponents.
    assert_bits(
        "=POWER(2,((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)))",
        0x3ff0_0000_0000_0000,
    );
    assert_bits(
        "=POWER(0,((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0000,
    );
    assert_error(
        "=POWER(0,(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))))",
        WorksheetErrorCode::Div0,
    );
    // Existing fractional power path canaries.
    assert_bits("=POWER(2,-1022.5)", 0x0000_0000_0000_0000);
    assert_bits("=POWER(0.5,1022.5)", 0x000b_504f_333f_9e95);
    assert_bits("=(POWER(0.5,1022.5))*POWER(2,100)", 0x0646_a09e_667f_3d2a);
}

/// dc-scgtl: ATAN2 applies Excel's hi16-zero axis rule, subnormal divisor #DIV/0!, and subnormal
/// quotient flush (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.ATAN2).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_scgtl_atan2_subnormal_coordinates() {
    // Both x and y hi16-zero -> #DIV/0!.
    assert_error(
        "=ATAN2(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),0)",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=ATAN2(0,((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        WorksheetErrorCode::Div0,
    );
    // x hi16-zero, y not hi16-zero -> copysign(pi/2, y).
    assert_bits("=ATAN2(EXP(-745),-1)", 0xbff9_21fb_5444_2d18);
    assert_bits(
        "=ATAN2(0,((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)))",
        0x3ff9_21fb_5444_2d18,
    );
    assert_bits(
        "=ATAN2(0,(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))))",
        0xbff9_21fb_5444_2d18,
    );
    assert_bits(
        "=ATAN2(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))))",
        0xbff9_21fb_5444_2d18,
    );
    // Non-hi16-zero subnormal x (>= 2^-1026 positive or any negative subnormal) -> #DIV/0!.
    assert_error(
        "=ATAN2(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),0)",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=ATAN2(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),1)",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=ATAN2((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),1)",
        WorksheetErrorCode::Div0,
    );
    assert_error(
        "=ATAN2((POWER(2,-1022)-(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))),0)",
        WorksheetErrorCode::Div0,
    );
    // Positive normal boundary returns +0.
    assert_bits(
        "=ATAN2(((POWER(2,-1022)*(1+(67108864*2^26+0)*2^(-52)))-POWER(2,-1022)),0)",
        0x0000_0000_0000_0000,
    );
    // Normal x with subnormal y: subnormal y/x flushes to +0, while normal y/x is kept.
    assert_bits(
        "=ATAN2(1,((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=ATAN2(-1,((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x4009_21fb_5444_2d18,
    );
    assert_bits(
        "=ATAN2(-1,(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))))",
        0xc009_21fb_5444_2d18,
    );
    assert_bits(
        "=ATAN2(POWER(2,-1022),((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)))",
        0x3cb0_0000_0000_0000,
    );
    assert_bits(
        "=ATAN2(POWER(2,-1022),((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x3fe9_21fb_5444_2d17,
    );
    assert_bits(
        "=ATAN2(-POWER(2,-1022),((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)))",
        0x4002_d97c_7f33_21d2,
    );
    assert_bits(
        "=ATAN2(-POWER(2,-1022),(POWER(2,-1022)-(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))))",
        0xc002_d97c_7f33_21d2,
    );
}

/// dc-60yms: comparison operators order computed subnormals against zero, each other, blanks,
/// and the normal boundary per Excel 16.0.20625.20142 / AMD Ryzen 7 4800H (NUM.SUBNORMAL.COMPARE).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_60yms_compare_subnormals() {
    // Against worksheet zero: least subnormals of either sign are nonzero and order by sign,
    // even for positive subnormals < 2^-1026 where SIGN returns 0.
    assert_logical(
        "=((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))=0",
        false,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))>0",
        true,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))<0",
        false,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022))<>0",
        true,
    );
    assert_logical(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52))))<0",
        true,
    );
    assert_logical(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52))))=0",
        false,
    );
    // Two subnormals compare directly (no 15-digit rounding).
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))=((POWER(2,-1022)*(1+(67108863*2^26+67108862)*2^(-52)))-POWER(2,-1022))",
        false,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108862)*2^(-52)))-POWER(2,-1022))<((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))",
        true,
    );
    // Across the 2^-1022 boundary: normal 0x0010_0000_0000_0000..=0x0010_0000_0000_0007 compares
    // as its 15-digit rounded value 0x000f_ffff_ffff_fffa against raw subnormals.
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))>POWER(2,-1022)",
        true,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108858)*2^(-52)))-POWER(2,-1022))=POWER(2,-1022)",
        true,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108853)*2^(-52)))-POWER(2,-1022))<POWER(2,-1022)",
        true,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022))<(POWER(2,-1022)*(1+8*POWER(2,-52)))",
        true,
    );
    assert_logical(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52))))<(-POWER(2,-1022))",
        true,
    );
    // Against a blank cell (A99): hi16-zero subnormals compare equal to blank; >= 2^-1026 compare
    // greater; negative subnormals compare less.
    assert_logical(
        "=((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022))=A99",
        true,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))=A99",
        false,
    );
    assert_logical(
        "=((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))>A99",
        true,
    );
    assert_logical(
        "=(POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52))))<A99",
        true,
    );
    assert_logical(
        "=A99=((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022))",
        true,
    );
}

/// dc-tfoh7: TEXT accepts computed subnormals, selects the zero section for positive subnormals
/// below 2^-1026 (hi16 == 0), positive section at/above 2^-1026, negative section for negative
/// subnormals, and formats scientific notation as 0.00E+00 vs [-]0.00E-01
/// (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.NEGZERO.INTERMEDIATE).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_tfoh7_text_subnormal_formatting() {
    // 3-section format "0;[Red](0);0.0": zero section below positive 2^-1026, positive at/above,
    // negative for all negative subnormals.
    assert_text(r#"=TEXT(EXP(-745),"0;[Red](0);0.0")"#, "0.0");
    assert_text(r#"=TEXT(-EXP(-745),"0;[Red](0);0.0")"#, "0.0");
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),"0;[Red](0);0.0")"#,
        "0.0",
    );
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),"0;[Red](0);0.0")"#,
        "0",
    );
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),"0;[Red](0);0.0")"#,
        "0",
    );
    assert_text(
        r#"=TEXT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),"0;[Red](0);0.0")"#,
        "(0)",
    );
    // 2-section format: positive subnormals (including < 2^-1026) pick section 0, negatives pick 1.
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))-POWER(2,-1022)),"""P"";""N""")"#,
        "P",
    );
    assert_text(
        r#"=TEXT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),"""P"";""N""")"#,
        "N",
    );
    // Scientific notation: hi16 == 0 -> 0.00E+00; positive >= 2^-1026 -> 0.00E-01; negative -> -0.00E-01.
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022)),"0.00E+00")"#,
        "0.00E+00",
    );
    assert_text(
        r#"=TEXT(((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022)),"0.00E+00")"#,
        "0.00E-01",
    );
    assert_text(
        r#"=TEXT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),"0.00E+00")"#,
        "-0.00E-01",
    );
    // General and fixed decimal formats render subnormals as 0 / 0.00 without minus sign.
    assert_text(
        r#"=TEXT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),"General")"#,
        "0",
    );
    assert_text(
        r#"=TEXT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),"0.00")"#,
        "0.00",
    );
    assert_text(r#"=TEXT(-0,"0;[Red](0);0.0")"#, "0.0");
}

/// dc-zat2n: SUM retains subnormal inputs (direct and held in references) and subnormal
/// cancellation results (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.ADD-SUM).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_zat2n_sum_subnormals() {
    // Cancellation of opposite normals to positive and negative subnormals.
    assert_bits(
        "=SUM((POWER(2,-1022)*(1+POWER(2,-52))),-POWER(2,-1022))",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=SUM((POWER(2,-1022)*(1+POWER(2,-52))),-(2*POWER(2,-1022)))",
        0x800f_ffff_ffff_ffff,
    );
    // Direct subnormal inputs and sums crossing back into normal range.
    assert_bits(
        "=SUM(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=SUM((POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))))",
        0x8000_0000_0000_0001,
    );
    assert_bits(
        "=SUM(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0002,
    );
    assert_bits(
        "=SUM(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),(POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))))",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=SUM(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0010_0000_0000_0000,
    );
    // Held subnormals in a referenced cell range (A1=u1, A2=u1, A3=-u1, A4=u_max).
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let sheet = ids.issue().expect("sheet id");
    let cell = |r, c| CellKey::new(sheet, r, c).expect("cell");
    let mut map = BTreeMap::new();
    map.insert(cell(1, 1), CalcValue::number(f64::from_bits(1)));
    map.insert(cell(2, 1), CalcValue::number(f64::from_bits(1)));
    map.insert(cell(3, 1), CalcValue::number(f64::from_bits(0x8000_0000_0000_0001)));
    map.insert(cell(4, 1), CalcValue::number(f64::from_bits(0x000f_ffff_ffff_ffff)));
    for (formula, expected_bits) in [
        ("=SUM(A1)", 0x0000_0000_0000_0001u64),
        ("=SUM(A1:A2)", 0x0000_0000_0000_0002u64),
        ("=SUM(A1,A3)", 0x0000_0000_0000_0000u64),
        ("=SUM(A1:A4)", 0x0010_0000_0000_0000u64),
    ] {
        let anchor = FormulaAnchor::new(cell(1, 8));
        let mut cache = PlanCache::new();
        let plan = compile(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &EmptyCatalog,
            &mut cache,
        )
        .expect("compiles");
        let instance = instantiate(&plan, anchor);
        let mut reader = CellMap { cells: map.clone() };
        let mut scratch = EvalScratch::new();
        let mut ctx = FormulaEvaluationContext::new(
            &NumericMode::Fast,
            &mut reader,
            None,
            None,
            ReadRequest::DEPENDENCY,
        );
        let got = evaluate(EvalFrame::new(&instance, &mut scratch), &mut ctx)
            .unwrap_or_else(|e| panic!("{formula}: {e:?}"));
        assert_eq!(got.as_number().map(f64::to_bits), Some(expected_bits), "{formula}");
    }
}

/// dc-87edr: PRODUCT preserves an incoming subnormal until multiplied by another factor, then
/// flushes subnormal intermediate products to +0 while keeping normal products
/// (Excel 16.0.20625.20142, AMD Ryzen 7 4800H; NUM.SUBNORMAL.PRODUCT-ORDER, NUM.SUBNORMAL.ARGUMENT).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_87edr_product_subnormals() {
    // Single-factor PRODUCT keeps the subnormal untouched (including omitted trailing argument).
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),)",
        0x0000_0000_0000_0001,
    );
    assert_bits(
        "=PRODUCT((POWER(2,-1022)-(POWER(2,-1022)*(1+POWER(2,-52)))))",
        0x8000_0000_0000_0001,
    );
    // Multiplying by 1 produces a subnormal product and flushes to +0.
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),1)",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(1,((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0000_0000_0000_0000,
    );
    // Multiplying by 2^100 (or 2 for u_max) produces a normal result in either order.
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),POWER(2,100))",
        0x0310_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(POWER(2,100),((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)))",
        0x0310_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT((POWER(2,-1022)-(POWER(2,-1022)*(1+(0*2^26+1)*2^(-52)))),POWER(2,100))",
        0x8310_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^(-52)))-POWER(2,-1022)),2)",
        0x001f_ffff_ffff_fffe,
    );
    // Left-to-right intermediate subnormal product flushes before later rescaling.
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),2,POWER(2,100))",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(((POWER(2,-1022)*(1+POWER(2,-52)))-POWER(2,-1022)),POWER(2,100),2)",
        0x0320_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(POWER(2,-1022),0.5,POWER(2,100))",
        0x0000_0000_0000_0000,
    );
    assert_bits(
        "=PRODUCT(POWER(2,-1022),POWER(2,100),0.5)",
        0x0640_0000_0000_0000,
    );
    // Held subnormals in referenced cells (A1=u1, A2=empty, A3="x", A4=2^100).
    let mut ids: IdAllocator<SheetId> = IdAllocator::new();
    let sheet = ids.issue().expect("sheet id");
    let cell = |r, c| CellKey::new(sheet, r, c).expect("cell");
    let mut map = BTreeMap::new();
    map.insert(cell(1, 1), CalcValue::number(f64::from_bits(1)));
    map.insert(
        cell(3, 1),
        CalcValue::text(calc_func::value::ExcelText::from_interop_assignment("x")),
    );
    map.insert(cell(4, 1), CalcValue::number(2.0_f64.powi(100)));
    for (formula, expected_bits) in [
        ("=PRODUCT(A1)", 0x0000_0000_0000_0001u64),
        ("=PRODUCT(A1:A3)", 0x0000_0000_0000_0001u64),
        ("=PRODUCT(A1,A4)", 0x0310_0000_0000_0000u64),
        ("=PRODUCT(A1,1)", 0x0000_0000_0000_0000u64),
    ] {
        let anchor = FormulaAnchor::new(cell(1, 8));
        let mut cache = PlanCache::new();
        let plan = compile(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &EmptyCatalog,
            &mut cache,
        )
        .expect("compiles");
        let instance = instantiate(&plan, anchor);
        let mut reader = CellMap { cells: map.clone() };
        let mut scratch = EvalScratch::new();
        let mut ctx = FormulaEvaluationContext::new(
            &NumericMode::Fast,
            &mut reader,
            None,
            None,
            ReadRequest::DEPENDENCY,
        );
        let got = evaluate(EvalFrame::new(&instance, &mut scratch), &mut ctx)
            .unwrap_or_else(|e| panic!("{formula}: {e:?}"));
        assert_eq!(got.as_number().map(f64::to_bits), Some(expected_bits), "{formula}");
    }
}

/// dc-vs2xl.5, Excel 16.0.20625.20142 (AMD Ryzen 7 4800H, na5 sweep1 and negzero1): a computed
/// subnormal reaches a function's numeric argument as the tiny signed number it is. A positive
/// one passes `> 0` checks and truncates to 0; a negative one fails `>= 0` checks; continuous
/// kernels compute with it. A negative subnormal reads as the text `-0` (NUM.SUBNORMAL.TEXT).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_vs2xl5_functions_take_subnormal_arguments() {
    const PU: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022))";
    const NU: &str = "(POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const PX: &str = "(2*POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const NX: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-2*POWER(2,-1022))";
    for x in [PU, NU, PX, NX] {
        assert_bits(&format!("=ACOS({x})"), 0x3ff9_21fb_5444_2d18);
        assert_bits(
            &format!("=BETA.DIST(2,8,10,TRUE,{x},3)"),
            0x3fef_207c_48fd_9586,
        );
        assert_bits(&format!("=BITLSHIFT(4,{x})"), 0x4010_0000_0000_0000);
    }
    for x in [PU, PX] {
        assert_bits(&format!("=BESSELJ(1.9,{x})"), 0x3fd2_0950_b89e_48a1);
        assert_bits(&format!("=CHISQ.DIST.RT({x},10)"), 0x3ff0_0000_0000_0000);
        assert_bits(
            &format!("=BINOM.DIST({x},10,0.5,FALSE)"),
            0x3f50_0000_0000_0000,
        );
        assert_text(&format!("=BASE({x},2)"), "0");
        assert_text(&format!("={x}&\"\""), "0");
        assert_text(&format!("=VALUETOTEXT({x})"), "0");
        assert_bits(&format!("=BIN2DEC({x})"), 0);
    }
    for x in [NU, NX] {
        assert_error(&format!("=BESSELJ(1.9,{x})"), WorksheetErrorCode::Num);
        assert_error(&format!("=CHISQ.DIST.RT({x},10)"), WorksheetErrorCode::Num);
        assert_error(
            &format!("=BINOM.DIST({x},10,0.5,FALSE)"),
            WorksheetErrorCode::Num,
        );
        assert_error(&format!("=BASE({x},2)"), WorksheetErrorCode::Num);
        assert_text(&format!("={x}&\"\""), "-0");
        assert_text(&format!("=VALUETOTEXT({x})"), "-0");
        assert_error(&format!("=BIN2DEC({x})"), WorksheetErrorCode::Num);
        assert_error(&format!("=OCT2HEX({x},4)"), WorksheetErrorCode::Num);
    }
    // A number is FALSE as a logical when its top 16 bits are zero (na5 logical1 and logical2): the
    // positive subnormals below 2^-1026 are FALSE, from 0001000000000000 up and every negative
    // one TRUE.
    const BELOW: &str = "((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022))";
    const AT: &str = "((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))";
    for (x, truth) in [
        (PU, false),
        (BELOW, false),
        (AT, true),
        (PX, true),
        (NU, true),
        (NX, true),
    ] {
        assert_bits(
            &format!("=IF({x},1,2)"),
            if truth {
                0x3ff0_0000_0000_0000
            } else {
                0x4000_0000_0000_0000
            },
        );
        assert_logical(&format!("=OR({x})"), truth);
        assert_logical(&format!("=AND({x},TRUE)"), truth);
        assert_logical(&format!("=XOR(FALSE,{x})"), truth);
        assert_logical(&format!("=NOT({x})"), !truth);
        assert_bits(
            &format!("=IFS({x},1,TRUE,2)"),
            if truth {
                0x3ff0_0000_0000_0000
            } else {
                0x4000_0000_0000_0000
            },
        );
    }
    // Touchstone Excel 16.0.20625 returns -LN(x) for a positive computed subnormal (dc-0nrwp).
    for (x, expected) in [(PU, 0x4087_4385_446d_71c3), (PX, 0x4086_232b_dd7a_bcd2)] {
        assert_bits(&format!("=GAMMALN({x})"), expected);
    }
    // Excel returns #DIV/0! for this significance (dc-hlpbw, Touchstone 2026-12-12).
    for x in [PU, PX] {
        assert_error(&format!("=CEILING.PRECISE(1.5,{x})"), WorksheetErrorCode::Div0);
    }
    // NORM.S.INV reads a computed probability below 2^-1026 as zero and inverts the largest subnormal
    // (Excel 16.0.20625.20174, dc-0nrwp; sweep1's 0xc042c27b05bf1a0b).
    assert_error(&format!("=NORM.S.INV({PU})"), WorksheetErrorCode::Num);
    assert_bits(&format!("=NORM.S.INV({PX})"), 0xc042_c27b_05bf_1a0b);
    // T.INV takes 2p without the two-tailed halving flush: the least subnormal is zero to the test,
    // the largest inverts (Excel 16.0.20625.20174, dc-0nrwp; sweep1's 0xdfd6a09e667f3cd4).
    assert_error(&format!("=T.INV({PU},2)"), WorksheetErrorCode::Num);
    assert_bits(&format!("=T.INV({PX},2)"), 0xdfd6_a09e_667f_3cd4);
    // Excel 16.0.20625.20206 (dc-0nrwp) returns #NUM! in the backward recurrence.
    for x in [PU, PX] {
        assert_error(&format!("=BESSELJ({x},2)"), WorksheetErrorCode::Num);
    }
    // ERF's stored product x * N(x) reads as 0 below the normal range: the least subnormal gives 0,
    // the largest, whose product is normal, one ulp below ERF(2^-1022) (Excel 16.0.20625.20142,
    // dc-0nrwp sweep1's 00120dd750429b6d; again sweep280 2026-12-17).
    assert_bits(&format!("=ERF({PU})"), 0);
    assert_bits(&format!("=ERF({PX})"), 0x0012_0dd7_5042_9b6d);
}

/// dc-hlpbw, Excel 16.0.20625.20142 (na5 sweep1): the reciprocal trigonometric functions divide by
/// their subnormal argument's sine, tangent or value, which Excel answers #DIV/0! for the least and
/// largest subnormal of either sign (NUM.SUBNORMAL.DIVISOR); ACOT(0) stays pi/2.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_hlpbw_reciprocal_trig_of_a_subnormal_is_div0() {
    const PU: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022))";
    const NU: &str = "(POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const PX: &str = "(2*POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const NX: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-2*POWER(2,-1022))";
    for x in [PU, NU, PX, NX] {
        for f in ["COT", "CSC", "COTH", "CSCH", "ACOT"] {
            assert_error(&format!("={f}({x})"), WorksheetErrorCode::Div0);
        }
    }
    assert_bits("=ACOT(0)", 0x3ff9_21fb_5444_2d18);
}

/// dc-vs2xl.5, Excel 16.0.20625.20142 (AMD Ryzen 7 4800H, na5 rounding1-3): the rounding family on
/// a computed subnormal. TRUNC, ROUNDUP and ROUNDDOWN return it at any num_digits; ROUND keeps it
/// below 2^-1026 and gives +0 otherwise; INT of a negative one is 0 below 2^-1026 and -1 from
/// there. As a divisor, multiple or significance it is #DIV/0! or #NUM! by function.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_vs2xl5_rounding_family_on_subnormals() {
    const PU: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022))";
    const NU: &str = "(POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const PX: &str = "(2*POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const NX: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-2*POWER(2,-1022))";
    const PH: &str = "((POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52)))-POWER(2,-1022))";
    const PL: &str = "((POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52)))-POWER(2,-1022))";
    const NH: &str = "(POWER(2,-1022)-(POWER(2,-1022)*(1+(4194304*2^26+0)*2^(-52))))";
    const NL: &str = "(POWER(2,-1022)-(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^(-52))))";
    let words = [
        (PU, 0x0000_0000_0000_0001u64),
        (NU, 0x8000_0000_0000_0001),
        (PX, 0x000f_ffff_ffff_ffff),
        (NX, 0x800f_ffff_ffff_ffff),
        (PH, 0x0001_0000_0000_0000),
        (PL, 0x0000_ffff_ffff_ffff),
    ];
    for (x, bits) in words {
        for digits in ["0", "2", "-1", "310", "-308"] {
            for f in ["ROUNDUP", "ROUNDDOWN", "TRUNC"] {
                assert_bits(&format!("={f}({x},{digits})"), bits);
            }
            let round = if bits >> 48 == 0 { bits } else { 0 };
            assert_bits(&format!("=ROUND({x},{digits})"), round);
        }
        assert_bits(&format!("=TRUNC({x})"), bits);
        assert_bits(&format!("=ROUND(1,{x})"), 0x3ff0_0000_0000_0000);
        assert_bits(&format!("=TRUNC(1.5,{x})"), 0x3ff0_0000_0000_0000);
        assert_error(&format!("=QUOTIENT(1,{x})"), WorksheetErrorCode::Num);
        assert_error(&format!("=QUOTIENT(0,{x})"), WorksheetErrorCode::Num);
        assert_error(&format!("=MROUND(1.5,{x})"), WorksheetErrorCode::Num);
        assert_error(&format!("=MROUND(0,{x})"), WorksheetErrorCode::Num);
        assert_bits(&format!("=CEILING(0,{x})"), 0);
        assert_error(&format!("=CEILING(-1.5,{x})"), WorksheetErrorCode::Div0);
        assert_error(&format!("=FLOOR(0,{x})"), WorksheetErrorCode::Div0);
        assert_error(&format!("=FLOOR(-1.5,{x})"), WorksheetErrorCode::Div0);
        let positive = bits >> 63 == 0;
        let (ceiling, floor) = if positive {
            (WorksheetErrorCode::Div0, WorksheetErrorCode::Div0)
        } else {
            (WorksheetErrorCode::Num, WorksheetErrorCode::Num)
        };
        assert_error(&format!("=CEILING(1.5,{x})"), ceiling);
        assert_error(&format!("=FLOOR(1.5,{x})"), floor);
        // MOD with the subnormal as the number: same sign as the divisor #NUM!, else 0.
        for (divisor, same) in [("1", positive), ("-1", !positive), ("7", positive), ("-7", !positive)] {
            if same {
                assert_error(&format!("=MOD({x},{divisor})"), WorksheetErrorCode::Num);
            } else {
                assert_bits(&format!("=MOD({x},{divisor})"), 0);
            }
        }
        // MOD with the subnormal as the divisor: zero below 2^-1026, otherwise #NUM!.
        let low = bits >> 48 == 0;
        let by = if low { WorksheetErrorCode::Div0 } else { WorksheetErrorCode::Num };
        assert_error(&format!("=MOD(1,{x})"), by);
        if low {
            assert_error(&format!("=MOD(0,{x})"), WorksheetErrorCode::Div0);
        } else {
            assert_bits(&format!("=MOD(0,{x})"), 0);
        }
    }
    for (x, int) in [(PU, 0u64), (PX, 0), (PH, 0), (NU, 0), (NL, 0), (NH, 0xbff0_0000_0000_0000), (NX, 0xbff0_0000_0000_0000)] {
        assert_bits(&format!("=INT({x})"), int);
    }
    // MOD(-x, 2^-1000): from 2^-1026 up the divisor less |x|, below it the divisor plus |x|, and 0
    // where that rounds to the divisor (rounding2).
    assert_bits(&format!("=MOD({NX},2^-1000)"), 0x016f_ffff_8000_0000);
    assert_bits(&format!("=MOD({NH},2^-1000)"), 0x016f_ffff_f800_0000);
    assert_bits(&format!("=MOD({NL},2^-1000)"), 0x0170_0000_0400_0000);
    assert_bits(&format!("=MOD({NU},2^-1000)"), 0);
}

/// dc-vs2xl.5, Excel 16.0.20625.20142 (na5 sweep1): these functions publish +0 where their result
/// is subnormal, as Excel's multiplication and division do (NUM.SUBNORMAL.PRODUCT-ORDER).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_vs2xl5_subnormal_results_publish_zero() {
    const PU: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022))";
    const NU: &str = "(POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const PX: &str = "(2*POWER(2,-1022)-POWER(2,-1022)*(1+POWER(2,-52)))";
    const NX: &str = "(POWER(2,-1022)*(1+POWER(2,-52))-2*POWER(2,-1022))";
    for x in [PU, NU, PX, NX] {
        assert_bits(&format!("=SINH({x})"), 0);
        assert_bits(&format!("=TANH({x})"), 0);
    }
    assert_bits(&format!("=ACCRINTM(39539,39614,{PU},1000,3)"), 0);
    assert_bits(&format!("=ACCRINTM(39539,39614,0.1,{PX},3)"), 0);
    assert_bits(&format!("=DOLLARDE({PU},16)"), 0);
    assert_bits(&format!("=DOLLARDE({NU},16)"), 0);
    assert_bits(&format!("=DOLLARFR({PX},16)"), 0);
    assert_bits(&format!("=DOLLARFR({NX},16)"), 0);
    assert_bits(&format!("=RECEIVED(39493,39583,{PU},0.0575,2)"), 0);
    assert_bits(&format!("=TBILLEQ(39538,39600,{PU})"), 0);
}

/// dc-6332.18, Excel 16.0.20625.20174 (Touchstone sheet cases, pt9a 2026-12-08): gamma and beta
/// distributions with a shape or scale computed as an exact subnormal inside the formula (lane
/// ws2's bank rows, re-asked with the producer below). Below 2^-1026 a shape is #NUM!; GAMMA.INV is
/// #DIV/0! for every subnormal shape and 0 for every subnormal scale; GAMMA.DIST's series arm and
/// BETA.DIST's power arms are #DIV/0! while -LN(shape) rounds above LN(DBL_MAX) (0x0003ffffffffffda)
/// and finite from 0x0003ffffffffffdb. Every expected value is Excel's answer to this formula text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn dc_6332_18_gamma_and_beta_shapes_computed_subnormal() {
    let cases: &[(&str, Result<u64, WorksheetErrorCode>)] = &[
        (
            "=GAMMA.INV(0.5,(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^-52)-POWER(2,-1022)),1)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.INV(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.INV(0.5,(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^-52)-POWER(2,-1022)),1)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.INV(0.5,0.25,(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^-52)-POWER(2,-1022)))",
            Ok(0x0000000000000000),
        ),
        (
            "=GAMMA.INV(0.5,0.25,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)))",
            Ok(0x0000000000000000),
        ),
        (
            "=GAMMAINV(0.5,(POWER(2,-1022)*(1+(4194303*2^26+67108863)*2^-52)-POWER(2,-1022)),1)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMAINV(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.DIST(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1,FALSE)",
            Ok(0x0000000000000000),
        ),
        (
            "=GAMMA.DIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108826)*2^-52)-POWER(2,-1022)),1,FALSE)",
            Ok(0x0000000000000000),
        ),
        (
            "=GAMMA.DIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108826)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.DIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108827)*2^-52)-POWER(2,-1022)),1,FALSE)",
            Ok(0x0000000000000000),
        ),
        (
            "=GAMMA.DIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108827)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=GAMMA.DIST(0.5,0.25,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.DIST(0.5,0.25,(POWER(2,-1022)*(1+(67108863*2^26+67108863)*2^-52)-POWER(2,-1022)),TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.DIST(1.09,(POWER(2,-1022)*(1+(8388608*2^26+0)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMA.DIST(1.1,(POWER(2,-1022)*(1+(8388608*2^26+0)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=GAMMA.DIST(2,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=GAMMADIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108826)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=GAMMADIST(0.5,(POWER(2,-1022)*(1+(16777215*2^26+67108827)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=GAMMADIST(2,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=BETA.DIST(1e-300,(POWER(2,-1022)*(1+(16777215*2^26+67108826)*2^-52)-POWER(2,-1022)),20,TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=BETA.DIST(1e-300,(POWER(2,-1022)*(1+(16777215*2^26+67108827)*2^-52)-POWER(2,-1022)),20,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=BETA.DIST(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1,TRUE)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=BETA.DIST(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),20,FALSE)",
            Ok(0x0000000000000000),
        ),
        (
            "=BETA.DIST(0.5,(POWER(2,-1022)*(1+(33554431*2^26+67108863)*2^-52)-POWER(2,-1022)),\
             (POWER(2,-1022)*(1+(33554431*2^26+67108863)*2^-52)-POWER(2,-1022)),TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=BETA.DIST(0.5,(POWER(2,-1022)*(1+(33554432*2^26+0)*2^-52)-POWER(2,-1022)),(POWER(2,-1022)*(1+(33554432*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x3fe0000000000000),
        ),
        (
            "=BETA.DIST(0.5,1,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x0000000000000000),
        ),
        (
            "=BETA.DIST(0.5,20,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),FALSE)",
            Ok(0x0000000000000000),
        ),
        (
            "=BETA.DIST(0.8,20,(POWER(2,-1022)*(1+(8388608*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x3950bb748ba3df95),
        ),
        (
            "=BETA.DIST(0.8,20,(POWER(2,-1022)*(1+(16777216*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x3950bb748ba3df95),
        ),
        (
            "=BETA.DIST(0.9,20,(POWER(2,-1022)*(1+(8388608*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x3984cb44ef4d8839),
        ),
        (
            "=BETA.DIST(0.9,20,(POWER(2,-1022)*(1+(16777216*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x3984cb44ef4d8839),
        ),
        (
            "=BETA.DIST(0.99,20,(POWER(2,-1022)*(1+(8388608*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Err(WorksheetErrorCode::Div0),
        ),
        (
            "=BETA.DIST(0.99,20,(POWER(2,-1022)*(1+(16777216*2^26+0)*2^-52)-POWER(2,-1022)),TRUE)",
            Ok(0x0000000000000000),
        ),
        (
            "=BETADIST(0.5,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)),1)",
            Ok(0x3ff0000000000000),
        ),
        (
            "=BETADIST(0.5,1,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)))",
            Ok(0x0000000000000000),
        ),
        (
            "=BETA.INV(0.5,20,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)))",
            Ok(0x3fe0000000000000),
        ),
        (
            "=BETAINV(0.5,20,(POWER(2,-1022)*(1+(4194304*2^26+0)*2^-52)-POWER(2,-1022)))",
            Ok(0x3fe0000000000000),
        ),
    ];
    for (formula, expected) in cases {
        match expected {
            Ok(bits) => assert_bits(formula, *bits),
            Err(code) => assert_error(formula, *code),
        }
    }
}
