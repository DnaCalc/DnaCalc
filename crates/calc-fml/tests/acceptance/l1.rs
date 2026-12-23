//! L1 (dc-mzk): arrays and lifting, the reference operators, implicit intersection, spill
//! references and OFFSET, defined names, LET and LAMBDA, through `calc_fml::evaluate`, over the
//! cfml-m1.3 fixtures: [`LoggingCatalog`] with defined names and [`RunReader`] with spills.
//!
//! Ported from OxFml 15daac5's evaluator tests (`crates/oxfml_core/tests/evaluator_tests.rs`,
//! `ftc_1013_case_insensitive_shadowing_tests.rs`) and its operator array fixture
//! (`tests/fixtures/operator_array_arithmetic_cases.json`); the rows marked Excel 16.0 were
//! measured through COM on 2026-10-23.

use super::{LoggingCatalog, RunReader, cell_at};

use calc_fml::reference::{FormulaAnchor, ReferenceNotation};
use calc_fml::{
    CompileError, EvalFault, EvalFrame, EvalScratch, FormulaEvaluationContext, FormulaForm,
    PlanCache, compile_with, evaluate, instantiate, parse_formula,
};
use calc_func::value::{
    CalcArray, CalcValue, CellKey, ExcelText, GridArea, NumericMode, WorksheetErrorCode as W,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test;

/// A workbook of two sheets, Sheet1 and Sheet2, over the cfml-m1.3 fixtures, with defined names
/// and spills known.
pub(super) struct Book {
    catalog: LoggingCatalog,
    reader: RunReader,
    /// The workbook's calculation environment, none unless a case sets it.
    pub(super) environment: Option<calc_func::locale::CalcEnvironment>,
}

impl Book {
    pub(super) fn new() -> Self {
        Book::with_sheets(&["Sheet1", "Sheet2"])
    }

    /// The book's sheets hold constants only, none hidden or filtered (a Touchstone sheet case):
    /// SUBTOTAL and AGGREGATE exclude no cell.
    pub(super) fn plain_sheets(&mut self) -> &mut Self {
        self.reader.plain_sheets = true;
        self
    }

    /// A book of these sheets, in order; an address without a sheet names the first.
    pub(super) fn with_sheets(names: &[&'static str]) -> Self {
        let mut catalog = LoggingCatalog::new(names);
        catalog.names = Some(Default::default());
        let reader = RunReader {
            spills: Some(Default::default()),
            ..RunReader::default()
        };
        Book {
            catalog,
            reader,
            environment: None,
        }
    }

    /// The cell an A1 address names, `Sheet!A1` or `A1` on Sheet1.
    fn at(&self, address: &str) -> CellKey {
        match address.split_once('!') {
            Some((sheet, cell)) => cell_at(self.catalog.id(sheet), cell),
            None => cell_at(self.catalog.sheets[0].1, address),
        }
    }

    fn area(&self, a: &str, b: &str) -> GridArea {
        GridArea::new(self.at(a), self.at(b)).unwrap()
    }

    pub(super) fn set(&mut self, address: &str, value: CalcValue) -> &mut Self {
        let at = self.at(address);
        self.reader.values.insert(at, value);
        self
    }

    pub(super) fn number(&mut self, address: &str, value: f64) -> &mut Self {
        self.set(address, CalcValue::number(value))
    }

    fn name(&mut self, name: &str, definition: &str) -> &mut Self {
        self.catalog.define(None, name, definition);
        self
    }

    fn local_name(&mut self, sheet: &str, name: &str, definition: &str) -> &mut Self {
        self.catalog.define(Some(sheet), name, definition);
        self
    }

    fn spill(&mut self, anchor: CellKey, area: GridArea) {
        self.reader
            .spills
            .get_or_insert_with(Default::default)
            .insert(anchor, area);
    }

    /// Compiles `formula` at `at` in `form` and evaluates it, with the catalogue as the
    /// formula's workbook context.
    pub(super) fn eval_in(
        &mut self,
        form: FormulaForm,
        formula: &str,
        at: &str,
    ) -> Result<Result<CalcValue, EvalFault>, CompileError> {
        self.eval_drawing(form, formula, at, None)
    }

    /// As [`Book::eval_in`], with `random` as the random stream RAND and its relatives draw from.
    pub(super) fn eval_drawing(
        &mut self,
        form: FormulaForm,
        formula: &str,
        at: &str,
        random: Option<&mut dyn calc_fml::RandomSource>,
    ) -> Result<Result<CalcValue, EvalFault>, CompileError> {
        let anchor = FormulaAnchor::new(self.at(at));
        let plan = compile_with(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &self.catalog,
            &mut PlanCache::new(),
            form,
        )?;
        let instance = instantiate(&plan, anchor);
        let mut scratch = EvalScratch::new();
        let mut services = FormulaEvaluationContext::new(
            &NumericMode::Fast,
            &mut self.reader,
            self.environment,
            None,
            calc_fml::ReadRequest::DEPENDENCY,
        )
        .with_catalog(&self.catalog);
        if let Some(random) = random {
            services = services.with_random(random);
        }
        Ok(evaluate(
            EvalFrame::new(&instance, &mut scratch),
            &mut services,
        ))
    }

    /// A dynamic-array formula's value at Sheet1!Z100.
    pub(super) fn dynamic(&mut self, formula: &str) -> CalcValue {
        self.dynamic_at(formula, "Z100")
    }

    pub(super) fn dynamic_at(&mut self, formula: &str, at: &str) -> CalcValue {
        match self.eval_in(FormulaForm::Dynamic, formula, at) {
            Ok(Ok(value)) => value,
            other => panic!("{formula}: {other:?}"),
        }
    }

    /// A legacy formula's value at `at`.
    pub(super) fn legacy_at(&mut self, formula: &str, at: &str) -> CalcValue {
        match self.eval_in(FormulaForm::Legacy, formula, at) {
            Ok(Ok(value)) => value,
            other => panic!("{formula}: {other:?}"),
        }
    }
}

pub(super) fn n(value: f64) -> CalcValue {
    CalcValue::number(value)
}

pub(super) fn t(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

pub(super) fn b(value: bool) -> CalcValue {
    CalcValue::logical(value)
}

pub(super) fn e(code: W) -> CalcValue {
    CalcValue::error(code)
}

/// The array of these rows.
pub(super) fn rows(rows: &[&[CalcValue]]) -> CalcValue {
    CalcValue::array(CalcArray::from_rows(rows.iter().map(|row| row.to_vec()).collect()).unwrap())
}

/// The array of these numbers, in rows.
pub(super) fn numbers(values: &[&[f64]]) -> CalcValue {
    rows(
        &values
            .iter()
            .map(|row| row.iter().map(|v| n(*v)).collect::<Vec<_>>())
            .collect::<Vec<_>>()
            .iter()
            .map(Vec::as_slice)
            .collect::<Vec<_>>(),
    )
}

/// L1 (dc-mzk): array constants, lifting over arrays and ranges, and array results, through
/// `calc_fml::evaluate`.
///
/// The operator rows are OxFml's `operator_array_arithmetic_cases.json` (OxFml 15daac5,
/// `crates/oxfml_core/tests/fixtures`) and its evaluator tests
/// (`evaluator_lifts_*`, `evaluator_ifs_array_condition_*`, `evaluator_choose_array_index_*`);
/// the legacy rows are Excel 16.0's, measured through COM on 2026-10-23 (`Range.Formula` entry
/// over A1:A3 = 1, 2, 3 and B1:B3 = 10, 20, 30; see the `legacy` module of calc-fml).
mod arrays {
    use super::*;

    fn data() -> Book {
        let mut book = Book::new();
        for (row, value) in [(1, 1.0), (2, 2.0), (3, 3.0)] {
            book.number(&format!("A{row}"), value);
            book.number(&format!("B{row}"), value * 10.0);
        }
        book
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn array_constants_are_values() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("={1,2;3,4}"),
            numbers(&[&[1.0, 2.0], &[3.0, 4.0]])
        );
        assert_eq!(
            book.dynamic("={1,\"a\";TRUE,#N/A}"),
            rows(&[&[n(1.0), t("a")], &[b(true), e(W::NA)]])
        );
        assert_eq!(book.dynamic("={-1,+2,-0}"), numbers(&[&[-1.0, 2.0, 0.0]]));
        assert_eq!(book.dynamic("=SUM({1,2;3,4})"), n(10.0));
        assert_eq!(book.dynamic("=ROWS({1;2;3})"), n(3.0));
        // Rows of different lengths, and a reference or an expression inside, are no array constant.
        for refused in ["={1,2;3}", "={1+1}", "={A1}"] {
            assert!(
                matches!(
                    book.eval_in(FormulaForm::Dynamic, refused, "Z100"),
                    Err(CompileError::Rejected { .. } | CompileError::Reference { .. })
                ),
                "{refused}"
            );
        }
    }

    /// Excel's full spill results, from OxFunc-Evidence's recorded Formula2 calls:
    /// w111-broad-typed-20260929-002 / w111typed-00286-textsplit-arg1-row-array and
    /// w092-array-successor-max3x9-all-cycle-001 / w090-successor-00187-munit-arg1.
    /// A lifted call contributes its result's first cell, not a nested spill.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn lifted_array_results_contribute_their_first_cell() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=TEXTSPLIT(CHOOSE({1,2},\"a,b,c\",\"a,b,c\"),\",\")"),
            rows(&[&[t("a"), t("a")]])
        );
        assert_eq!(book.dynamic("=MUNIT({3,3})"), numbers(&[&[1.0, 1.0]]));
    }

    /// OxFunc-Evidence's w111-mround-reference-controls-run-typed-20260929 and
    /// w111-quotient-reference-controls-run-typed-20260929 record these Formula2 calls at
    /// J1:J4 and J20. A caller aligned with the range still gets #VALUE!; unary plus
    /// materializes an array, which lifts. INDEX and IF preserve the rejected reference.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn binary_numeric_calls_keep_reference_origin() {
        let mut book = Book::new();
        book.number("B1", 5.0)
            .number("B2", 7.0)
            .number("B3", 9.0)
            .number("A100", 2.0);
        for (function, expected) in [
            ("MROUND", numbers(&[&[6.0], &[8.0], &[10.0]])),
            ("QUOTIENT", numbers(&[&[2.0], &[3.0], &[4.0]])),
        ] {
            for at in ["J1", "J2", "J3", "J4", "J20"] {
                assert_eq!(
                    book.dynamic_at(&format!("={function}(B1:B3,A100)"), at),
                    e(W::Value),
                    "{function} at {at}"
                );
                assert_eq!(
                    book.dynamic_at(&format!("={function}(+B1:B3,A100)"), at),
                    expected,
                    "materialized {function} at {at}"
                );
            }
            for reference in ["INDEX(B1:B3,0)", "IF(TRUE,B1:B3,B1:B3)"] {
                assert_eq!(
                    book.dynamic_at(&format!("={function}({reference},A100)"), "J2"),
                    e(W::Value)
                );
            }
        }
    }

    /// Recorded MROUND/QUOTIENT typed controls (OxFunc-Evidence, W111, 2026-09-29): logicals
    /// are #VALUE!, explicit omissions #N/A. Padding remains an error at its own argument
    /// position, so an earlier error wins (MROUND's prepared-value impact assessment).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn binary_numeric_argument_errors_keep_their_order() {
        let mut book = Book::new();
        for formula in ["=MROUND(7,TRUE)", "=QUOTIENT(TRUE,2)"] {
            assert_eq!(book.dynamic(formula), e(W::Value), "{formula}");
        }
        for formula in ["=MROUND(7,)", "=QUOTIENT(,2)"] {
            assert_eq!(book.dynamic(formula), e(W::NA), "{formula}");
        }
        assert_eq!(
            book.dynamic("=MROUND({7,7,#REF!},{2,#NUM!})"),
            rows(&[&[n(8.0), e(W::Num), e(W::Ref)]])
        );
        // w111quotientpaddingheldout-00001-quotient-asymmetric-0-0-1.
        book.number("A100", f64::from_bits(0x409307e000000000));
        assert_eq!(
            book.dynamic("=QUOTIENT(CHOOSE({1,2,3,4,5},#N/A,#DIV/0!,#REF!,A100,TRUE),CHOOSE({1,2},#N/A,FALSE))"),
            rows(&[&[e(W::NA), e(W::Div0), e(W::Ref), e(W::NA), e(W::Value)]])
        );
    }

    /// OxFunc-Evidence w089-axis-witness-20260501-002 records this LET result as two #VALUE!
    /// cells. COUNTBLANK takes a reference whole and lifts over a computed array's cells.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn countblank_lifts_over_computed_arrays() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=LET(d,{\"\";1},COUNTBLANK(d))"),
            rows(&[&[e(W::Value)], &[e(W::Value)]])
        );
        // w111countholdout-01525-countblank-array-5.
        book.number("A100", 0.0);
        assert_eq!(
            book.dynamic("=COUNTBLANK(CHOOSE({1,2,3},\" \",A100,#REF!))"),
            rows(&[&[e(W::Value), e(W::Value), e(W::Ref)]])
        );
    }

    /// Recorded W111 conditional cases: IFERROR's 00222 mixed-shape case in the first
    /// heldout run, and IFNA's 00602 shape case in the surface run (2026-09-29).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_fallbacks_select_each_array_position() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=IFERROR(CHOOSE({1;2},\"fAlSe\",#NUM!),CHOOSE({1;2;3;4},\"FALSE \",\" TRUE\",\"tRuE\",#NUM!))"),
            rows(&[&[t("fAlSe")], &[t(" TRUE")], &[t("tRuE")], &[e(W::Num)]])
        );
        book.number("A100", 11.0)
            .number("A101", 12.0)
            .number("A102", 13.0);
        assert_eq!(
            book.dynamic("=IFNA(#N/A,CHOOSE({1,2,3},A100,A101,A102))"),
            numbers(&[&[11.0, 12.0, 13.0]])
        );
    }

    /// w111typed-00008-if-fresh-mixed-shape in the first heldout conditional run: an
    /// invalid condition stays #VALUE! even where an unselected branch has no coordinate.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_errors_precede_unselected_array_gaps() {
        let mut book = Book::new();
        book.number("A100", -2.0);
        assert_eq!(
            book.dynamic("=IF(CHOOSE({1,2,3,4},TRUE,FALSE,A100,\"\"),CHOOSE({1,2},#REF!,FALSE),CHOOSE({1},\"tRuE\"))"),
            rows(&[&[e(W::Ref), t("tRuE"), e(W::NA), e(W::Value)]])
        );
    }

    /// W111 conditional heldout cases 00227 (IFERROR) and 00010 (IF) record zero for a
    /// selected blank, including a blank that CHOOSE's omitted argument contributes.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_selected_blanks_are_zero() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic(
                "=IFERROR(CHOOSE({1,2,3;4,5,6},#REF!,,\" TRUE\",\"FALSE \",\"0\",#REF!),\"FALSE\")"
            ),
            rows(&[
                &[t("FALSE"), n(0.0), t(" TRUE")],
                &[t("FALSE "), t("0"), t("FALSE")]
            ])
        );
        book.set("F1", CalcValue::empty())
            .set("K1", t("tRuE"))
            .set("L1", e(W::Num))
            .number("M1", -2.0)
            .set("N1", e(W::Num));
        assert_eq!(
            book.dynamic("=IF(CHOOSE({1,2},#NULL!,\"tRuE\"),F1:F1,K1:N1)"),
            rows(&[&[e(W::Null), n(0.0), e(W::NA), e(W::NA)]])
        );
        // w111-conditional-heldout-typed-20260929, w111typed-00016: a scalar condition
        // can select a whole computed array, whose blank position is also zero.
        book.number("A100", -2.0);
        assert_eq!(
            book.dynamic(r#"=IF(FALSE,CHOOSE({1,2,3;4,5,6}," TRUE",TRUE,FALSE,"FALSE",A100,""),CHOOSE({1,2,3;4,5,6},"0","TRUE"," TRUE","FALSE"," TRUE",))"#),
            rows(&[&[t("0"), t("TRUE"), t(" TRUE")], &[t("FALSE"), t(" TRUE"), n(0.0)]])
        );
    }

    /// dc-ibp2 error_fallback!D38,D44,D45: scalar blanks remain empty text on
    /// concatenation, even though the W111 lifted blank positions become zero.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_scalar_fallback_blanks_concatenate_as_empty() {
        let mut book = Book::new();
        for formula in [
            "=IFERROR(A4,1)&\"|\"",
            "=IFERROR(#N/A,)&\"|\"",
            "=IFERROR(,1)&\"|\"",
        ] {
            assert_eq!(book.dynamic(formula), t("|"), "{formula}");
        }
    }

    /// Recorded w090-successor-00117-switch-arg3 and -00123-ifs-arg2: unused result
    /// arrays do not enlarge a scalar selection's shape.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_scalar_selections_ignore_unused_array_shapes() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=SWITCH(2,1,{\"a\",\"a\"},2,\"b\",\"other\")"),
            t("b")
        );
        assert_eq!(book.dynamic("=IFS(FALSE,{1,1},TRUE,2)"), n(2.0));
    }

    /// w090-successor-00183-switch-arg4: the first scalar case matches before
    /// an unused later array case, so that case does not enlarge the selection.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_unused_switch_cases_do_not_enlarge_a_scalar_match() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=SWITCH(\"A\",\"a\",1,{\"A\",\"A\"},2)"),
            n(1.0)
        );
    }

    /// w090-successor-00179-ifs-arg2 records both error cells: an invalid scalar
    /// condition retains the shape contributed by its array result.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn conditional_invalid_scalar_condition_keeps_the_array_shape() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=IFS(\"2\",{\"hit\",\"hit\"})"),
            rows(&[&[e(W::Value), e(W::Value)]])
        );
    }

    /// W111 typed cases 00688/689, 00694/695, 00700/701, 00742/743, 00748/749,
    /// 00754/755 and 00772/773: a scalar source error precedes shape validation.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn array_functions_preserve_scalar_source_errors() {
        let mut book = Book::new();
        book.number("A100", 8.0).number("A101", 9.0);
        for (error, code) in [("#N/A", W::NA), ("#VALUE!", W::Value)] {
            for formula in [
                format!("=HSTACK({error},CHOOSE({{1;2}},A100,A101))"),
                format!("=VSTACK({error},CHOOSE({{1,2}},A100,A101))"),
                format!("=EXPAND({error},3,3,\"pad\")"),
                format!("=DROP({error},1)"),
                format!("=CHOOSEROWS({error},2)"),
                format!("=CHOOSECOLS({error},2)"),
                format!("=FILTER({error},CHOOSE({{1;2}},TRUE,FALSE))"),
            ] {
                assert_eq!(book.dynamic(&formula), e(code), "{formula}");
            }
        }
    }

    /// w090-successor-00071-expand-arg4 records #VALUE! for an array pad.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn expand_padding_array_is_one_argument() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=EXPAND({1,2;3,4},3,4,{\"x\",\"x\"})"),
            e(W::Value)
        );
        // Keep the existing admission of a scalar cell pad while changing the array role.
        book.number("A100", 7.0);
        assert_eq!(
            book.dynamic("=EXPAND({1,2},2,3,A100)"),
            numbers(&[&[1.0, 2.0, 7.0], &[7.0, 7.0, 7.0]])
        );
    }

    /// EXPAND reads its dimensions before its pad, and a LAMBDA a selector array of CHOOSEROWS or
    /// CHOOSECOLS holds is read as #CALC! (Excel 16.0.20625, cfr2 B15-arrays:
    /// `=EXPAND({1},#N/A,2,(A1,B1))` #N/A, `=CHOOSEROWS(B1:B5,HSTACK(1,LAMBDA(x,x)))` and
    /// `=CHOOSECOLS(C1:D2,HSTACK(1,LAMBDA(x,x)))` #CALC!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn expand_pad_after_dimensions_and_lambda_selectors() {
        let mut book = Book::new();
        book.number("A1", 10.0).number("B1", 1.0).number("B2", 2.0);
        assert_eq!(book.dynamic("=EXPAND({1},#N/A,2,(A1,B1))"), e(W::NA));
        assert_eq!(book.dynamic("=EXPAND({1},#N/A,2,B1:B2)"), e(W::NA));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,HSTACK(1,LAMBDA(x,x)))"), e(W::Calc));
        assert_eq!(book.dynamic("=CHOOSECOLS(B1:B2,HSTACK(1,LAMBDA(x,x)))"), e(W::Calc));
        // A pad of several areas is read as one value, #VALUE!, in each cell it fills; selectors
        // given as one value are read before any array's cells, which are read and checked in
        // order (cfr2 fx-fn-82e-5: `=EXPAND({1},2,2,(A1,B1))` 1, #VALUE! over #VALUE!, #VALUE!,
        // `=EXPAND({1},1,1,(A1,B1))` 1, `=EXPAND({1,2},1,#DIV/0!,(A1,B1))` #DIV/0!,
        // `=CHOOSEROWS(B1:B5,LAMBDA(x,x))` and `..HSTACK(LAMBDA(x,x),"a")` #CALC!,
        // `..HSTACK("a",LAMBDA(x,x))` and `..HSTACK(9,LAMBDA(x,x))` #VALUE!,
        // `=CHOOSECOLS(C1:D2,HSTACK(1,LAMBDA(x,x)),#N/A)` #N/A).
        assert_eq!(book.dynamic("=INDEX(EXPAND({1},2,2,(A1,B1)),1,1)"), n(1.0));
        assert_eq!(book.dynamic("=INDEX(EXPAND({1},2,2,(A1,B1)),2,2)"), e(W::Value));
        assert_eq!(book.dynamic("=SUM(EXPAND({1},1,1,(A1,B1)))"), n(1.0));
        assert_eq!(book.dynamic("=EXPAND({1,2},1,#DIV/0!,(A1,B1))"), e(W::Div0));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,LAMBDA(x,x))"), e(W::Calc));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,HSTACK(LAMBDA(x,x),\"a\"))"), e(W::Calc));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,HSTACK(\"a\",LAMBDA(x,x)))"), e(W::Value));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,HSTACK(9,LAMBDA(x,x)))"), e(W::Value));
        assert_eq!(book.dynamic("=CHOOSECOLS(B1:B2,HSTACK(1,LAMBDA(x,x)),#N/A)"), e(W::NA));
        // A LAMBDA selector is read where it stands, as an array's cell; a first argument of
        // several areas reads only the selectors given as one value before #REF! (cfr2
        // fx-fn-82e-6: `=CHOOSEROWS(B1:B5,LAMBDA(x,x),#N/A)` #N/A, `..{1},LAMBDA(x,x))` #CALC!,
        // `..9,LAMBDA(x,x))` #VALUE!, `=CHOOSEROWS((B1:B2,C1:C2),HSTACK(LAMBDA(x,x),1))` #REF!,
        // `=CHOOSEROWS((B1:B2,C1:C2),{"a"},#N/A)` #N/A).
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,LAMBDA(x,x),#N/A)"), e(W::NA));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,{1},LAMBDA(x,x))"), e(W::Calc));
        assert_eq!(book.dynamic("=CHOOSEROWS(B1:B2,9,LAMBDA(x,x))"), e(W::Value));
        assert_eq!(book.dynamic("=CHOOSEROWS((B1:B2,A1:A2),HSTACK(LAMBDA(x,x),1))"), e(W::Ref));
        assert_eq!(book.dynamic("=CHOOSEROWS((B1:B2,A1:A2),{\"a\"},#N/A)"), e(W::NA));
    }

    /// W111 typed cases 00766-00770: scalar WRAPCOLS vectors retain their value
    /// and do not acquire the padding rows that an actual array acquires; the value is a vector of
    /// one cell, so the result is a one-cell array (Excel 16.0.20625, sweep280 cfr2 N11 and whole r7
    /// arr1 and fresh1: TYPE(WRAPCOLS(5,1)), TYPE(WRAPROWS("a",3,0)) and TYPE(WRAPROWS(TRUE,1)) are
    /// 64), while an error vector is the error.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn wrapcols_preserves_scalar_vectors() {
        let mut book = Book::new();
        book.number("A100", 2.0);
        for (value, expected) in [
            ("#N/A", e(W::NA)),
            ("#VALUE!", e(W::Value)),
            ("\"\"", rows(&[&[t("")]])),
            ("\"2\"", rows(&[&[t("2")]])),
            ("TRUE", rows(&[&[CalcValue::logical(true)]])),
        ] {
            let formula = format!("=WRAPCOLS({value},A100,\"pad\")");
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
    }

    /// unswept-00303-isomitted-arg0_array_lift records one FALSE for the argument.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn isomitted_does_not_lift_over_an_array() {
        let mut book = Book::new();
        assert_eq!(book.dynamic("=ISOMITTED({2;3})"), CalcValue::logical(false));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn operators_lift_over_arrays_as_oxfml_fixture_rows() {
        let mut book = Book::new();
        let cases: [(&str, _); 8] = [
            (
                "={1,2,3;2,3,4}*-1",
                numbers(&[&[-1.0, -2.0, -3.0], &[-2.0, -3.0, -4.0]]),
            ),
            ("=2*{1,2;3,4}", numbers(&[&[2.0, 4.0], &[6.0, 8.0]])),
            ("=10-{1,2;3,4}", numbers(&[&[9.0, 8.0], &[7.0, 6.0]])),
            (
                "={1,2;3,4}+{10,20;30,40}",
                numbers(&[&[11.0, 22.0], &[33.0, 44.0]]),
            ),
            (
                "={8,6;4,2}/{2,0;1,2}",
                rows(&[&[n(4.0), e(W::Div0)], &[n(4.0), n(1.0)]]),
            ),
            (
                "={1,2;3,4}+{10,20,30}",
                rows(&[&[n(11.0), n(22.0), e(W::NA)], &[n(13.0), n(24.0), e(W::NA)]]),
            ),
            (
                "={\"2\",3;\"4\",\"5\"}+1",
                numbers(&[&[3.0, 4.0], &[5.0, 6.0]]),
            ),
            ("={1,\"bad\"}+1", rows(&[&[n(2.0), e(W::Value)]])),
        ];
        for (formula, expected) in cases {
            assert_eq!(book.dynamic(formula), expected, "{formula}");
        }
        assert_eq!(
            book.dynamic("=-{1,2,3;2,3,4}"),
            numbers(&[&[-1.0, -2.0, -3.0], &[-2.0, -3.0, -4.0]])
        );
        assert_eq!(
            book.dynamic("={1;2}&\"x\""),
            rows(&[&[t("1x")], &[t("2x")]])
        );
        assert_eq!(
            book.dynamic("={1,2,3}>=2"),
            rows(&[&[b(false), b(true), b(true)]])
        );
        assert_eq!(book.dynamic("={1,2}%"), numbers(&[&[0.01, 0.02]]));
    }

    /// Excel's Formula2 readback of catalogue dcb1l_language!D123 puts
    /// the intersection on OFFSET's row selector, below T (dc-mlhgn).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn legacy_t_intersects_offset_selectors_before_reading_text() {
        let mut book = data();
        book.set("B1", t("x"));
        book.set("B2", t("y"));
        for (selector, expected) in [("{0;1}", t("x")), ("{1;0}", t("y")), ("{-1;0}", e(W::Ref))] {
            let formula = format!("=T(OFFSET(B1,{selector},0))");
            assert_eq!(book.legacy_at(&formula, "D123"), expected, "{formula}");
        }
        assert_eq!(
            book.dynamic("=T(OFFSET(B1,{0;1},0))"),
            rows(&[&[t("x")], &[t("y")]])
        );
    }

    /// Excel 20625 (dc-mlhgn). A reference expression can evaluate to
    /// a scalar value or error after the formula has been admitted.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn computed_values_at_formula_information_arguments() {
        let mut book = data();
        for name in ["ISFORMULA", "FORMULATEXT"] {
            for (expr, error) in [
                ("XLOOKUP(30,B1:B3,{1;2;3})", W::Value),
                ("XLOOKUP(99,B1:B3,A1:A3)", W::NA),
                ("CHOOSE(1,1/0,B2)", W::Div0),
            ] {
                let formula = format!("={name}({expr})");
                assert_eq!(book.dynamic(&formula), e(error), "{formula}");
            }
            // INDEX of an array gives an array of one cell, and the call runs over it (Excel
            // 16.0.20625, sweep280 onecell: TYPE of these calls is 64).
            let formula = format!("={name}(INDEX({{1;2;3}},1))");
            assert_eq!(book.dynamic(&formula), rows(&[&[e(W::Value)]]), "{formula}");
        }
    }

    /// Excel 20625 (dc-mlhgn). Each lookup key in an array takes the
    /// first value of its selected row or column, including errors.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn xlookup_array_keys_take_the_first_value_of_each_match() {
        let mut book = data();
        assert_eq!(
            book.dynamic("=XLOOKUP(30,B1:B3,A1:B3)"),
            numbers(&[&[3.0, 30.0]])
        );
        assert_eq!(
            book.dynamic("=XLOOKUP({10;30},B1:B3,A1:B3)"),
            numbers(&[&[1.0], &[3.0]])
        );
        assert_eq!(
            book.dynamic("=XLOOKUP({1,10},A1:B1,A1:B3)"),
            numbers(&[&[1.0, 10.0]])
        );
        // Both keys produce the same area, but only the missing key
        // gives its fallback reference to ROW.
        assert_eq!(
            book.dynamic("=ROW(XLOOKUP({30;99},B1:B3,A1:B3,A3:B3))"),
            rows(&[&[e(W::Value)], &[n(3.0)]])
        );
        book.set("A2", e(W::NA));
        for name in ["ISFORMULA", "FORMULATEXT", "ROW", "COLUMN", "AREAS"] {
            let formula = format!("={name}(XLOOKUP({{20;30;99}},B1:B3,A1:B3))");
            assert_eq!(
                book.dynamic(&formula),
                rows(&[&[e(W::NA)], &[e(W::Value)], &[e(W::NA)]]),
                "{formula}"
            );
        }
    }

    /// Excel 20625 (dc-mlhgn). Selecting the whole of a scalar with
    /// INDEX gives an aggregate one cell, while TYPE sees the value.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn index_whole_scalar_and_element_selections() {
        let mut book = data();
        for (formula, expected) in [
            (r#"=SUM(INDEX("123",0))"#, n(0.0)),
            (r#"=SUM(INDEX("123",1,1))"#, n(123.0)),
            ("=COUNT(INDEX(TRUE,1,0))", n(0.0)),
            ("=AVERAGE(INDEX(FALSE,0,0))", e(W::Div0)),
            ("=N(INDEX(123,0))", e(W::Value)),
            ("=N(INDEX(INDEX(123,0),0))", e(W::Value)),
            ("=N(INDEX(123,1,1))", n(123.0)),
            (r#"=TYPE(INDEX("xyz",0,0))"#, n(2.0)),
            (r#"=TYPE(INDEX({"123"},0))"#, n(64.0)),
            ("=ROWS(INDEX(NA(),0,0))", e(W::NA)),
            ("=N(INDEX(1/0,2,1))", e(W::Div0)),
        ] {
            assert_eq!(book.dynamic(formula), expected, "{formula}");
        }
    }

    /// T and N over an array taken out of a group's cell (a box) run once per element and give an
    /// array with no one value: #VALUE! as the formula's result and kept so by a function or an
    /// operator lifted over it, read whole by ROWS, TYPE and SUM, and IFERROR gives it back as a
    /// box showing its first element (Excel 16.0.20625, sweep280 whole r10 tn1 and money r11
    /// FR-TN, b the group cell holding {"u";"v"}: `=ISERROR(T(b))` #VALUE!, `=ROWS(T(b))` 2,
    /// `=TYPE(T(b))` 64, `=SUM(--ISERROR(T(b)))` 0, `=IFERROR(T(b),"x")` u).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn n_and_t_over_a_group_cell_give_an_array_with_no_one_value() {
        let mut book = data();
        let b = r#"INDEX(GROUPBY({"p";"p";"q"},{"u";"v";"w"},LAMBDA(x,x),0,0),1,2)"#;
        let one = r#"INDEX(GROUPBY({"p";"q"},{"u";"w"},LAMBDA(x,x),0,0),1,2)"#;
        let h = r#"INDEX(GROUPBY({"p";"p";"q"},{4;5;6},LAMBDA(x,x),0,0),1,2)"#;
        for (formula, expected) in [
            (format!("=T({b})"), e(W::Value)),
            (format!("=ISERROR(T({b}))"), e(W::Value)),
            (format!("=ERROR.TYPE(T({b}))"), e(W::Value)),
            (format!("=ISERROR(ISERROR(T({b})))"), e(W::Value)),
            (format!("=ISERROR(T({b})&\"\")"), e(W::Value)),
            (format!("=ISERROR(T({one}))"), e(W::Value)),
            (format!("=ISERROR(N({h}))"), e(W::Value)),
            (format!("=ROWS(T({b}))"), n(2.0)),
            (format!("=TYPE(T({b}))"), n(64.0)),
            (format!("=SUM(--ISERROR(T({b})))"), n(0.0)),
        ] {
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
        let formula = format!("=IFERROR(T({b}),\"x\")");
        let value = book.dynamic(&formula);
        let array = value.as_array().unwrap_or_else(|| panic!("{formula}: {value:?}"));
        assert!(array.is_boxed(), "{formula}: {value:?}");
        assert_eq!(array.get(0, 0), Some(&t("u")), "{formula}");
    }

    /// TYPE reads an array given on as one value (TRANSPOSE of a group cell's array) as its one
    /// value, and whole once IF, CHOOSE, a LET name, LET's result, a LAMBDA's call or INDEX picking
    /// a row or column handed it on as it is; a single answer is no array handed on (Excel
    /// 16.0.20625, sweep280 whole r15 ix2, fz-type, fz2; lookup r12 A12 0002).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn type_reads_an_array_handed_on_as_one_value_whole() {
        let mut book = data();
        let t = r#"TRANSPOSE(INDEX(GROUPBY({"a";"b"},{1;2},LAMBDA(x,{40,50,60,70}),0,0),1,2))"#;
        let s = r#"TRANSPOSE(INDEX(GROUPBY({"a";"b"},{1;2},LAMBDA(x,{11,22,33}),0,0),1,2))"#;
        let ten = r#"TRANSPOSE(INDEX(GROUPBY({"a";"b"},{1;2},LAMBDA(x,{10,20,30}),0,0),1,2))"#;
        for (formula, expected) in [
            (format!("=TYPE(INDEX({ten},3))"), 64.0),
            (format!("=TYPE(INDEX({t},3))"), 64.0),
            (format!("=TYPE(INDEX({t},1))"), 64.0),
            (format!("=TYPE(INDEX({t},4))"), 64.0),
            (format!("=TYPE(INDEX({t},0,1))"), 64.0),
            (format!("=TYPE(IF(TRUE,{t}))"), 64.0),
            (format!("=LET(v,{t},TYPE(INDEX(v,2)))"), 64.0),
            (format!("=TYPE(CHOOSE(1,{s}))"), 64.0),
            (format!("=LET(v,{s},TYPE(v))"), 64.0),
            (format!("=TYPE(LET(v,{s},v))"), 64.0),
            (format!("=TYPE(LAMBDA(x,x)({s}))"), 64.0),
            (format!("=TYPE(IF(TRUE,INDEX({s},2)))"), 64.0),
            (format!("=TYPE({t})"), 1.0),
            (format!("=TYPE(INDEX({t},5))"), 16.0),
            (format!("=TYPE(INDEX({t},3,1))"), 16.0),
            (format!("=TYPE(XLOOKUP(60,{t},{t}))"), 16.0),
            (format!("=TYPE(CHOOSEROWS({t},3))"), 16.0),
            (format!("=TYPE(INDEX({s},4))"), 16.0),
            (format!("=TYPE(DROP({s},1))"), 16.0),
            (format!("=TYPE(SWITCH(1,1,{s}))"), 1.0),
            (format!("=TYPE(IFS(TRUE,{s}))"), 1.0),
            (format!("=LET(v,{s},TYPE(LAMBDA(w,MAX(w))(v)))"), 1.0),
        ] {
            assert_eq!(book.dynamic(&formula), n(expected), "{formula}");
        }
    }

    /// A call worked out over one value standing for a whole array and over the whole shows the
    /// whole's answer when that is a reference held as an area (INDIRECT's always, OFFSET's with an
    /// extent not written as 1), and the one value's when it is a cell; a function reading the
    /// call sees the one value's (Excel 16.0.20625, sweep280 whole r15 sw2, r16 rf1, U standing for
    /// 3;1;4 and A1:A5 holding 10..50: `=INDIRECT("A"&COUNT(U))` 30, `=INDIRECT("B"&COUNT(U))`
    /// B3's, `=OFFSET(A1,0,0,COUNT(U))` spills 10;20;30, `=SUM(OFFSET(A1,0,0,COUNT(U)))` 10,
    /// `=OFFSET(A1,COUNT(U)-1,0,1,1)` 10).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn a_reference_area_worked_out_over_a_one_value_array_shows_the_whole() {
        let mut book = data();
        // SUBTOTAL excludes no cell of these constants.
        book.plain_sheets();
        book.number("A4", 4.0).number("A5", 5.0);
        for (row, value) in [(1, 100.0), (2, 200.0), (3, 300.0)] {
            book.number(&format!("C{row}"), value);
        }
        book.number("D1", 100.0).number("D3", 9.0);
        let u = r#"TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))"#;
        let shown = |value: CalcValue| -> Vec<CalcValue> {
            match value.as_array() {
                Some(array) => array.iter_row_major().cloned().collect(),
                None => vec![value],
            }
        };
        for (formula, expected) in [
            (format!(r#"=INDIRECT("A"&COUNT({u}))"#), vec![n(3.0)]),
            (format!(r#"=INDIRECT("B"&COUNT({u}))"#), vec![n(30.0)]),
            (format!(r#"=INDIRECT("A1:A"&COUNT({u}))"#), vec![n(1.0), n(2.0), n(3.0)]),
            (format!("=OFFSET(A1,0,0,COUNT({u}))"), vec![n(1.0), n(2.0), n(3.0)]),
            // sweep280 whole r15 shown-face2 0014: Excel spills 10;20;30 over A1:A5 = 10..50.
            (format!("=TRIMRANGE(OFFSET(A1,0,0,COUNT({u})))"), vec![n(1.0), n(2.0), n(3.0)]),
            (format!("=SUM(OFFSET(A1,0,0,COUNT({u})))"), vec![n(1.0)]),
            (format!("=OFFSET(A1,COUNT({u})-1,0,1,1)"), vec![n(1.0)]),
            (format!("=OFFSET(A1,COUNT({u}),0)"), vec![n(2.0)]),
            // The whole's area shows also where the one value's answer is an error, which a
            // function reading the call sees (Excel 16.0.20625, cfr2 fx-fn-3q9-2, A1:A5 holding
            // 10..50: `=OFFSET(A1,COUNT(U)-2,0,2)`, `=OFFSET(A1:A2,COUNT(U)-2,0)` and
            // `=INDIRECT("A"&(COUNT(U)-1)&":A"&COUNT(U))` spill 20;30, `=ROWS(OFFSET(A1,COUNT(U)-2,
            // 0,2))` and `=SUM(..)` are #REF!, `=TYPE(..)` 64 and `=COUNT(OFFSET(A1:A2,..))` 0).
            (format!("=OFFSET(A1,COUNT({u})-2,0,2)"), vec![n(2.0), n(3.0)]),
            (format!("=OFFSET(A1:A2,COUNT({u})-2,0)"), vec![n(2.0), n(3.0)]),
            (format!(r#"=INDIRECT("A"&(COUNT({u})-1)&":A"&COUNT({u}))"#), vec![n(2.0), n(3.0)]),
            // TRIMRANGE of such an area shows the whole's area too (cfr2 fx-fn-s7s-1, A1:A5 holding
            // 10..50: `=TRIMRANGE(OFFSET(A1,COUNT(U)-2,0,2))` spills 20;30).
            (format!("=TRIMRANGE(OFFSET(A1,COUNT({u})-2,0,2))"), vec![n(2.0), n(3.0)]),
            (format!("=ROWS(OFFSET(A1,COUNT({u})-2,0,2))"), vec![e(W::Ref)]),
            (format!("=SUM(OFFSET(A1,COUNT({u})-2,0,2))"), vec![e(W::Ref)]),
            (format!("=TYPE(OFFSET(A1,COUNT({u})-2,0,2))"), vec![n(64.0)]),
            (format!("=COUNT(OFFSET(A1:A2,COUNT({u})-2,0))"), vec![n(0.0)]),
            // A place that takes one reference (ROW's, COLUMN's) reads where the whole's area is,
            // while from a cell it reads the one value's (Excel 16.0.20625, cfr2 fx-fn-178-1,
            // fx-fn-ff0-2, fx-fn-29j-1: `=ROW(INDIRECT("A"&COUNT(U)))` 3,
            // `=ROW(OFFSET(A1,0,0,COUNT(U)))` spills 1;2;3 and `=ROWS(..)` of that OFFSET is 1,
            // `=COLUMN(OFFSET(A1:A1,0,COUNT(U)))` 4, `=COLUMN(OFFSET(A1:B1,0,COUNT(U)))` spills
            // 4|5, `=COLUMN(OFFSET(A1,0,0,1,COUNT(U)))` 1|2|3,
            // `=COLUMN(INDIRECT("R1C"&COUNT(U),FALSE))` 3, `=COLUMN(OFFSET(A1,0,COUNT(U)))` 2).
            (format!(r#"=ROW(INDIRECT("A"&COUNT({u})))"#), vec![n(3.0)]),
            // TYPE reads the whole INDIRECT's cells stand for, the whole's reference, not an
            // array of its cells (Excel 16.0.20625, cfr2 fx-fn-178-1:
            // `=TYPE(INDIRECT("A"&COUNT(U)))` is 1).
            (format!(r#"=TYPE(INDIRECT("A"&COUNT({u})))"#), vec![n(1.0)]),
            (format!("=ROW(OFFSET(A1,0,0,COUNT({u})))"), vec![n(1.0), n(2.0), n(3.0)]),
            (format!("=ROWS(OFFSET(A1,0,0,COUNT({u})))"), vec![n(1.0)]),
            (format!("=COLUMN(OFFSET(A1:A1,0,COUNT({u})))"), vec![n(4.0)]),
            (format!("=COLUMN(OFFSET(A1:B1,0,COUNT({u})))"), vec![n(4.0), n(5.0)]),
            (format!("=COLUMN(OFFSET(A1,0,0,1,COUNT({u})))"), vec![n(1.0), n(2.0), n(3.0)]),
            (format!(r#"=COLUMN(INDIRECT("R1C"&COUNT({u}),FALSE))"#), vec![n(3.0)]),
            (format!("=COLUMN(OFFSET(A1,0,COUNT({u})))"), vec![n(2.0)]),
            // ROW reads where the whole's area is also through INDEX, by the row alone or by a row
            // worked out, and through IF choosing an area, while XLOOKUP's cell is the one value's
            // (Excel 16.0.20625, cfr2 fx-fn-ff0-1, fx-fn-ff0-2, fx-fn-x02-1, A1:A6 holding 10..60
            // and B1:B5 1..5: `=ROW(INDEX(A1:A5,COUNT(U)))` 3, `=ROW(INDEX(A1:C5,COUNT(U),1))` 3,
            // `=ROW(INDEX((A1:A5,C1:C5),COUNT(U),1,1))` 3, `=ROW(IF(COUNT(U)=3,A3:A3,A1:A1))` 3,
            // `=ROW(OFFSET(A1:A1,COUNT(U),0))` 4, `=ROW(INDIRECT("A1:A"&COUNT(U)))` spills 1;2;3,
            // `=ROW(XLOOKUP(COUNT(U),B1:B5,A1:A5))` 1).
            (format!("=ROW(INDEX(A1:A5,COUNT({u})))"), vec![n(3.0)]),
            // INDEX's array reads INDIRECT's whole reference over the whole, so ROW reads where
            // INDEX's whole cell is, and an error over the one value is shown and read carrying it
            // (Excel 16.0.20625, cfr2 fx-fn-ff0-3, A1:A5 holding 10..50:
            // `=ROW(INDEX(INDIRECT("A1:A"&COUNT(U)),COUNT(U)))` 3, `=INDEX(..,COUNT(U))` 30,
            // `=INDEX(INDIRECT("A1:A"&COUNT(U)),3)` #REF!, INDEX(A1:A1,3), and `=TYPE(..)` of it 16).
            (format!(r#"=ROW(INDEX(INDIRECT("A1:A"&COUNT({u})),COUNT({u})))"#), vec![n(3.0)]),
            (format!(r#"=INDEX(INDIRECT("A1:A"&COUNT({u})),COUNT({u}))"#), vec![n(3.0)]),
            (format!(r#"=INDEX(INDIRECT("A1:A"&COUNT({u})),3)"#), vec![e(W::Ref)]),
            (format!(r#"=TYPE(INDEX(INDIRECT("A1:A"&COUNT({u})),3))"#), vec![n(16.0)]),
            // ROW of that #REF! is worked out over both faces and shows the one value's error,
            // though over the whole it reads A3 (cfr2 fx-fn-ff0-3:
            // `=ROW(INDEX(INDIRECT("A1:A"&COUNT(U)),3))` is #REF!).
            (format!(r#"=ROW(INDEX(INDIRECT("A1:A"&COUNT({u})),3))"#), vec![e(W::Ref)]),
            (format!("=ROW(INDEX(A1:C5,COUNT({u}),1))"), vec![n(3.0)]),
            (format!("=ROW(INDEX((A1:A5,C1:C5),COUNT({u}),1,1))"), vec![n(3.0)]),
            (format!("=ROW(IF(COUNT({u})=3,A3:A3,A1:A1))"), vec![n(3.0)]),
            (format!("=ROW(OFFSET(A1:A1,COUNT({u}),0))"), vec![n(4.0)]),
            // N, which runs once per element but reads a reference itself, reads such an area as
            // the one value's reference, while ABS reads the whole's cells (Excel 16.0.20625, cfr2
            // fx-fn-u6l-6, A1:A6 holding 10..60: `=N(OFFSET(A1:A1,COUNT(U),0))` 20, A2's, and
            // `=ABS(OFFSET(A1:A1,COUNT(U),0))` 40, A4's).
            (format!("=N(OFFSET(A1:A1,COUNT({u}),0))"), vec![n(2.0)]),
            (format!("=ABS(OFFSET(A1:A1,COUNT({u}),0))"), vec![n(4.0)]),
            // A ToolPak function reads the argument itself as N does: it reads both faces'
            // references and shows the one value's answer, a range over the whole being #VALUE!
            // there (Excel 16.0.20625, cfr2 fx-fn-pxt-3, A1:A5 holding 10..50:
            // `=QUOTIENT(INDIRECT("A"&COUNT(U)),1)`, its `+0` and
            // `=QUOTIENT(INDIRECT("A1:A"&COUNT(U)),1)` 10, `=ROWS(..)` of it 1, while
            // `=ABS(INDIRECT("A"&COUNT(U)))` is 30).
            (format!(r#"=QUOTIENT(INDIRECT("A"&COUNT({u})),1)"#), vec![n(1.0)]),
            (format!(r#"=QUOTIENT(INDIRECT("A"&COUNT({u})),1)+0"#), vec![n(1.0)]),
            (format!(r#"=QUOTIENT(INDIRECT("A1:A"&COUNT({u})),1)"#), vec![n(1.0)]),
            (format!(r#"=ROWS(QUOTIENT(INDIRECT("A1:A"&COUNT({u})),1))"#), vec![n(1.0)]),
            (format!(r#"=ABS(INDIRECT("A"&COUNT({u})))"#), vec![n(3.0)]),
            // Only a reference operand (TRIMRANGE) hands the reference on; TAKE and DROP give a
            // value holding one, whose whole's cells QUOTIENT shows (Excel 16.0.20625, cfr2
            // B15-arrays, A3 holding TRUE and A8 80: `=QUOTIENT(TRIMRANGE(OFFSET(A1,SUM(U)-1,0)),1)`
            // #VALUE!, A3's, while `=QUOTIENT(TAKE(OFFSET(A1,SUM(U)-1,0),1),1)` and
            // `=QUOTIENT(DROP(OFFSET(A1,SUM(U)-1,0),0),1)` are 80).
            (format!("=QUOTIENT(TRIMRANGE(OFFSET(A1,COUNT({u})-1,0)),1)"), vec![n(1.0)]),
            (format!("=QUOTIENT(TAKE(OFFSET(A1,COUNT({u})-1,0),1),1)"), vec![n(3.0)]),
            (format!("=QUOTIENT(DROP(OFFSET(A1,COUNT({u})-1,0),0),1)"), vec![n(3.0)]),
            (format!(r#"=ROW(INDIRECT("A1:A"&COUNT({u})))"#), vec![n(1.0), n(2.0), n(3.0)]),
            // A place that runs once per reference (SUBTOTAL's, COUNTIF's range) reads the one
            // value's area and the whole's, as SUM reads the one value and the whole's cells, and
            // shows the one value's answer (Excel 16.0.20625, cfr2 fx-fn-178-1, A1:A6 holding
            // 10..60: `=SUBTOTAL(9,INDIRECT("A1:A"&COUNT(U)))` 10,
            // `=COUNTIF(INDIRECT("A1:A"&COUNT(U)),">0")` 1, `=SUM(INDIRECT("A1:A"&COUNT(U)))` 10).
            (format!(r#"=SUBTOTAL(9,INDIRECT("A1:A"&COUNT({u})))"#), vec![n(1.0)]),
            (format!(r#"=COUNTIF(INDIRECT("A1:A"&COUNT({u})),">0")"#), vec![n(1.0)]),
            (format!(r#"=SUM(INDIRECT("A1:A"&COUNT({u})))"#), vec![n(1.0)]),
            // AREAS's reference is such a place too: it counts the one value's areas, also where
            // CHOOSE gives a union over the whole (Excel 16.0.20625, cfr2 fx-fn-178-1, fx-fn-ff0-2:
            // `=AREAS(INDIRECT("A"&COUNT(U)))` 1, `=AREAS(CHOOSE(COUNT(U),A1,A2,(A1,A2,A3)))` 1).
            (format!(r#"=AREAS(INDIRECT("A"&COUNT({u})))"#), vec![n(1.0)]),
            (format!("=AREAS(CHOOSE(COUNT({u}),A1,A2,(A1,A2,A3)))"), vec![n(1.0)]),
            (format!("=ROW(XLOOKUP(COUNT({u}),A1:A3,B1:B3))"), vec![n(1.0)]),
            // A value parameter (ISNUMBER's, ISBLANK's) reads the cells INDIRECT and INDEX show,
            // the whole's, while OFFSET from a cell shows the one value's cell (Excel 16.0.20625,
            // cfr2 fx-fn-x02-1, SUM(U) 3 over the one value and 8 over the whole, A3 a number and
            // A8 blank: `=ISNUMBER(INDIRECT("A"&SUM(U)))` FALSE, `=ISBLANK(..)` of it TRUE,
            // `=ISNUMBER(INDEX(A1:A9,SUM(U)))` FALSE, `=ISNUMBER(OFFSET(A1,SUM(U)-1,0))` TRUE).
            (format!(r#"=ISNUMBER(INDIRECT("A"&SUM({u})))"#), vec![b(false)]),
            // A value parameter of a function run once per element (SQRT's, ABS's) reads the
            // whole's cell INDIRECT shows, as an operator does (Excel 16.0.20625, cfr2 fx-fn-u6l-6,
            // A1:A6 holding 10..60: `=SQRT(INDIRECT("A"&COUNT(U)))` 5.477225575051661, the square
            // root of A3's 30, `=ABS(INDIRECT("A"&COUNT(U)))` and `=INDIRECT("A"&COUNT(U))+0` 30).
            (format!(r#"=SQRT(INDIRECT("D"&COUNT({u})))"#), vec![n(3.0)]),
            (format!(r#"=ABS(INDIRECT("D"&COUNT({u})))"#), vec![n(9.0)]),
            (format!(r#"=INDIRECT("D"&COUNT({u}))+0"#), vec![n(9.0)]),
            (format!(r#"=ISBLANK(INDIRECT("A"&SUM({u})))"#), vec![b(true)]),
            (format!("=ISNUMBER(INDEX(A1:A9,SUM({u})))"), vec![b(false)]),
            (format!("=ISNUMBER(OFFSET(A1,SUM({u})-1,0))"), vec![b(true)]),
            // OFFSET's cell carries the whole's cell as any value carries its whole: ISBLANK reads
            // the one value's, A3, and TAKE, a function that returns an array, shows its answer
            // over the whole's, A8:A8 (Excel 16.0.20625, cfr2 fx-fn-x02-1:
            // `=ISBLANK(OFFSET(A1,SUM(U)-1,0))` FALSE, `=ISBLANK(TAKE(OFFSET(A1,SUM(U)-1,0),1))` TRUE).
            (format!("=ISBLANK(OFFSET(A1,SUM({u})-1,0))"), vec![b(false)]),
            (format!("=ISBLANK(TAKE(OFFSET(A1,SUM({u})-1,0),1))"), vec![b(true)]),
            // An error carrying the whole's cell is read as both faces' values: ISBLANK reads the
            // one value's #REF! (Excel 16.0.20625, cfr2 B15-arrays, Z1:Z5 blank:
            // `=ISBLANK(OFFSET(Z1,COUNT(U)-2,0))` FALSE).
            (format!("=ISBLANK(OFFSET(Z1,COUNT({u})-2,0))"), vec![b(false)]),
            // A function that returns an array shows its answer over the whole's cell, A4, also
            // where a value parameter or an operator read OFFSET's cell first, and a function
            // reading it sees the one value's, A2 (Excel 16.0.20625, cfr2 fx-fn-82e-3, F1:F5
            // holding 10..50: `=VSTACK(OFFSET(F1,COUNT(U),0),0)`, `=HSTACK(..)`, `..+0` and
            // `N(..)` in VSTACK spill 40 and 0, `=TAKE(OFFSET(F1,COUNT(U),0),1)` and
            // `=TRIMRANGE(OFFSET(F1,COUNT(U),0))` are 40, `=VSTACK(OFFSET(F1,COUNT(U),0,2,1),0)`
            // spills 40;50;0, while `=SUM(VSTACK(OFFSET(F1,COUNT(U),0),0))` is 20; fx-fn-178-1
            // and fx-fn-u6l-6, A1:A6 holding 10..60: `=VSTACK(INDIRECT("A"&COUNT(U)),0)` and
            // `=VSTACK(ABS(..),0)` spill 30;0).
            (format!("=VSTACK(OFFSET(A1,COUNT({u}),0),0)"), vec![n(4.0), n(0.0)]),
            (format!("=HSTACK(OFFSET(A1,COUNT({u}),0),0)"), vec![n(4.0), n(0.0)]),
            (format!("=VSTACK(OFFSET(A1,COUNT({u}),0)+0,0)"), vec![n(4.0), n(0.0)]),
            (format!("=VSTACK(N(OFFSET(A1,COUNT({u}),0)),0)"), vec![n(4.0), n(0.0)]),
            (format!("=TAKE(OFFSET(A1,COUNT({u}),0),1)"), vec![n(4.0)]),
            (format!("=TRIMRANGE(OFFSET(A1,COUNT({u}),0))"), vec![n(4.0)]),
            (format!("=VSTACK(OFFSET(A1,COUNT({u}),0,2,1),0)"), vec![n(4.0), n(5.0), n(0.0)]),
            (format!("=SUM(VSTACK(OFFSET(A1,COUNT({u}),0),0))"), vec![n(2.0)]),
            (format!(r#"=VSTACK(INDIRECT("A"&COUNT({u})),0)"#), vec![n(3.0), n(0.0)]),
            (format!(r#"=VSTACK(ABS(INDIRECT("A"&COUNT({u}))),0)"#), vec![n(3.0), n(0.0)]),
            // XLOOKUP's match of one cell is a cell over a lookup and a return array both written
            // in the formula, and an area of one cell over arrays given otherwise (Excel
            // 16.0.20625, sweep280 whole r15 shown-face2 0015, r16 rf1 to rf3, U standing for 3;1;4
            // or 2;6;3, A1:A6 holding 10..60 and B1:B6 1..6: `=XLOOKUP(COUNT(U),B1:B4,A1:A4)`, over
            // `(B1:B6)` and `$B$1:$B$6` and with `+0` 10, over `{1;2;3;4;5}`, `IF(TRUE,B1:B6)` and
            // `LET(r,B1:B6,r)` 30).
            (format!("=XLOOKUP(COUNT({u}),A1:A3,B1:B3)"), vec![n(10.0)]),
            (format!("=XLOOKUP(COUNT({u}),(A1:A3),$B$1:$B$3)"), vec![n(10.0)]),
            (format!("=XLOOKUP(COUNT({u}),A1:A3,B1:B3)+0"), vec![n(10.0)]),
            (format!("=XLOOKUP(COUNT({u}),{{1;2;3}},B1:B3)"), vec![n(30.0)]),
            (format!("=XLOOKUP(COUNT({u}),IF(TRUE,A1:A3),B1:B3)"), vec![n(30.0)]),
            (format!("=XLOOKUP(COUNT({u}),LET(r,A1:A3,r),B1:B3)"), vec![n(30.0)]),
            (format!("=XLOOKUP(COUNT({u}),A1:A3,CHOOSE(1,B1:B3))"), vec![n(30.0)]),
            // OFFSET moves such an area of one cell as an area, and shows the whole's cell, as it
            // does INDEX's one cell picked by a selector worked out (Excel 16.0.20625, cfr2
            // fx-fn-b9u-2, A1:A6 holding 10..60 and B1:B6 1..6, U standing for 4;2;5;1:
            // `=OFFSET(LAMBDA(r,XLOOKUP(1,r,A1:A6))(B1:B6),COUNT(U),0)`,
            // `=OFFSET(INDEX(A1:A6,1+0,1),COUNT(U),0)` and `=OFFSET(INDEX(A1:A6,1,1+0),COUNT(U),0)`
            // are 50, A5).
            (format!("=OFFSET(LAMBDA(r,XLOOKUP(10,r,A1:A3))(B1:B3),COUNT({u}),0)"), vec![n(4.0)]),
            (format!("=OFFSET(INDEX(A1:A5,1+0,1),COUNT({u}),0)"), vec![n(4.0)]),
            (format!("=OFFSET(INDEX(A1:A5,1,1+0),COUNT({u}),0)"), vec![n(4.0)]),
            // The range operator over a reference carrying the whole's is worked out over both: it
            // shows the area from the whole's cell, and a function reading it sees the one value's
            // (Excel 16.0.20625, cfr2 fx-fn-178-1, fx-fn-ff0-1, fx-fn-b9u-2, A1:A6 holding 10..60
            // and B1:B6 1..6: `=INDIRECT("A"&COUNT(U)):A5` spills 30;40;50, `=SUM(..)` of it is 150
            // and `=ROWS(..)` 5; `=XLOOKUP(COUNT(U),B1:B6,A1:A6):A6` spills 40;50;60 for U
            // standing for 4;2;5;1).
            (format!(r#"=INDIRECT("A"&COUNT({u})):A5"#), vec![n(3.0), n(4.0), n(5.0)]),
            (format!(r#"=SUM(INDIRECT("A"&COUNT({u})):A5)"#), vec![n(15.0)]),
            (format!(r#"=ROWS(INDIRECT("A"&COUNT({u})):A5)"#), vec![n(5.0)]),
            (format!("=XLOOKUP(COUNT({u}),A1:A3,A1:A3):A5"), vec![n(3.0), n(4.0), n(5.0)]),
            (format!("=SUM(XLOOKUP(COUNT({u}),A1:A3,A1:A3):A5)"), vec![n(15.0)]),
        ] {
            assert_eq!(shown(book.dynamic(&formula)), expected, "{formula}");
        }
    }

    /// An array held in a group's cell is read as one value beside a name for one cell and a lookup over
    /// whole columns or rows, as beside a cell and a lookup over ranges, and whole beside an array formula
    /// (Excel 16.0.20625, dc-lugja: 3 and 16).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn a_reference_of_known_size_makes_no_array_formula() {
        let mut book = data();
        book.name("One", "Sheet1!$A$1")
            .name("Three", "Sheet1!$A$1:$A$3")
            .name("Ends", "Sheet1!$A$1:Sheet1!$A$3")
            .name("Areas", "Sheet1!$A$1,Sheet1!$B$1")
            .name("ColA", "Sheet1!$A:$A")
            .name("ColB", "Sheet1!$B:$B");
        let t = r#"TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{3,9,4}),0,0),1,2))"#;
        for (beside, sum) in [
            ("A1*1", 3.0),
            ("One*1", 3.0),
            ("SUM(One*1)", 3.0),
            ("OFFSET(One,1,0)", 3.0),
            ("VLOOKUP(2,A:B,One,0)", 3.0),
            ("XLOOKUP(2,A:A,B:B)*1", 3.0),
            ("XLOOKUP(2,1:1,2:2)*1", 3.0),
            ("XLOOKUP(2,ColA,ColB)*1", 3.0),
            ("Three*1", 16.0),
            ("Ends*1", 16.0),
            ("Areas*1", 16.0),
            ("ColA*1", 16.0),
            ("XLOOKUP(2,A:A,B:C)*1", 16.0),
        ] {
            let formula = format!("=LET(t,{t},z,{beside},SUM(t))");
            assert_eq!(book.dynamic(&formula), n(sum), "{formula}");
        }
    }

    /// A formula that calls CELL shows its answer over the whole array wherever it was worked out
    /// over one value standing for one (Excel 16.0.20625, cfr2 fx-fn-ff0-2, U standing for 3;1;4,
    /// A1:A5 holding 10..50 and B1:B5 1..5: `=CELL("row",XLOOKUP(COUNT(U),B1:B5,A1:A5))` 3,
    /// `=CELL("row",OFFSET(A1,COUNT(U),0))` 4, `=CELL("contents",CHOOSE(COUNT(U),A1,A2,A3))` 30,
    /// `=CELL("address",A1)&COUNT(U)` $A$13, `=CELL(IF(COUNT(U)=3,"row","col"),C1)` 1, while
    /// `=ROW(XLOOKUP(COUNT(U),B1:B5,A1:A5))+0*NOW()` is 1, as without NOW).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn a_formula_calling_cell_shows_its_answer_over_the_whole() {
        let mut book = data();
        // A4 as in cfr2 fx-fn-ff0-2, where `=CELL("contents",OFFSET(A1,COUNT(U),0))` is A4's 40
        // and (fx-fn-x02-1) `=CELL("address",OFFSET(A1,COUNT(U),0))` is $A$4.
        book.number("A4", 40.0);
        let u = r#"TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))"#;
        for (formula, expected) in [
            (format!(r#"=CELL("row",XLOOKUP(COUNT({u}),A1:A3,B1:B3))"#), n(3.0)),
            (format!(r#"=CELL("row",OFFSET(A1,COUNT({u}),0))"#), n(4.0)),
            (format!(r#"=CELL("contents",OFFSET(A1,COUNT({u}),0))"#), n(40.0)),
            (format!(r#"=CELL("address",OFFSET(A1,COUNT({u}),0))"#), t("$A$4")),
            (format!(r#"=CELL("contents",CHOOSE(COUNT({u}),A1,A2,A3))"#), n(3.0)),
            (format!(r#"=CELL("address",A1)&COUNT({u})"#), t("$A$13")),
            (format!(r#"=CELL(IF(COUNT({u})=3,"row","col"),C1)"#), n(1.0)),
            // Naming CELL counts, as a call never run or as a function value, and a final `+`
            // keeps its whole (cfr2 fx-fn-b9u-4: `=IF(FALSE,CELL("row",A1),COUNT(U))` 3,
            // `=LET(f,CELL,f("row",XLOOKUP(COUNT(U),B1:B5,A1:A5)))` 3,
            // `=XLOOKUP(COUNT(U),B1:B5,A1:A5)+0*CELL("row",A1)` 30, `=SUM(U)+0*CELL("row",A1)` 8).
            (format!(r#"=IF(FALSE,CELL("row",A1),COUNT({u}))"#), n(3.0)),
            (format!(r#"=LET(f,CELL,f("row",XLOOKUP(COUNT({u}),A1:A3,B1:B3)))"#), n(3.0)),
            (format!(r#"=XLOOKUP(COUNT({u}),A1:A3,B1:B3)+0*CELL("row",A1)"#), n(30.0)),
            (format!(r#"=SUM({u})+0*CELL("row",A1)"#), n(8.0)),
            // ISREF reads INDIRECT's reference over the whole, not its cells (cfr2 fx-fn-ff0-3:
            // `=ISREF(INDIRECT("A1:A"&COUNT(U)))&CELL("row",A1)` is TRUE1).
            (format!(r#"=ISREF(INDIRECT("A1:A"&COUNT({u})))&CELL("row",A1)"#), t("TRUE1")),
            // AREAS over the whole reads the reference INDEX gives there, INDEX(A1:A3,3), while over
            // the one value INDEX(A1:A1,3) is #REF! (cfr2 fx-fn-ff0-3:
            // `=AREAS(INDEX(INDIRECT("A1:A"&COUNT(U)),3))&CELL("row",A1)` is 11).
            (format!(r#"=AREAS(INDEX(INDIRECT("A1:A"&COUNT({u})),3))&CELL("row",A1)"#), t("11")),
        ] {
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
    }

    /// TRANSPOSE of a reference a group's cell holds spills the turned range where it is the formula's
    /// answer, and below a place that takes an array it turns the reference's intersection with the
    /// formula's cell (Excel 16.0.20625,
    /// sweep280 lookup r12 A14, whole r15 ix2, cfr2 fx-fn-uvm-1, the formula in row 1:
    /// `=TRANSPOSE(INDEX(GROUPBY({"a";"b"},{1;3},LAMBDA(x,A1:A2),0,0),1,2))` spills 10|20 over
    /// 10;20, `=ROWS(..)` and `=COLUMNS(..)` of it are 1, `=SUM(..)` 10, and over A2:A3, which row 1
    /// does not meet, `=SUM(..)` is #VALUE!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn transpose_of_a_group_cells_reference_spills_it_and_below_a_call_turns_its_intersection() {
        let mut book = data();
        let g = |range: &str| format!(r#"TRANSPOSE(INDEX(GROUPBY({{"a";"b"}},{{1;3}},LAMBDA(x,{range}),0,0),1,2))"#);
        let value = book.dynamic_at(&format!("={}", g("A1:A3")), "Z1");
        let array = value.as_array().unwrap_or_else(|| panic!("{value:?}"));
        assert_eq!(array.iter_row_major().cloned().collect::<Vec<_>>(), [n(1.0), n(2.0), n(3.0)]);
        assert_eq!((array.shape().rows, array.shape().cols), (1, 3));
        for (formula, expected) in [
            (format!("=ROWS({})", g("A1:A3")), n(1.0)),
            (format!("=COLUMNS({})", g("A1:A3")), n(1.0)),
            (format!("=SUM({})", g("A1:A3")), n(1.0)),
            (format!("=SUM({})", g("A2:A3")), e(W::Value)),
        ] {
            assert_eq!(book.dynamic_at(&formula, "Z1"), expected, "{formula}");
        }
    }

    /// Beside an array given on as one value, an array worked out element by element makes it read
    /// whole. What IFERROR and IFNA give back over a constant is the constant at a place that takes
    /// an array, and worked out at any other place, IF, a LET name and a group's cell included
    /// (Excel 16.0.20625, sweep280 whole r10 vs7, fr1, r16 fc1, fc2; money r9 GB4).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn filter_include_from_iferror_reads_a_one_value_array_as_one_value() {
        let mut book = data();
        let t = r#"TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{8,2,7}),0,0),1,2))"#;
        let four = r#"TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,2,9,4}),0,0),1,2))"#;
        for (formula, expected) in [
            (format!("=LET(t,{t},ROWS(FILTER(t,IFERROR({{1;0;1}},0))))"), e(W::Value)),
            (format!("=LET(t,{four},ROWS(FILTER(t,IFNA({{1;0;1;1}},0))))"), e(W::Value)),
            (format!("=LET(t,{t},ROWS(FILTER(t,{{1;0;1}}+0)))"), n(2.0)),
            (format!("=LET(t,{t},ROWS(FILTER(t,VSTACK(IFERROR({{1;0;1}},0)))))"), e(W::Value)),
            (format!("=LET(t,{t},ROWS(FILTER(t,IF(TRUE,IFERROR({{1;0;1}},0)))))"), n(2.0)),
            (format!("=LET(t,{t},ROWS(FILTER(t,LET(z,IFERROR({{1;0;1}},0),z))))"), n(2.0)),
            (format!("=LET(t,{t},ROWS(FILTER(t,IFERROR(IFERROR({{1;0;1}},0),0))))"), n(2.0)),
            (format!("=LET(t,{t},SUM(CHOOSEROWS(t,IFERROR({{2;3}},0))))"), n(9.0)),
        ] {
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
        let formula = r#"=INDEX(GROUPBY({"a";"b"},{1;2},LAMBDA(x,IFNA({7,8},0)),0,0),1,2)"#;
        let value = book.dynamic(formula);
        let array = value.as_array().unwrap_or_else(|| panic!("{formula}: {value:?}"));
        assert!(!array.is_boxed(), "{formula}: {value:?}");
        assert_eq!(array.cell_count(), 2, "{formula}");
        let formula = r#"=INDEX(GROUPBY({"a";"b"},{1;2},LAMBDA(x,VSTACK(IFNA({7,8},0))),0,0),1,2)"#;
        let value = book.dynamic(formula);
        let array = value.as_array().unwrap_or_else(|| panic!("{formula}: {value:?}"));
        assert!(array.is_boxed(), "{formula}: {value:?}");
    }

    /// Excel 20625 (dc-mlhgn). A scalar INDEX still returns a reference.
    /// An array selector returns values, even with one selector or a zero
    /// selecting an entire row. A reference consumer keeps element errors.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn index_array_selectors_give_cell_values_to_reference_consumers() {
        let mut book = data();
        book.set("A2", e(W::NA));
        for name in ["ISFORMULA", "FORMULATEXT", "ROW", "COLUMN", "AREAS"] {
            let formula = format!("={name}(INDEX(A1:B3,{{2;3;4}},1))");
            assert_eq!(
                book.dynamic(&formula),
                rows(&[&[e(W::NA)], &[e(W::Value)], &[e(W::Ref)]]),
                "{formula}"
            );
        }
        assert_eq!(book.dynamic("=INDEX(A1:B3,{1;3},0)"), numbers(&[&[1.0], &[3.0]]));
        assert_eq!(book.dynamic("=INDEX(A1:B3,0,{1,2})"), numbers(&[&[1.0, 10.0]]));
        assert_eq!(book.dynamic("=ROW(INDEX(A1:B3,3,1))"), n(3.0));
        // Formula evaluation retains a one-element array until placement.
        assert_eq!(book.dynamic("=ROW(INDEX(A1:B3,{3},1))"), rows(&[&[e(W::Value)]]));
        assert_eq!(book.dynamic("=ROW(OFFSET(A1,{0;1},0))"), numbers(&[&[1.0], &[2.0]]));
    }

    /// Touchstone 16.0.20625, dc-mlhgn. A single range stays whole.
    /// Computed arrays and arrays of references each supply one argument
    /// per position, including the errors returned by OFFSET.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn getpivotdata_lifts_the_data_field_and_pivot_table() {
        let mut book = data();
        assert_eq!(
            book.dynamic(r#"=GETPIVOTDATA({"Sales",#NUM!},{#DIV/0!;1})"#),
            rows(&[&[e(W::Div0), e(W::Num)], &[e(W::Ref), e(W::Num)]])
        );
        assert_eq!(book.dynamic("=GETPIVOTDATA(1/0,A1:A2)"), e(W::Div0));
        assert_eq!(
            book.dynamic("=GETPIVOTDATA(OFFSET(A1,{-1;0},0),1/0)"),
            rows(&[&[e(W::Ref)], &[e(W::Div0)]])
        );
        assert_eq!(
            book.dynamic("=GETPIVOTDATA(1/0,OFFSET(A1,{0;1},0))"),
            rows(&[&[e(W::Div0)], &[e(W::Div0)]])
        );
        // A field name takes a value. Reference elements there give
        // #VALUE!, while an out-of-sheet OFFSET keeps its own #REF!.
        assert_eq!(
            book.dynamic(r#"=GETPIVOTDATA("Sum",A2,OFFSET(A1,{-1;0},0),1)"#),
            rows(&[&[e(W::Ref)], &[e(W::Value)]])
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn functions_of_single_values_lift() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=ROUND({1.25,2.75},1)"),
            numbers(&[&[1.3, 2.8]])
        );
        assert_eq!(
            book.dynamic("=ROUND(2.345,{0;1;2})"),
            numbers(&[&[2.0], &[2.3], &[2.35]])
        );
        assert_eq!(
            book.dynamic("=ISNUMBER({1,\"a\"})"),
            rows(&[&[b(true), b(false)]])
        );
        assert_eq!(
            book.dynamic("=NOT({TRUE,FALSE})"),
            rows(&[&[b(false), b(true)]])
        );
        // An aggregate takes the array whole.
        assert_eq!(book.dynamic("=SUM({1,2,3}*2)"), n(12.0));
        assert_eq!(book.dynamic("=SUMPRODUCT({1,2},{3,4})"), n(11.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn lazy_selectors_lift_over_an_array_that_decides() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=IF({TRUE,FALSE},1,2)"),
            numbers(&[&[1.0, 2.0]])
        );
        assert_eq!(
            book.dynamic("=IF({1,0,1},{10,20,30},\"n\")"),
            rows(&[&[n(10.0), t("n"), n(30.0)]])
        );
        assert_eq!(
            book.dynamic("=CHOOSE({1,2},\"a\",\"b\")"),
            rows(&[&[t("a"), t("b")]])
        );
        assert_eq!(
            book.dynamic("=IFERROR({1,#N/A,3},0)"),
            numbers(&[&[1.0, 0.0, 3.0]])
        );
        assert_eq!(
            book.dynamic("=IFNA({#N/A,#DIV/0!},\"x\")"),
            rows(&[&[t("x"), e(W::Div0)]])
        );
        // A scalar decision stays lazy: the untaken branch does not run.
        assert_eq!(book.dynamic("=IF(TRUE,1,1/0)"), n(1.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn dynamic_formulas_lift_over_ranges_and_spill() {
        let mut book = data();
        assert_eq!(book.dynamic("=A1:A3*2"), numbers(&[&[2.0], &[4.0], &[6.0]]));
        assert_eq!(
            book.dynamic("=A1:A3+B1:B3"),
            numbers(&[&[11.0], &[22.0], &[33.0]])
        );
        assert_eq!(book.dynamic("=SUM(A1:A3*B1:B3)"), n(140.0));
        assert_eq!(
            book.dynamic("=A1:B2"),
            numbers(&[&[1.0, 10.0], &[2.0, 20.0]])
        );
        assert_eq!(book.dynamic("=SUM(IF(A1:A3>1,1,0))"), n(2.0));
        // The final-reference display boundary also applies to a bare range. The W111
        // selected-reference regressions exercise its recorded blank-to-zero behavior.
        assert_eq!(
            book.dynamic("=A1:A4"),
            numbers(&[&[1.0], &[2.0], &[3.0], &[0.0]])
        );
    }

    /// W111 independent MOD padding case 00008: the third dividend's #VALUE!
    /// precedes the divisor's absent third coordinate.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_padding_keeps_earlier_argument_errors() {
        let mut book = Book::new();
        book.number("A100", f64::from_bits(0x4027b5c108bb5758))
            .number("A101", f64::from_bits(0xc02c90d8b901f086))
            .number("A102", f64::from_bits(0x402b94685e64e5f0));
        assert_eq!(
            book.dynamic("=MOD(CHOOSE({1;2;3},A100,A101,#VALUE!),CHOOSE({1;2},#NAME?,A102))"),
            rows(&[
                &[e(W::Name)],
                &[n(f64::from_bits(0x402a97f803c7db5a))],
                &[e(W::Value)]
            ])
        );
    }

    /// W111 text discovery cases 01616 and 01720 preserve the earlier text error
    /// when a later argument has no element at that position.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_text_padding_keeps_argument_order() {
        let mut book = Book::new();
        book.number("A100", 123.0)
            .number("A101", -0.5)
            .number("A102", 1.0)
            .number("A103", 1.0)
            .number("A104", 2.0);
        assert_eq!(
            book.dynamic("=MID(CHOOSE({1,2,3;4,5,6},#N/A,#DIV/0!,#DIV/0!,FALSE,#N/A,A100),CHOOSE({1,2;3,4},#REF!,\"2\",A101,A102),CHOOSE({1,2,3},\"2\",A103,A104))"),
            rows(&[
                &[e(W::NA), e(W::Div0), e(W::Div0)],
                &[e(W::Value), e(W::NA), e(W::NA)]
            ])
        );
        book.number("A101", 123.0).number("A102", 123.0);
        assert_eq!(
            book.dynamic("=EXACT(CHOOSE({1,2;3,4;5,6},\"abc\",\"abc\",\"\",A100,\"\",#DIV/0!),CHOOSE({1,2;3,4},A101,A102,\"\",\"\"))"),
            rows(&[
                &[CalcValue::logical(false), CalcValue::logical(false)],
                &[CalcValue::logical(true), CalcValue::logical(false)],
                &[e(W::NA), e(W::Div0)]
            ])
        );
    }

    /// W111 depreciation padding case 00000: a missing salvage coordinate does
    /// not hide the earlier cost error. The scalar depreciation kernel is unchanged.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_three_argument_padding_keeps_argument_order() {
        let mut book = Book::new();
        for cell in ["A100", "A101", "A102", "A103"] {
            book.number(cell, 1000.0);
        }
        for cell in ["A104", "A105", "A106", "A107"] {
            book.number(cell, 100.0);
        }
        book.number("A108", 10.0);
        assert_eq!(
            book.dynamic("=SLN(CHOOSE({1,2,3;4,5,6},A100,A101,#REF!,A102,A103,#REF!),CHOOSE({1,2;3,4},A104,A105,A106,A107),A108)"),
            rows(&[
                &[n(90.0), n(90.0), e(W::Ref)],
                &[n(90.0), n(90.0), e(W::Ref)]
            ])
        );
    }

    /// Independent W111 depreciation padding cases 00209/00334/00459 keep
    /// #N/A before a later optional argument's error. Preserve these controls
    /// while extending argument-order padding to the other measured functions.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_padding_preserves_optional_argument_controls() {
        let mut book = Book::new();
        for cell in ["A100", "A101", "A102", "A103"] {
            book.number(cell, f64::from_bits(0x40957c0000000000));
        }
        book.number("A104", 125.0)
            .number("A105", 9.75)
            .number("A106", 3.125);
        for (function, optional, expected) in [
            ("DB", 4.5, 0x406b2be01a63a02a),
            ("DDB", 1.5, 0x40628a73e06e783b),
        ] {
            for cell in ["A107", "A108", "A109", "A110"] {
                book.number(cell, optional);
            }
            let formula = format!(
                "={function}(CHOOSE({{1,2;3,4}},A100,A101,A102,A103),A104,A105,A106,CHOOSE({{1,2,3;4,5,6}},A107,A108,#NULL!,A109,A110,#NULL!))"
            );
            let result = n(f64::from_bits(expected));
            assert_eq!(
                book.dynamic(&formula),
                rows(&[
                    &[result.clone(), result.clone(), e(W::NA)],
                    &[result.clone(), result, e(W::NA)]
                ]),
                "{formula}"
            );
        }
        book.number("A106", 1.125)
            .number("A107", 3.375)
            .number("A108", 1.5);
        let result = n(f64::from_bits(0x40764227a2b5d435));
        assert_eq!(
            book.dynamic("=VDB(CHOOSE({1,2;3,4},A100,A101,A102,A103),A104,A105,A106,A107,A108,CHOOSE({1,2,3;4,5,6},TRUE,TRUE,#NULL!,TRUE,TRUE,#NULL!))"),
            rows(&[
                &[result.clone(), result.clone(), e(W::NA)],
                &[result.clone(), result, e(W::NA)]
            ])
        );
    }

    /// W111 depreciation padding cases 00030/00045/00060: an already formed
    /// cost error precedes a later padded salvage coordinate, even for functions
    /// whose optional argument validation otherwise precedes their kernel call.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_padding_keeps_formed_prefix_errors() {
        let mut book = Book::new();
        for cell in ["A100", "A101", "A102", "A103"] {
            book.number(cell, 1000.0);
        }
        for cell in ["A104", "A105", "A106", "A107"] {
            book.number(cell, 100.0);
        }
        book.number("A108", 10.0).number("A109", 2.0);
        for (function, optional, expected) in [
            ("DB", 6.0, 0x4067190624dd2f1a),
            ("DDB", 2.0, 0x4064000000000000),
        ] {
            book.number("A110", optional);
            let formula = format!(
                "={function}(CHOOSE({{1,2,3;4,5,6}},A100,A101,#REF!,A102,A103,#REF!),CHOOSE({{1,2;3,4}},A104,A105,A106,A107),A108,A109,A110)"
            );
            let result = n(f64::from_bits(expected));
            assert_eq!(
                book.dynamic(&formula),
                rows(&[
                    &[result.clone(), result.clone(), e(W::Ref)],
                    &[result.clone(), result, e(W::Ref)]
                ]),
                "{formula}"
            );
        }
        book.number("A109", 1.0)
            .number("A110", 2.0)
            .number("A111", 2.0);
        assert_eq!(
            book.dynamic("=VDB(CHOOSE({1,2,3;4,5,6},A100,A101,#REF!,A102,A103,#REF!),CHOOSE({1,2;3,4},A104,A105,A106,A107),A108,A109,A110,A111,TRUE)"),
            rows(&[
                &[n(160.0), n(160.0), e(W::Ref)],
                &[n(160.0), n(160.0), e(W::Ref)]
            ])
        );
    }

    /// W111 prepared rounding cases 00424/00661 record padded #N/A before
    /// coercion of the earlier text "(1.5)". No rounding algorithm changes here.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn eager_padding_preserves_rounding_coercion_controls() {
        let mut book = Book::new();
        for (cell, value) in [
            ("B200", 0xc068880000000000),
            ("C200", 0xc085f40000000000),
            ("B201", 0xc069f40000000000),
            ("C201", 0xc0be4f0000000000),
            ("A100", 0x401e000000000000),
        ] {
            book.number(cell, f64::from_bits(value));
        }
        book.set("D200", t("(1.5)")).set("D201", t("(1.5)"));
        assert_eq!(
            book.dynamic("=ROUNDDOWN(B200:D201,CHOOSE({1,2},A100,#DIV/0!))"),
            rows(&[
                &[n(f64::from_bits(0xc068880000000000)), e(W::Div0), e(W::NA)],
                &[n(f64::from_bits(0xc069f40000000000)), e(W::Div0), e(W::NA)]
            ])
        );
        book.set("B200", CalcValue::empty())
            .number("C200", f64::from_bits(0xc0a0a00000000000))
            .number("D200", f64::from_bits(0x4089b80000000000))
            .number("B201", f64::from_bits(0x4086f00000000000))
            .number("C201", f64::from_bits(0xc081390000000000))
            .set("G200", CalcValue::empty())
            .number("H200", -2.0);
        assert_eq!(
            book.dynamic("=ROUNDUP(B200:D201,G200:H200)"),
            rows(&[
                &[n(0.0), n(f64::from_bits(0xc0a1300000000000)), e(W::NA)],
                &[
                    n(f64::from_bits(0x4086f00000000000)),
                    n(f64::from_bits(0xc082c00000000000)),
                    e(W::NA)
                ]
            ])
        );
    }

    /// The legacy rows measured in Excel 16.0 (see the module documentation), each entered in row 2
    /// unless it says otherwise.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn legacy_formulas_intersect_where_excel_writes_at() {
        let mut book = data();
        let cases: [(&str, &str, _); 18] = [
            ("=A1:A3*1", "I2", n(2.0)),
            ("={1,2}*2", "I2", n(2.0)),
            ("=ABS({-1,-2})", "I4", n(1.0)),
            ("={4,5,6}", "I6", n(4.0)),
            ("=IFERROR(A1:A3,0)", "I2", n(2.0)),
            ("=A1:A3", "I3", n(3.0)),
            ("=A1:A3", "I5", e(W::Value)),
            ("=SUM(A1:A3*2)", "I2", n(4.0)),
            ("=SUM(ABS(A1:A3))", "I2", n(2.0)),
            ("=SUM({1,2}*2)", "I2", n(6.0)),
            ("=SUM(ABS({-1,-2}))", "I2", n(3.0)),
            ("=SUM({1,2}*A1:A2)", "I2", n(6.0)),
            ("=SUMPRODUCT(A1:A3*2)", "I2", n(12.0)),
            ("=SUMPRODUCT((A1:A3>1)*B1:B3)", "I2", n(50.0)),
            ("=SUMPRODUCT(ABS(A1:A3))", "I2", n(6.0)),
            ("=SUMPRODUCT(IFERROR(A1:A3,0))", "I2", n(2.0)),
            ("=SUM(IF(TRUE,A1:A3))", "I2", n(6.0)),
            ("=SUM(IFERROR(A1:A3,0))", "I2", n(2.0)),
        ];
        for (formula, at, expected) in cases {
            assert_eq!(book.legacy_at(formula, at), expected, "{formula} in {at}");
        }
        assert_eq!(book.legacy_at("=IF(A1:A3>1,1,0)", "I7"), e(W::Value));
        assert_eq!(book.legacy_at("=SUMPRODUCT(IF(A1:A3>1,1,0))", "I2"), n(1.0));
        assert_eq!(book.legacy_at("=COUNT(A1:A3*1)", "I2"), n(1.0));
        assert_eq!(book.legacy_at("=MAX(A1:A3*1)", "I2"), n(2.0));
        assert_eq!(
            book.legacy_at("=LOOKUP(2,1/(A1:A3=2),B1:B3)", "I2"),
            n(20.0)
        );
    }

    /// Excel stores these as ordinary formulas (Excel 16.0.20625, 2026-12-23, entered in H20 beside no cell of the
    /// ranges; dc-i2k9s): IF and CHOOSE run over an array constant take a branch's range whole, and TYPE reads what
    /// SWITCH or TAKE gives whole.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn dc_i2k9s_ordinary_formulas_take_what_an_array_selects_whole() {
        let mut book = data();
        for (formula, expected) in [
            ("=SUM(CHOOSE({1,2},A1:A3,A1:A3))", 12.0),
            ("=SUM(IF({1;1;1},A1:A3))", 6.0),
            ("=SUM(IF({1;1;1},A1:A3,0))", 6.0),
            ("=SUM(IF({1;0},1,2))", 3.0),
            ("=SUM(IF(TRUE,{1,2}))", 3.0),
            ("=TYPE(SWITCH(1,1,A1:A2))", 64.0),
            ("=TYPE(TAKE(A1:A3,2))", 64.0),
            ("=VLOOKUP(2,CHOOSE({1,2},A1:A3,B1:B3),2,0)", 20.0),
        ] {
            assert_eq!(book.legacy_at(formula, "I20"), n(expected), "{formula}");
        }
    }

    /// Where the measurements do not say what a legacy formula does, a range at a single-value place
    /// is refused, never guessed.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn legacy_formulas_refuse_unmeasured_places() {
        let mut book = data();
        // XLOOKUP's lookup array and CHISQ.TEST's ranges, which this row used before, were
        // measured by L3 (dc-m3u) and dc-10y and lift. COUNTIFS's range takes only a reference,
        // so Excel refuses to enter this formula, and so does compile (dc-mx3x: `=COUNTIFS(1+1,1)`
        // and `=COUNTBLANK(A1:A2+0)` are refused). COUNTIF's lifts an array of references
        // (dc-b1l).
        let outcome = book.eval_in(FormulaForm::Legacy, "=COUNTIFS(A1:A3*1,1)", "I2");
        assert!(
            matches!(
                outcome,
                Err(CompileError::Rejected {
                    rule: calc_fml::Rejection::Function {
                        rule: calc_fml::EntryRule::ReferenceRequired { index: 0 },
                        ..
                    },
                    ..
                })
            ),
            "{outcome:?}"
        );
    }
}

/// L1 (dc-mzk): the range, union and intersection operators, implicit intersection (`@`), spill
/// references (`#`) and OFFSET, through `calc_fml::evaluate`.
///
/// Ported in kind from OxFml's evaluator tests (`evaluator_dispatches_range_and_intersection_*`,
/// `evaluator_runs_indirect_offset_and_iferror`, OxFml 15daac5), which ran without a grid; the
/// values here are Excel 16.0's, measured through COM on 2026-10-23 where a row says so.
mod references {
    use super::*;

    fn grid() -> Book {
        let mut book = Book::new();
        for row in 1..=10u32 {
            for (col, letter) in ["A", "B", "C", "D", "E"].iter().enumerate() {
                book.number(
                    &format!("{letter}{row}"),
                    f64::from(100 * row) + col as f64 + 1.0,
                );
            }
        }
        book
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_range_operator_spans_its_operands() {
        let mut book = grid();
        // A1:B2:C4 is A1:C4 (Excel: =ROWS(A1:B2:C4) is 4).
        assert_eq!(book.dynamic("=ROWS(A1:B2:C4)"), n(4.0));
        assert_eq!(book.dynamic("=COLUMNS(A1:B2:C4)"), n(3.0));
        assert_eq!(
            book.dynamic("=SUM((A1):(B2))"),
            n(101.0 + 102.0 + 201.0 + 202.0)
        );
        assert_eq!(
            book.dynamic("=SUM(A1:INDEX(A1:A10,3))"),
            n(101.0 + 201.0 + 301.0)
        );
        assert_eq!(book.dynamic("=ROWS(Sheet1!A1:Sheet1!A4)"), n(4.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_intersection_operator_takes_shared_cells() {
        let mut book = grid();
        assert_eq!(
            book.dynamic("=A1:C3 B2:D4"),
            numbers(&[&[202.0, 203.0], &[302.0, 303.0]])
        );
        assert_eq!(
            book.dynamic("=SUM(A1:C3 B2:D4)"),
            n(202.0 + 203.0 + 302.0 + 303.0)
        );
        // Excel: =SUM((A1:A2 B1:B2)) is #NULL!; areas on two sheets are #VALUE!.
        assert_eq!(book.dynamic("=SUM((A1:A2 B1:B2))"), e(W::Null));
        assert_eq!(
            book.dynamic("=SUM((Sheet1!A1:A2 Sheet2!A1:A2))"),
            e(W::Value)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_union_operator_joins_areas() {
        let mut book = grid();
        assert_eq!(book.dynamic("=SUM((A1:A2,C3))"), n(101.0 + 201.0 + 303.0));
        assert_eq!(book.dynamic("=COUNT((A1:A2,C3,A1))"), n(4.0));
        // Excel: =SUM((S1!A1,S2!A1)) is #VALUE!.
        assert_eq!(book.dynamic("=SUM((Sheet1!A1,Sheet2!A1))"), e(W::Value));
        // A union where one value is needed is #VALUE!.
        assert_eq!(book.dynamic("=ABS((A1,B1))"), e(W::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn implicit_intersection_takes_one_value() {
        let mut book = grid();
        // Excel: =@S1!C1:E10 entered on another sheet in D5 is S1!D5; in F5 and D11 #VALUE!.
        assert_eq!(book.dynamic_at("=@Sheet1!C1:E10", "Sheet2!D5"), n(504.0));
        assert_eq!(book.dynamic_at("=@Sheet1!C1:E10", "Sheet2!F5"), e(W::Value));
        assert_eq!(
            book.dynamic_at("=@Sheet1!C1:E10", "Sheet2!D11"),
            e(W::Value)
        );
        // A column takes the formula's row; a blank cell is 0 (Excel: =@S1!A1:A10 over a blank).
        assert_eq!(book.dynamic_at("=@Sheet1!B1:B10", "Sheet2!Z7"), n(702.0));
        assert_eq!(book.dynamic_at("=@Sheet1!F1:F10", "Sheet2!A5"), n(0.0));
        // Excel: =@{7,8} is 7; the file form _xlfn.SINGLE is the same operator.
        assert_eq!(book.dynamic("=@{7,8}"), n(7.0));
        assert_eq!(book.dynamic("=_xlfn.SINGLE({7,8})"), n(7.0));
        assert_eq!(book.dynamic("=SINGLE({7,8})"), n(7.0));
        assert_eq!(
            book.dynamic_at("=_xlfn.SINGLE(Sheet1!C1:E10)", "Sheet2!D5"),
            n(504.0)
        );
        // Excel: =@A1:A3 entered in H22 is #VALUE!.
        assert_eq!(book.dynamic_at("=@A1:A3", "H22"), e(W::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn spill_references_read_the_spilled_range() {
        let mut book = grid();
        let spilled = book.area("A1", "A3");
        let anchor = book.at("A1");
        book.spill(anchor, spilled);
        assert_eq!(book.dynamic("=SUM(A1#)"), n(101.0 + 201.0 + 301.0));
        // `_xlfn.ANCHORARRAY` is the file's spelling of `#`; typed, Excel refuses it (dc-mx3x:
        // `=SUM(_xlfn.ANCHORARRAY(B1))` and `=ANCHORARRAY(B1)` are refused at entry).
        assert!(matches!(
            book.eval_in(FormulaForm::Dynamic, "=SUM(_xlfn.ANCHORARRAY(A1))", "Z100"),
            Err(CompileError::Rejected {
                rule: calc_fml::Rejection::Grammar(calc_fml::GrammarRule::OperatorCall),
                ..
            })
        ));
        assert_eq!(book.dynamic("=ROWS(B1#)"), e(W::Ref));
        // A reader that does not know spills refuses the reference, naming L3.
        book.reader.spills = None;
        let outcome = book
            .eval_in(FormulaForm::Dynamic, "=SUM(A1#)", "Z100")
            .unwrap();
        assert_eq!(
            outcome,
            Err(EvalFault::NotModelled {
                construct: "a spilled range reference (#) the reader does not know",
                owner: "dc-b1l"
            })
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn offset_shifts_references() {
        let mut book = grid();
        assert_eq!(book.dynamic("=OFFSET(A1,2,1)"), n(302.0));
        assert_eq!(
            book.dynamic("=SUM(OFFSET(A1,1,1,2,2))"),
            n(202.0 + 203.0 + 302.0 + 303.0)
        );
        // Excel: an omitted or blank offset is 0.
        assert_eq!(book.dynamic("=OFFSET(A1,,1)"), n(102.0));
        assert_eq!(book.dynamic("=OFFSET(A1,Z50,0)"), n(101.0));
        assert_eq!(book.dynamic("=OFFSET(A1,-1,0)"), e(W::Ref));
        assert_eq!(book.dynamic("=ROWS(OFFSET(A5,0,0,-2))"), n(2.0));
        assert_eq!(
            book.dynamic("=OFFSET(A1,0,0,2,1)"),
            numbers(&[&[101.0], &[201.0]])
        );
        // Lifted, OFFSET gives an array of references (dc-b1l; Excel: =OFFSET(A1,{0;1},0) is
        // #VALUE! in each cell it spills to, which calc-engine shows, yet
        // =SUM(OFFSET(A1,{0;1;2},0)) adds the cells).
        let lifted = book
            .eval_in(FormulaForm::Dynamic, "=OFFSET(A1,{0;1},0)", "Z100")
            .unwrap();
        let Ok(lifted) = lifted else {
            panic!("{lifted:?}");
        };
        let array = lifted.as_array().expect("an array");
        assert_eq!(array.shape().rows, 2);
        assert!(
            array
                .iter_row_major()
                .all(|element| element.as_reference().is_some()),
            "{lifted:?}"
        );
        assert_eq!(book.dynamic("=SUM(OFFSET(A1,{0;1},0))"), n(302.0));
        // AGGREGATE reads each held reference as #VALUE! (Excel 16.0.20527, Touchstone
        // 2026-11-16, cell-context family reference-arrays: =AGGREGATE(9,0,OFFSET(A1,{0;1;2},0,2))
        // is #VALUE!); UNIQUE keeps references with the same top row together (fn8, Touchstone
        // 2026-11-17: =ROWS(UNIQUE(OFFSET(A1,{0;0;1},0))) is 2).
        assert_eq!(
            book.eval_in(
                FormulaForm::Dynamic,
                "=AGGREGATE(9,0,OFFSET(A1,{0;1},0,2))",
                "Z100"
            )
            .unwrap(),
            Ok(CalcValue::error(W::Value))
        );
        assert_eq!(
            book.eval_in(
                FormulaForm::Dynamic,
                "=ROWS(UNIQUE(OFFSET(A1,{0;0;1},0)))",
                "Z100"
            )
            .unwrap(),
            Ok(CalcValue::number(2.0))
        );
        // In a legacy formula OFFSET's result is intersected.
        assert_eq!(book.legacy_at("=OFFSET(A1,0,0,3,1)", "Z2"), n(201.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn ranges_meeting_values_follow_the_form() {
        let mut book = grid();
        let _ = CalcValue::empty();
        assert_eq!(book.legacy_at("=A1:A10+0", "Z4"), n(401.0));
        assert_eq!(book.dynamic("=ROWS(A1:A10+0)"), n(10.0));
    }
}

/// L1 (dc-mzk): defined names at workbook and sheet scope, named LAMBDAs, and the refusal of a
/// name a catalogue cannot supply, through `calc_fml::evaluate`.
///
/// Ported from OxFml's evaluator tests (OxFml 15daac5, `crates/oxfml_core/tests/
/// evaluator_tests.rs`: `evaluator_uses_defined_name_bindings_for_sum`,
/// `evaluator_direct_deref_of_unresolved_name_yields_name_error_value`,
/// `evaluator_invokes_defined_name_callable_binding`,
/// `evaluator_executes_bounded_recursive_defined_name_callable`,
/// `evaluator_executes_bounded_mutual_recursive_defined_name_callables`), with the names held by
/// the test workbook's catalogue.
mod names {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn workbook_names_hold_values_and_references() {
        let mut book = Book::new();
        book.number("Sheet1!B2", 40.0)
            .number("Sheet1!B3", 2.0)
            .name("InputValue", "=40")
            .name("TaxRate", "0.25")
            .name("Inputs", "Sheet1!$B$2:$B$3")
            .name("Total", "=SUM(Inputs)*(1+TaxRate)");
        assert_eq!(book.dynamic("=SUM(InputValue,2)"), n(42.0));
        assert_eq!(book.dynamic("=taxrate*4"), n(1.0));
        assert_eq!(book.dynamic("=SUM(Inputs)"), n(42.0));
        assert_eq!(book.dynamic("=ROWS(Inputs)"), n(2.0));
        assert_eq!(book.dynamic("=Total"), n(52.5));
        assert_eq!(book.dynamic("=Inputs"), numbers(&[&[40.0], &[2.0]]));
        // A legacy formula intersects a name's range as it does a written one.
        assert_eq!(book.legacy_at("=Inputs", "Sheet2!C3"), n(2.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn sheet_names_shadow_workbook_names() {
        let mut book = Book::new();
        book.name("Rate", "1").local_name("Sheet2", "Rate", "2");
        assert_eq!(book.dynamic_at("=Rate", "Sheet1!A1"), n(1.0));
        assert_eq!(book.dynamic_at("=Rate", "Sheet2!A1"), n(2.0));
        assert_eq!(book.dynamic_at("=Sheet2!Rate*10", "Sheet1!A1"), n(20.0));
        // Sheet1 holds no name of its own called Rate.
        assert_eq!(book.dynamic_at("=Sheet1!Rate", "Sheet2!A1"), e(W::Name));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn unknown_names_are_name_errors_and_unknown_catalogues_refuse() {
        let mut book = Book::new();
        assert_eq!(book.dynamic("=Missing"), e(W::Name));
        assert_eq!(book.dynamic("=IFERROR(Missing,2)"), n(2.0));
        // A call of a name no defined name holds could be a VBA or add-in function: refused.
        assert!(matches!(
            book.eval_in(FormulaForm::Dynamic, "=ISERROR(NoSuchFunction(1))", "Z100"),
            Err(CompileError::NotModelled {
                gap: calc_fml::Gap::UnknownFunction { .. },
                ..
            })
        ));
        // A catalogue that does not carry names: every name is refused, naming L3.
        book.catalog.names = None;
        match book.eval_in(FormulaForm::Dynamic, "=TaxRate*2", "Z100") {
            Err(CompileError::NotModelled {
                gap: calc_fml::Gap::Construct { construct, owner },
                ..
            }) => assert_eq!((construct, owner), ("a defined name", "dc-b1l")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            book.eval_in(FormulaForm::Dynamic, "=NoSuchFunction(1)", "Z100"),
            Err(CompileError::NotModelled {
                gap: calc_fml::Gap::UnknownFunction { .. },
                ..
            })
        ));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn names_with_relative_references_read_from_the_formula_cell() {
        // L3 (dc-m3u): a file stores a name's relative reference relative to A1, and Excel reads
        // it from the cell of the formula that uses the name, wrapping around the grid's edge
        // (Excel 16.0, 2026-10-23: LeftCell, `RC[-1]` stored as `Nm!XFD1`, is B3 in C3 and XFD1 in
        // A1).
        let mut book = Book::new();
        book.number("Y100", 7.0)
            .number("XFD1", 9.0)
            .number("B3", 5.0);
        book.name("Here", "Sheet1!A1")
            .name("LeftCell", "Sheet1!XFD1");
        assert_eq!(book.dynamic_at("=Here", "Y100"), n(7.0));
        assert_eq!(book.dynamic_at("=LeftCell", "C3"), n(5.0));
        assert_eq!(book.dynamic_at("=LeftCell", "A1"), n(9.0));
        assert_eq!(book.dynamic_at("=SUM(LeftCell)", "Z100"), n(7.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn named_lambdas_are_called_and_may_recurse() {
        // OxFml's rows call these Fact, IsEven and IsOdd, which are Excel's built-in FACT, ISEVEN and
        // ISODD: Excel calls the built-in for such a call, so they are renamed here.
        let mut book = Book::new();
        book.name("AddOne", "LAMBDA(x,x+1)")
            .name("MyFact", "=LAMBDA(n,IF(n<=1,1,n*MyFact(n-1)))")
            .name("EvenQ", "LAMBDA(n,IF(n=0,TRUE,OddQ(n-1)))")
            .name("OddQ", "LAMBDA(n,IF(n=0,FALSE,EvenQ(n-1)))");
        assert_eq!(book.dynamic("=AddOne(2)"), n(3.0));
        assert_eq!(book.dynamic("=MyFact(5)"), n(120.0));
        assert_eq!(book.dynamic("=EvenQ(10)"), b(true));
        assert_eq!(book.dynamic("=EvenQ(7)"), b(false));
        // A named LAMBDA reached as a value is #CALC! in a cell: the evaluator returns the LAMBDA.
        let value = book.dynamic("=AddOne");
        assert!(value.callable_value().is_some());
        assert_eq!(value.as_error(), Some(W::Calc));
        // A built-in name calls the built-in, never a name of that spelling.
        book.name("SUM", "LAMBDA(x,0)");
        assert_eq!(book.dynamic("=SUM(1,2)"), n(3.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn recursion_deeper_than_the_evaluator_nests_is_refused() {
        let mut book = Book::new();
        book.name("CountDown", "LAMBDA(n,IF(n<=0,0,1+CountDown(n-1)))");
        assert_eq!(book.dynamic("=CountDown(40)"), n(40.0));
        let deep = book
            .eval_in(FormulaForm::Dynamic, "=CountDown(5000)", "Z100")
            .unwrap();
        assert!(
            matches!(
                deep,
                Err(EvalFault::NotModelled {
                    owner: "dc-b1l",
                    ..
                })
            ),
            "{deep:?}"
        );
    }

    /// The deepest recursion the evaluator runs fits a 1 MB stack (the main thread's on Windows),
    /// in an unoptimised build: each level is a named LAMBDA call through IF, a lazy call.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn the_deepest_recursion_fits_a_one_megabyte_stack() {
        super::super::on_a_one_megabyte_stack(|| {
            let depth = calc_fml::MAX_CALL_DEPTH - 1;
            let mut book = Book::new();
            book.name("CountDown", "LAMBDA(n,IF(n<=0,0,1+CountDown(n-1)))");
            let outcome = book.dynamic(&format!("=CountDown({})", depth - 1));
            assert_eq!(outcome, n((depth - 1) as f64));
        });
    }

    /// dc-gvau3: Excel (build 20625, measured through Touchstone 2026-12-02) answers a named
    /// recursive LAMBDA `IF(n<=0,0,1+CD(n-1))` up to n = 5460 and gives #NUM! from 5461 (the
    /// recursion budget of 16,383 units, 3 per call). A host that runs the evaluation on a deep stack
    /// raises this thread's call-depth limit and gets Excel's depth; the default stays refused.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    /// Native-only: spawns a thread with a large stack.
    fn a_named_recursion_reaches_excels_depth_on_a_deep_stack() {
        let thread = std::thread::Builder::new()
            .stack_size(128 << 20)
            .spawn(|| {
                calc_fml::set_call_depth_limit(calc_fml::EXCEL_CALL_DEPTH);
                let mut book = Book::new();
                book.name("CD", "LAMBDA(n,IF(n<=0,0,1+CD(n-1)))");
                assert_eq!(book.dynamic("=CD(5460)"), n(5460.0));
                let past = book.dynamic("=CD(5461)");
                assert_eq!(
                    past,
                    CalcValue::error(W::Num),
                    "{past:?}"
                );
                // The LET-bound self-passing form: 4094 answers, 4095 is #NUM!.
                for (levels, want) in [(4094, n(4094.0)), (4095, CalcValue::error(W::Num))] {
                    let formula = format!(
                        "=LET(f,LAMBDA(g,k,IF(k<=0,0,1+g(g,k-1))),f(f,{levels}))"
                    );
                    assert_eq!(book.dynamic(&formula), want, "{levels}");
                }
                // Excel 16.0.20625 through a session Excel (sweep280 money rec1, rec2, 2026-12-19):
                // the budget ends the formula, so IFERROR and ISERROR see nothing to catch; SUM
                // around the call does not change the edge; a tail call of three arguments costs
                // 4 units a call.
                let rec = "LET(f,LAMBDA(g,n,IF(n<=0,0,1+g(g,n-1))),";
                let tail = "LET(f,LAMBDA(g,n,a,IF(n<=0,a,g(g,n-1,a+1))),";
                for (formula, want) in [
                    (format!("=IFERROR({rec}f(f,5000)),7)"), CalcValue::error(W::Num)),
                    (format!("={rec}ISERROR(f(f,5000)))"), CalcValue::error(W::Num)),
                    (format!("={rec}f(f,10))"), n(10.0)),
                    (format!("={rec}f(f,4093))"), n(4093.0)),
                    (format!("={rec}SUM(f(f,4093),1))"), n(4094.0)),
                    (format!("={rec}SUM(f(f,4094),1))"), n(4095.0)),
                    (format!("={rec}SUM(f(f,4095),1))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,4000,0))"), n(4000.0)),
                    (format!("={tail}f(f,5000,0))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,5461,0))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,8000,0))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,8190,0))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,8191,0))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,10000,0))"), CalcValue::error(W::Num)),
                ] {
                    assert_eq!(book.dynamic(&formula), want, "{formula}");
                }
                // The edges of the tail call of 2 to 6 arguments and of `1+g(g,n-1,a)`: a call
                // begins only while its arguments fit once more beside its cost (Excel 16.0.20625,
                // session Excel, sweep280 money r7rec, r8rec, 2026-12-19).
                let tail2 = "LET(f,LAMBDA(g,n,IF(n<=0,n,g(g,n-1))),";
                let tail4 = "LET(f,LAMBDA(g,n,a,b,IF(n<=0,a,g(g,n-1,a+1,b))),";
                let tail5 = "LET(f,LAMBDA(g,n,a,b,c,IF(n<=0,a,g(g,n-1,a+1,b,c))),";
                let tail6 = "LET(f,LAMBDA(g,n,a,b,c,d,IF(n<=0,a,g(g,n-1,a+1,b,c,d))),";
                let wait3 = "LET(f,LAMBDA(g,n,a,IF(n<=0,a,1+g(g,n-1,a))),";
                // Asked after the rule was chosen (sweep280 money/rec r9rec): waiting operands beside
                // several arguments, where "the cost twice" would end each one call sooner.
                let wait2a4 = "LET(f,LAMBDA(g,n,a,b,IF(n<=0,a,1+(1+g(g,n-1,a,b)))),";
                let wait1a5 = "LET(f,LAMBDA(g,n,a,b,c,IF(n<=0,a,1+g(g,n-1,a,b,c))),";
                let wait4a3 = "LET(f,LAMBDA(g,n,a,IF(n<=0,a,1+(1+(1+(1+g(g,n-1,a)))))),";
                for (formula, want) in [
                    (format!("={tail2}f(f,5459))"), n(0.0)),
                    (format!("={tail2}f(f,5460))"), CalcValue::error(W::Num)),
                    (format!("={tail}f(f,4094,0))"), n(4094.0)),
                    (format!("={tail}f(f,4095,0))"), CalcValue::error(W::Num)),
                    (format!("={tail4}f(f,3274,0,0))"), n(3274.0)),
                    (format!("={tail4}f(f,3275,0,0))"), CalcValue::error(W::Num)),
                    (format!("={tail5}f(f,2728,0,0,0))"), n(2728.0)),
                    (format!("={tail5}f(f,2729,0,0,0))"), CalcValue::error(W::Num)),
                    (format!("={tail6}f(f,2338,0,0,0,0))"), n(2338.0)),
                    (format!("={tail6}f(f,2339,0,0,0,0))"), CalcValue::error(W::Num)),
                    (format!("={wait3}f(f,3275,0))"), n(3275.0)),
                    (format!("={wait3}f(f,3276,0))"), CalcValue::error(W::Num)),
                    (format!("={wait2a4}f(f,2339,0,0))"), n(4678.0)),
                    (format!("={wait2a4}f(f,2340,0,0))"), CalcValue::error(W::Num)),
                    (format!("={wait1a5}f(f,2338,0,0,0))"), n(2338.0)),
                    (format!("={wait1a5}f(f,2339,0,0,0))"), CalcValue::error(W::Num)),
                    (format!("={wait4a3}f(f,2047,0))"), n(8188.0)),
                    (format!("={wait4a3}f(f,2048,0))"), CalcValue::error(W::Num)),
                ] {
                    assert_eq!(book.dynamic(&formula), want, "{formula}");
                }
                // The Touchstone rows: other shapes of the same budget.
                book.name("CA", "LAMBDA(k,IF(k<=0,0,CA(k-1)))");
                assert_eq!(book.dynamic("=CA(8190)"), n(0.0));
                assert_eq!(book.dynamic("=CA(8191)"), CalcValue::error(W::Num));
                book.name("CB", "LAMBDA(k,IF(k<=0,0,1+(1+CB(k-1))))");
                assert_eq!(book.dynamic("=CB(4095)"), n(8190.0));
                assert_eq!(book.dynamic("=CB(4096)"), CalcValue::error(W::Num));
                book.name("CM", "LAMBDA(k,IF(k<=0,0,MAX(CM(k-1),0)))");
                assert_eq!(book.dynamic("=CM(8190)"), n(0.0));
                assert_eq!(book.dynamic("=CM(8191)"), CalcValue::error(W::Num));
                // SWITCH and IFS work out every argument, so a recursion through them does not
                // end and the budget gives #NUM!, while IF, CHOOSE and IFERROR stop (Excel
                // 16.0.20625, sweep280 money r9 MISC1, REC1).
                for (formula, want) in [
                    ("=LET(f,LAMBDA(g,n,SWITCH(n,0,1,n*g(g,n-1))),f(f,3))", CalcValue::error(W::Num)),
                    ("=LET(f,LAMBDA(g,n,IFS(n=0,1,TRUE,n*g(g,n-1))),f(f,3))", CalcValue::error(W::Num)),
                    ("=LET(f,LAMBDA(g,n,SWITCH(n,0,2,1,3,n+g(g,n-1))),f(f,2))", CalcValue::error(W::Num)),
                    ("=LET(f,LAMBDA(g,n,IF(n=0,1,n*g(g,n-1))),f(f,3))", n(6.0)),
                    ("=LET(f,LAMBDA(g,n,CHOOSE(1+(n>0),1,n*g(g,n-1))),f(f,3))", n(6.0)),
                    ("=LET(f,LAMBDA(g,n,IFERROR(IF(n<1,2,n+g(g,n-1)),0)),f(f,4))", n(12.0)),
                    ("=LET(f,LAMBDA(g,n,IFS(n<1,2,TRUE,n)),f(f,4))", n(4.0)),
                ] {
                    assert_eq!(book.dynamic(formula), want, "{formula}");
                }
            })
            .expect("a thread with a 1 GB stack");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    }
}

/// L1 (dc-mzk): LET and LAMBDA, through `calc_fml::evaluate`.
///
/// Ported from OxFml's evaluator tests (OxFml 15daac5, `crates/oxfml_core/tests/
/// evaluator_tests.rs`: `evaluator_runs_let_*`, `evaluator_runs_immediate_lambda_invocation`,
/// `evaluator_runs_helper_bound_lambda_*`, `evaluator_uses_lexical_not_dynamic_scope_*`,
/// `evaluator_executes_*_returned_lambda_*`, `evaluator_*_optional_bracket_parameter`,
/// `evaluator_matches_excel_builtin_colliding_let_recursive_name_frontier_ftc_0443`,
/// `evaluator_preserves_non_builtin_let_recursive_name_self_application`,
/// `evaluator_projects_direct_helper_local_self_recursion_as_name_error`, and
/// `ftc_1013_case_insensitive_shadowing_tests.rs`), and Excel 16.0 rows measured through COM on
/// 2026-10-23.
mod lambda {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn let_binds_names_in_order() {
        let mut book = Book::new();
        book.number("A1", 5.0);
        assert_eq!(book.dynamic("=LET(x,1,x+2)"), n(3.0));
        assert_eq!(book.dynamic("=LET(x,2,y,x*3,x+y)"), n(8.0));
        assert_eq!(book.dynamic("=LET(r,A1,SUM(r,2))"), n(7.0));
        assert_eq!(book.dynamic("=LET(x,1,LET(x,2,x)+x)"), n(3.0));
        assert_eq!(book.dynamic("=LET(X,4,x*2)"), n(8.0));
        // The file form: Excel writes _xlfn.LET and _xlpm. before each name.
        assert_eq!(book.dynamic("=_xlfn.LET(_xlpm.x,3,_xlpm.x*2)"), n(6.0));
        assert_eq!(book.dynamic("=LET(a,{1,2,3},SUM(a*a))"), n(14.0));
        assert_eq!(book.dynamic("=LET(a,LET(b,2,b),a)"), n(2.0));
        assert_eq!(book.dynamic("=LET(x,1,y)"), e(W::Name));
        // A name that is no name, and an even number of arguments, do not compile.
        for refused in ["=LET(A1,1,A1)", "=LET(1,1,2)", "=LET(x,1)"] {
            assert!(
                matches!(
                    book.eval_in(FormulaForm::Dynamic, refused, "Z100"),
                    Err(CompileError::Rejected { .. })
                ),
                "{refused}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn let_omitted_binding_is_blank_in_body() {
        // Touchstone Formula2, Excel 16.0.20527: the binding is blank within the body.
        let mut book = Book::new();
        assert_eq!(book.dynamic("=LET(x,,x+1)"), n(1.0));
        assert_eq!(book.dynamic("=LET(x,,x)"), n(0.0));
        assert_eq!(book.dynamic("=LET(x,,ISBLANK(x))"), CalcValue::logical(true));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn invoking_an_error_value_preserves_the_error() {
        // Formula2 observations from Excel 16.0.20527 through Touchstone.
        let mut book = Book::new();
        book.name("ErrName", "=#N/A").name("NumName", "=5");
        assert_eq!(book.dynamic("=ErrName(1)"), e(W::NA));
        assert_eq!(book.dynamic("=IFERROR(ErrName(1),7)"), n(7.0));
        assert_eq!(book.dynamic("=NumName(1)"), e(W::Value));
        assert_eq!(book.dynamic("=LET(x,#N/A,x(1))"), e(W::NA));
        assert_eq!(book.dynamic("=LET(x,1/0,x(1))"), e(W::Div0));
        assert_eq!(book.dynamic("=LAMBDA(f,f(1))(NA())"), e(W::NA));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn lambdas_are_called_where_they_are_written_or_bound() {
        let mut book = Book::new();
        assert_eq!(book.dynamic("=LAMBDA(x,x+1)(2)"), n(3.0));
        assert_eq!(book.dynamic("=LAMBDA(200)()"), n(200.0));
        assert_eq!(book.dynamic("=LET(f,LAMBDA(x,x+1),f(2))"), n(3.0));
        assert_eq!(book.dynamic("=LET(f,LAMBDA(x,x^2),f(3))"), n(9.0));
        assert_eq!(book.dynamic("=LET(a,3,f,LAMBDA(x,x^2),f(a))"), n(9.0));
        // Lexical scope: f sees the x of its own LET.
        assert_eq!(
            book.dynamic("=LET(x,10,f,LAMBDA(y,x+y),LET(x,20,f(2)))"),
            n(12.0)
        );
        // A LAMBDA a LAMBDA returns keeps what it captured. (OxFml's rows name it `add5`, which is a
        // cell reference in Excel's grid, column ADD; Excel refuses it as a LET name.)
        assert_eq!(
            book.dynamic("=LET(adder,LAMBDA(n,LAMBDA(x,x+n)),addfive,adder(5),addfive(10))"),
            n(15.0)
        );
        assert_eq!(book.dynamic("=LAMBDA(n,LAMBDA(x,x+n))(5)(10)"), n(15.0));
        assert_eq!(
            book.dynamic(
                "=LET(base,100,adder,LAMBDA(n,LAMBDA(x,x+n+base)),addfive,adder(5),addfive(10))"
            ),
            n(115.0)
        );
        // A parameter shadows an outer name regardless of case (ftc-1013).
        assert_eq!(book.dynamic("=LET(N,4,LAMBDA(n,1/N)(2))"), n(0.5));
        assert_eq!(book.dynamic("=LET(N,4,LAMBDA(n,1/N)(0))"), e(W::Div0));
        // Lifting inside a body.
        assert_eq!(
            book.dynamic("=LAMBDA(v,v*2)({1,2})"),
            numbers(&[&[2.0, 4.0]])
        );
        // The file form.
        assert_eq!(
            book.dynamic("=_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.x,_xlpm.x+1),_xlpm.f(2))"),
            n(3.0)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn optional_parameters_and_arity() {
        let mut book = Book::new();
        assert_eq!(
            book.dynamic("=LAMBDA(x,[y],IF(ISOMITTED(y),x*2,x+y))(5)"),
            n(10.0)
        );
        assert_eq!(
            book.dynamic("=LAMBDA(x,[y],IF(ISOMITTED(y),x*2,x+y))(5,3)"),
            n(8.0)
        );
        assert_eq!(
            book.dynamic("=LET(f,LAMBDA(x,[y],IF(ISOMITTED(y),x*2,x+y)),f(5))"),
            n(10.0)
        );
        assert_eq!(
            book.dynamic(
                "=_xlfn.LAMBDA(_xlpm.x,_xlop.y,_xlpm.x+IF(_xlfn.ISOMITTED(_xlpm.y),0,_xlpm.y))(1)"
            ),
            n(1.0)
        );
        assert_eq!(book.dynamic("=LAMBDA(a,b,ISOMITTED(b))(1,)"), b(true));
        assert_eq!(book.dynamic("=LAMBDA(a,ISOMITTED(a))(3)"), b(false));
        assert_eq!(book.dynamic("=ISOMITTED(1)"), b(false));
        // Excel 16.0: too few or too many arguments are #VALUE!.
        assert_eq!(book.dynamic("=LAMBDA(x,y,x)(1)"), e(W::Value));
        assert_eq!(book.dynamic("=LAMBDA(x,x)(1,2)"), e(W::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn names_resolve_as_excel_resolves_them() {
        let mut book = Book::new();
        book.number("A1", 1.0);
        // A built-in function wins over a LET name of its spelling (Excel 16.0: 12, GCD's). Until
        // the catalogue holds GCD the call is refused as unknown, never resolved to the LET name.
        match book.eval_in(
            FormulaForm::Dynamic,
            "=LET(gcd,LAMBDA(a,b,a+b),gcd(48,36))",
            "Z100",
        ) {
            Ok(Ok(value)) => assert_eq!(value, n(12.0)),
            Err(CompileError::NotModelled {
                gap: calc_fml::Gap::UnknownFunction { spelling },
                ..
            }) => assert_eq!(spelling, "gcd"),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            book.dynamic(
                "=LET(zzgcd,LAMBDA(self,a,b,IF(b=0,a,self(self,b,MOD(a,b)))),zzgcd(zzgcd,48,36))"
            ),
            n(12.0)
        );
        // A LET name is not in scope inside its own value: F there is the call of a name no defined
        // name holds, which Excel gives #NAME? (OxFml's row) and which is refused here, since a VBA
        // or add-in function of that name is not ruled out.
        assert!(matches!(
            book.eval_in(
                FormulaForm::Dynamic,
                "=LET(F,LAMBDA(n,IF(n<=0,0,1+F(n-1))),F(5))",
                "Z100"
            ),
            Err(CompileError::NotModelled {
                gap: calc_fml::Gap::UnknownFunction { .. },
                ..
            })
        ));
        assert_eq!(
            book.dynamic("=LET(f,LAMBDA(self,n,IF(n<=0,0,1+self(self,n-1))),f(f,3))"),
            n(3.0)
        );
        // Excel 16.0: calling what is not a LAMBDA.
        assert_eq!(book.dynamic("=(A1)(2)"), e(W::Ref));
        assert_eq!(book.dynamic("=LET(x,1,x(2))"), e(W::Value));
        // A LAMBDA left as the result is the callable, #CALC! in a cell.
        assert_eq!(book.dynamic("=LAMBDA(x,x)").as_error(), Some(W::Calc));
    }
}

/// A VBA function of the registry's name: the registry holds `Identity` under each name.
#[derive(Debug)]
struct Identity;
impl calc_func::UserFunction for Identity {
    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        Ok(arguments.first().cloned().unwrap_or_else(CalcValue::empty))
    }
}

impl Book {
    /// A dynamic-array formula's value at Z100 with `functions` as the workbook's VBA functions.
    fn with_functions(&mut self, formula: &str, functions: &calc_fml::CallableTable) -> CalcValue {
        let anchor = FormulaAnchor::new(self.at("Z100"));
        let plan = calc_fml::compile_with_functions(
            &parse_formula(formula),
            ReferenceNotation::A1,
            anchor,
            &self.catalog,
            &mut PlanCache::new(),
            FormulaForm::Dynamic,
            functions,
        )
        .unwrap();
        let instance = instantiate(&plan, anchor);
        let mut scratch = EvalScratch::new();
        let mut services = FormulaEvaluationContext::new(
            &NumericMode::Fast,
            &mut self.reader,
            None,
            None,
            calc_fml::ReadRequest::DEPENDENCY,
        )
        .with_catalog(&self.catalog)
        .with_functions(functions);
        evaluate(EvalFrame::new(&instance, &mut scratch), &mut services).expect("it evaluates")
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn call_syntax_resolves_builtins_and_workbook_names_before_providers() {
    use calc_fml::{CallableProvider, CallableTable};

    let mut book = Book::new();
    book.name("LocalFn", "=LAMBDA(x,x*3)");
    let mut functions = CallableTable::new();
    for (kind, name) in [
        (CallableProvider::Xll, "SUM"),
        (CallableProvider::Automation, "LocalFn"),
        (CallableProvider::Automation, "Vendor.Component.LocalFn"),
        (CallableProvider::Vba, "Module1.VbaFn"),
        (CallableProvider::JavaScript, "ADDIN.JSFn"),
    ] {
        functions
            .register_provider(kind, None, name, std::rc::Rc::new(Identity), None)
            .unwrap();
    }

    for (formula, expected) in [
        ("=SUM(1,2)", 3.0),
        ("=LocalFn(2)", 6.0),
        ("=vendor.component.localfn(2)", 2.0),
        ("=module1.vbafn(2)", 2.0),
        ("=addin.jsfn(2)", 2.0),
    ] {
        assert_eq!(
            book.with_functions(formula, &functions),
            n(expected),
            "{formula}"
        );
    }
}

/// A reference is an unread argument only where it stands alone in a position whose parameter
/// receives it unread (a VBA Variant): VOLATILITY.md section 1 (X7 `=Cnt(A1)`, the recalculation
/// probe's `=PlainProbe(17,B16)`). A typed position, an expression and a lazy branch's call are
/// told apart per reference; a second use of the same cell is its own ordinary reference.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn unread_reference_arguments_are_lone_references_in_variant_positions() {
    use calc_fml::{CallableProvider, CallableTable};

    #[derive(Debug)]
    struct SecondVariant;
    impl calc_func::UserFunction for SecondVariant {
        fn unread_reference_parameters(&self) -> &[bool] {
            &[false, true]
        }
        fn call(&self, _: &[CalcValue]) -> Result<CalcValue, String> {
            Ok(CalcValue::number(1.0))
        }
    }
    let book = Book::new();
    let mut functions = CallableTable::new();
    functions
        .register_provider(
            CallableProvider::Vba,
            None,
            "Cnt",
            std::rc::Rc::new(SecondVariant),
            None,
        )
        .unwrap();
    functions
        .register_provider(
            CallableProvider::Vba,
            None,
            "Plain",
            std::rc::Rc::new(Identity),
            None,
        )
        .unwrap();
    let bindings = functions.bindings();
    assert!(bindings.any_unread_references());
    for (formula, expected) in [
        ("=Cnt(1,A1)", vec![0]),
        ("=Cnt(A1,B1)", vec![1]),
        ("=Cnt(1,A1&\"\")", vec![]),
        ("=Cnt(1,A1)+A1", vec![0]),
        ("=IF(TRUE,Cnt(1,A1),A2)", vec![0]),
        ("=Plain(A1)", vec![]),
        // An argument list holding an expression is not split into positions: ordinary reach.
        ("=Cnt(A1+1,B1)", vec![]),
    ] {
        let plan = calc_fml::compile_with_functions(
            &parse_formula(formula),
            ReferenceNotation::A1,
            FormulaAnchor::new(book.at("Z100")),
            &book.catalog,
            &mut PlanCache::new(),
            FormulaForm::Dynamic,
            &functions,
        )
        .unwrap();
        assert_eq!(
            plan.unread_reference_arguments(&bindings),
            expected,
            "{formula}"
        );
    }
}

/// A forced user-function call (`_xludf.SUM(2)`) in a loaded file names the user function SUM and
/// never the built-in (Excel reopening local.xlsm: 202 from VBA SUM beside the built-in's 2); with
/// no such registration it is an unknown call; entered, it is #NAME? (Excel, typed
/// `=_xludf.SUM(2)`). VBA_UDF_NAMES_IN_FILES.md sections 1 and 3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn forced_user_function_calls_bind_only_user_functions_and_only_when_loaded() {
    use calc_fml::{CallableProvider, CallableTable};

    let book = Book::new();
    let mut functions = CallableTable::new();
    functions
        .register_provider(
            CallableProvider::Vba,
            None,
            "SUM",
            std::rc::Rc::new(Identity),
            None,
        )
        .unwrap();
    let compile = |formula: &str, loaded: bool| {
        let tree = parse_formula(formula);
        let anchor = FormulaAnchor::new(book.at("Z100"));
        let mut cache = PlanCache::new();
        if loaded {
            calc_fml::compile_loaded_with_functions(
                &tree,
                ReferenceNotation::A1,
                anchor,
                &book.catalog,
                &mut cache,
                FormulaForm::Dynamic,
                &functions,
            )
        } else {
            calc_fml::compile_with_functions(
                &tree,
                ReferenceNotation::A1,
                anchor,
                &book.catalog,
                &mut cache,
                FormulaForm::Dynamic,
                &functions,
            )
        }
    };
    let user_calls = |formula: &str, loaded: bool| -> Vec<String> {
        compile(formula, loaded)
            .unwrap()
            .user_call_sources()
            .map(|(name, _)| name.to_ascii_uppercase())
            .collect()
    };
    assert_eq!(user_calls("=_xludf.SUM(2)", true), ["SUM"]);
    assert_eq!(user_calls("=_XLUDF.sum(2)+SUM(2)", true), ["SUM"]);
    assert!(user_calls("=SUM(2)", true).is_empty());
    assert!(user_calls("=_xludf.SUM(2)", false).is_empty());
    // An unregistered procedure is never the built-in of its name.
    match compile("=_xludf.ACOT(2)", true) {
        Ok(plan) => assert!(plan.user_call_sources().next().is_none()),
        Err(error) => assert!(format!("{error:?}").contains("_xludf.ACOT"), "{error:?}"),
    }
}

/// UI30 (Excel 16.0.20527, measured by COM): a built-in typed bare where a LAMBDA value is taken
/// works (`=MAP({1,2,3},SUM)`); `=SUM` alone is #CALC!; a named LAMBDA passed bare works (6, 30,
/// 60); an unknown name passed bare is #VALUE!; a VBA function passed bare is #VALUE!, and one
/// named SUM shadows bare SUM with #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn bare_function_names_are_function_values() {
    let mut book = Book::new();
    book.name("Tri", "=LAMBDA(x,x*3)");
    assert_eq!(
        book.dynamic("=MAP({1,2,3},SUM)"),
        numbers(&[&[1.0, 2.0, 3.0]])
    );
    assert_eq!(
        book.dynamic("=MAP({1,2,3},sum)"),
        numbers(&[&[1.0, 2.0, 3.0]])
    );
    assert_eq!(
        book.dynamic("=BYROW({1,2;3,4},SUM)"),
        numbers(&[&[3.0], &[7.0]])
    );
    assert_eq!(
        book.dynamic("=BYCOL({1,2;3,4},MAX)"),
        numbers(&[&[3.0, 4.0]])
    );
    assert_eq!(book.dynamic("=REDUCE(0,{1,2,3},SUM)"), n(6.0));
    // The cell holds #CALC! (the value also carries the function it would call).
    assert!(matches!(
        book.dynamic("=SUM").core_ref(),
        calc_func::value::CoreRef::Error(W::Calc)
    ));
    assert_eq!(
        book.dynamic("=MAP({2,10,20},Tri)"),
        numbers(&[&[6.0, 30.0, 60.0]])
    );
    assert_eq!(book.dynamic("=MAP({1,2},Nope)"), e(W::Value));
    let mut functions = calc_fml::CallableTable::new();
    for name in ["MyFunc", "SUM"] {
        functions
            .register(name, std::rc::Rc::new(Identity))
            .unwrap();
    }
    assert_eq!(
        book.with_functions("=MAP({1,2},MyFunc)", &functions),
        e(W::Value)
    );
    assert_eq!(
        book.with_functions("=MAP({1,2},MyFunc())", &functions),
        e(W::Value)
    );
    assert_eq!(
        book.with_functions("=MAP({1,2},Module1.MyFunc)", &functions),
        e(W::Value)
    );
    assert_eq!(
        book.with_functions("=MAP({1,2,3},SUM)", &functions),
        e(W::Value)
    );
    // A VBA function does not change a built-in of another name.
    assert_eq!(
        book.with_functions("=MAP({1,2,3},MAX)", &functions),
        numbers(&[&[1.0, 2.0, 3.0]])
    );
}

/// Excel 20527 rejects logical SUBSTITUTE instances from literals and cells.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn substitute_rejects_logical_instances() {
    let mut book = Book::new();
    book.set("A1", b(true)).set("A2", b(false)).set("A3", t("1"));
    for (instance, expected) in [
        ("TRUE", e(W::Value)),
        ("FALSE", e(W::Value)),
        ("A1", e(W::Value)),
        ("A2", e(W::Value)),
        ("A3", t("Xaaa")),
        ("\"1\"", t("Xaaa")),
        ("1", t("Xaaa")),
        ("1/0", e(W::Div0)),
    ] {
        let formula = format!("=SUBSTITUTE(\"aaaa\",\"a\",\"X\",{instance})");
        assert_eq!(book.dynamic(&formula), expected, "{formula}");
    }
    assert_eq!(book.dynamic("=SUBSTITUTE(NA(),\"a\",\"X\",TRUE)"), e(W::NA));
    assert_eq!(book.dynamic("=SUBSTITUTE(NA(),\"a\",\"X\",1/0)"), e(W::NA));
}

/// Excel 20527 maps field-cell errors to #VALUE! and propagates formed field errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn database_field_reference_errors() {
    let mut book = Book::new();
    book.set("A1", t("Key"))
        .set("B1", t("Value"))
        .number("A2", 1.0)
        .number("B2", 7.0)
        .set("D1", t("Key"))
        .number("D2", 1.0)
        .set("E1", e(W::Div0))
        .number("E2", 2.0)
        .set("E3", e(W::Ref));
    for (name, control) in [("DCOUNT", 1.0), ("DGET", 7.0), ("DSUM", 7.0), ("DAVERAGE", 7.0)] {
        for (field, expected) in [
            ("E1", e(W::Value)),
            ("E3", e(W::Value)),
            ("E2", n(control)),
            ("1/0", e(W::Div0)),
            ("NA()", e(W::NA)),
        ] {
            let formula = format!("={name}(A1:B2,{field},D1:D2)");
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
    }
    for (field, expected) in [
        ("INDEX(E1:E2,1)", e(W::Value)),
        ("IF(TRUE,E1)", e(W::Value)),
        ("@E1", e(W::Value)),
        ("E1:E2", e(W::Value)),
        ("+E1", e(W::Div0)),
        ("+E1:E2", rows(&[&[e(W::Div0)], &[n(7.0)]])),
    ] {
        let formula = format!("=DSUM(A1:B2,{field},D1:D2)");
        assert_eq!(book.dynamic(&formula), expected, "{formula}");
    }
    assert_eq!(book.dynamic("=DSUM(A1:B2,1/0,NA())"), e(W::Div0));
    assert_eq!(book.dynamic("=DSUM(A1:B2,2,NA())"), e(W::NA));
}

/// Excel 20527 lifts over criteria arrays and validates each element as a criteria argument.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn database_criteria_arrays_and_references() {
    let mut book = Book::new();
    book.set("A1", t("Key"))
        .set("B1", t("Value"))
        .number("A2", 1.0)
        .number("B2", 7.0)
        .set("D1", t("Key"))
        .number("D2", 1.0);
    let invalid = rows(&[&[e(W::Value)], &[e(W::Value)]]);
    for (name, valid) in [("DCOUNT", 1.0), ("DGET", 7.0), ("DSUM", 7.0), ("DAVERAGE", 7.0)] {
        for (criteria, expected) in [
            ("{\"Key\";1}", invalid.clone()),
            ("VSTACK(\"Key\",1)", invalid.clone()),
            ("TRANSPOSE({\"Key\",1})", invalid.clone()),
            ("{#N/A;1}", rows(&[&[e(W::NA)], &[e(W::Value)]])),
            ("D1:D2", n(valid)),
            ("IF(TRUE,D1:D2)", n(valid)),
            ("INDEX(D1:D2,0)", n(valid)),
            ("NA()", e(W::NA)),
        ] {
            let formula = format!("={name}(A1:B2,\"Value\",{criteria})");
            assert_eq!(book.dynamic(&formula), expected, "{formula}");
        }
    }
    assert_eq!(
        book.dynamic("=DSUM(A1:B2,1/0,VSTACK(\"Key\",1))"),
        rows(&[&[e(W::Div0)], &[e(W::Div0)]])
    );
}
