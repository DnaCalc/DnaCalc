use calc_host::{ChartDesign, ChartPiece, HostSession, MemorySource, PartLook, ShownColor, chart_looks, primary_axis, SkinIntent, value::{CellKey, GridArea}};
use std::sync::Arc;

fn open(bytes: Vec<u8>) -> HostSession {
    let mut book = HostSession::open(Arc::new(MemorySource::new(bytes)), &Default::default(), Default::default()).unwrap();
    assert!(book.dispatch(SkinIntent::Recalculate).accepted());
    book
}

fn make(kind: &str) -> HostSession {
    let mut book = open(calc_host::blank_package());
    let sheet = book.host().sheets()[0].id();
    let at = |r, c| CellKey::new(sheet, r, c).unwrap();
    for (r, row) in ["City,Sales", "Rome,13", "York,32", "Lima,26"].iter().enumerate() {
        for (c, text) in row.split(',').enumerate() {
            assert!(book.dispatch(SkinIntent::EnterCell { at: at(r as u32 + 1, c as u32 + 1), text: text.into() }).accepted());
        }
    }
    let area = |r, c| GridArea::new(at(1, 1), at(r, c)).unwrap();
    let edits = book.prepare_new_chart(area(4, 2), kind, area(24, 10)).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
    book
}

fn change(book: &mut HostSession, design: ChartDesign) {
    let sheet = book.host().sheets()[0].id();
    let name = &book.host().charts(sheet).0[0].name;
    let edits = book.prepare_chart_design(sheet, name, &design).unwrap();
    assert!(book.dispatch(SkinIntent::Edit { edits }).accepted());
}

fn picture(book: &HostSession) -> String {
    let sheet = book.host().sheets()[0].id();
    calc_chart_render::chart_svg(&book.host().charts(sheet).0[0], 520., 340.)
}

const LINE: &str = "CA13DA";
const FILL: &str = "1254EA";

fn painted(book: &mut HostSession, piece: ChartPiece) -> String {
    let original = picture(book);
    let mut looks = vec![PartLook::Line(Some(LINE.into()))];
    if piece == ChartPiece::PlotArea {
        looks.push(PartLook::Fill(Some(FILL.into())));
    }
    change(book, ChartDesign::PartFormat { piece: Some(piece), looks, legend: None });
    let edited = picture(book);
    assert!(book.dispatch(SkinIntent::Undo).accepted());
    assert_eq!(picture(book), original);
    assert!(book.dispatch(SkinIntent::Redo).accepted());
    let mut saved = Vec::new();
    book.save_copy(&Default::default(), &mut saved).unwrap();
    for session in [&*book, &open(saved)] {
        let sheet = session.host().sheets()[0].id();
        let looks = chart_looks(&session.host().model().definitions().charts(sheet)[0], &session.host().charts(sheet).0[0]);
        let (_, look) = looks.into_iter().find(|(part, _)| *part == Some(piece)).unwrap();
        assert_eq!(look.line, ShownColor::Solid(LINE.into()));
        if piece == ChartPiece::PlotArea {
            assert_eq!(look.fill, Some(ShownColor::Solid(FILL.into())));
        }
        assert_eq!(picture(session), edited);
    }
    edited
}

#[test]
fn plot_area() {
    let mut missing = 0;
    for kind in ["column", "pie", "doughnut"] {
        let mut book = make(kind);
        let before = picture(&book);
        let svg = painted(&mut book, ChartPiece::PlotArea);
        let (line, fill) = (svg.contains(LINE), svg.contains(FILL));
        println!("{kind}: outline={line} fill={fill} unchanged={}", before == svg);
        missing += usize::from(!line || !fill);
    }
    assert_eq!(missing, 0, "the plot must show its fill and outline");
}

#[test]
fn gridlines() {
    let mut missing = 0;
    for kind in ["column", "bar"] {
        for (category, minor) in [(true, false), (false, true), (true, true)] {
            let mut book = make(kind);
            let vertical = category == (kind == "bar");
            let before = picture(&book);
            change(&mut book, ChartDesign::Gridlines { vertical, minor, shown: true });
            let sheet = book.host().sheets()[0].id();
            let chart = &book.host().model().definitions().charts(sheet)[0];
            let axis = primary_axis(chart, vertical).unwrap().id;
            let svg = painted(&mut book, ChartPiece::Gridlines { axis, minor });
            let marks = svg.split('<').filter(|s| s.contains("chart-gridline") && s.contains(LINE)).count();
            println!("{kind} category={category} minor={minor}: {marks} colored lines, unchanged={}", before == svg);
            missing += usize::from(marks == 0);
        }
    }
    assert_eq!(missing, 0, "every enabled set must draw lines");
}

#[test]
fn label_position() {
    use calc_host_vba::{ModuleSource, ModuleTarget, Outcome, Placement, ProcedureResult};
    let code = r#"
Public Function Build() As String
    Dim w As Worksheet, c As Chart, s As Series
    Set w = Worksheets(1)
    w.Range("A1:B1").Value2 = Array("Month", "Share")
    w.Range("A2:B2").Value2 = Array("Jan", 0.25)
    w.Range("A3:B3").Value2 = Array("Feb", 0.75)
    Set c = w.ChartObjects.Add(100, 50, 450, 225).Chart
    c.SetSourceData w.Range("A1:B3"), xlColumns
    c.ChartType = xlColumnClustered
    Set s = c.SeriesCollection(1)
    s.HasDataLabels = True
    s.DataLabels.NumberFormat = "0%"
    ACTION
    Build = s.Points(1).DataLabel.NumberFormat & ":" & s.Points(1).DataLabel.NumberFormatLinked
End Function
"#;
    let mut wrong = 0;
    for action in [
        "",
        "s.Points(1).DataLabel.Position = xlLabelPositionCenter",
        "s.Points(1).DataLabel.Position = xlLabelPositionCenter: s.Points(1).DataLabel.NumberFormat = \"0%\"",
    ] {
        let mut book = open(calc_host::blank_package());
        let runtime = calc_host::automation::HostRuntime::new();
        let project = calc_host_vba::prepare(
            &Placement::new_book_in(&runtime), book.host(), "Share.xlsx",
            &[ModuleSource { name: "Report".into(), source: code.replace("ACTION", action), target: ModuleTarget::Standard }],
            100_000, Some(calc_vba::Backend::Interpreter),
        ).unwrap();
        project.clone().install(&mut book);
        let result = project.run_procedure(&mut book, "Report.Build", &[]);
        assert!(matches!(&result.outcome, Outcome::Success(ProcedureResult::Text(s)) if s == "0%:False"), "{:?}", result.outcome);
        let mut saved = Vec::new();
        book.save_copy(&Default::default(), &mut saved).unwrap();
        for (stage, session) in [("live", book), ("reopened", open(saved))] {
            let svg = picture(&session);
            let labels: Vec<_> = svg.split('<').filter(|tag| tag.starts_with("text ") && tag.contains("\"chart-value-label\""))
                .map(|tag| tag.split_once('>').unwrap().1).collect();
            println!("{action:?} {stage}: {labels:?}");
            wrong += usize::from(labels != ["25%", "75%"]);
        }
    }
    assert_eq!(wrong, 0, "centering a label must keep the series' percentage format");
}
