// Compiled inside calc-xll-page's tests module by page-value.sh.
#[test]
fn page_value() {
    use calc_host::{HostSession, MemorySource, ProjectedValue, ProjectionRequest, SkinIntent, blank_package, project};
    use std::sync::Arc;

    let addin = StandIn::new(&[("Echo", "BB")]);
    let (xll, own) = open(&addin);
    assert_eq!(xll.names(), ["ECHO"]);
    assert!(xll.notes().is_empty());
    let mut functions = CallableTable::new();
    calc_skin_host::join_functions(&mut functions, &own).unwrap();
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(blank_package())),
        &Default::default(),
        Default::default(),
    )
    .unwrap();
    book.set_user_functions(functions);
    let sheet = book.host().sheets()[0].id();
    let mut results = Vec::new();
    for (row, formula) in (1..).zip([
        "=ECHO(47)",
        "=LET(g,LAMBDA(x,ECHO(x)),g(47))",
        "=LET(g,ECHO,g(47))",
        "=LAMBDA(f,f(47))(ECHO)",
        "=IFERROR(LET(g,ECHO,g(47)),0)",
    ]) {
        let at = CellKey::new(sheet, row, 1).unwrap();
        addin.given.borrow_mut().clear();
        let reply = book.dispatch(SkinIntent::EnterCell { at, text: formula.into() });
        assert!(reply.accepted(), "{:?}", reply.error);
        while book.has_pending_calculation() {
            book.advance_calculation();
        }
        let page = project(book.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
        let ProjectedValue::Calculated { value, .. } = page.cells()[0].value() else {
            panic!("{formula} has no current calculation");
        };
        println!("{formula}: {:?}, argument bytes: {}", value.core_ref(), addin.given.borrow().len());
        results.push(value.as_number().map(f64::to_bits));
    }
    assert_eq!(results, [Some(47.0_f64.to_bits()); 5]);
}
