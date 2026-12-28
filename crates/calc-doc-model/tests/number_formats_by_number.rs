//! The number formats that a file names by their number alone (dc-3zb90).

/// `Range.NumberFormat` of cells whose file declares no code, as Excel 16.0.20729 reads them.
#[test]
fn a_number_without_a_code_is_the_format_of_excel() {
    for line in include_str!("fixtures/number-formats-by-number.tsv").lines() {
        let (id, code) = line.split_once('\t').expect("a number and a code");
        assert_eq!(calc_doc_model::builtin_number_format(id.parse().unwrap()), Some(code), "{id}");
    }
    assert_eq!(calc_doc_model::builtin_number_format(82), None);
}
