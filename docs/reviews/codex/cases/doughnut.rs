use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy, SkinIntent};
use std::sync::Arc;

const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Dim c As Chart, s As Series
    Me.Range("A1:C1").Value = Array("Region", "Budget", "Actual")
    Me.Range("A2:C2").Value = Array("East", 47, 22)
    Me.Range("A3:C3").Value = Array("West", 11, 35)
    Set c = Me.ChartObjects.Add(10, 10, 420, 320).Chart
    c.SetSourceData Me.Range("A1:C3"), xlColumns
    c.ChartType = KIND
    For Each s In c.SeriesCollection
        s.HasDataLabels = True
        s.DataLabels.ShowValue = True
        s.DataLabels.ShowLegendKey = True
    Next
    c.SeriesCollection(1).Format.Fill.ForeColor.RGB = RGB(255, 0, 0)
    c.SeriesCollection(2).Format.Fill.ForeColor.RGB = RGB(0, 0, 255)
End Sub
"#;

fn main() {
    let name = "Amounts.xlsm";
    let open = |file| {
        HostSession::open(
            Arc::new(MemorySource::new(file).named(name)),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap()
    };
    let grant = calc_host_vba::ProjectGrant::trust_all(
        "synthetic",
        calc_macro_security::VbaPolicy::Guarded,
    );
    let mut wrong = 0;
    for kind in ["xlColumnClustered", "xlDoughnut"] {
        let mut book = open(
            calc_doc::source_vba_package_for_sheets(
                &["Data"],
                &[calc_doc::SourceModule {
                    name: "Sheet1",
                    kind: calc_doc::SourceModuleKind::Worksheet,
                    source: &CODE.replace("KIND", kind),
                }],
            )
            .unwrap(),
        );
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime)
            .with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant,
            &mut book,
            name,
            1_000_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap()
        .unwrap();
        let outcome = project
            .run_procedure(&mut book, "Sheet1.Build", &[])
            .outcome;
        assert!(
            matches!(outcome, calc_host_vba::Outcome::Success(_)),
            "{outcome:?}"
        );
        let mut saved = Vec::new();
        book.save(&SavePolicy::default(), &mut saved).unwrap();
        for (when, mut session) in [("live", book), ("reopened", open(saved))] {
            assert!(session.dispatch(SkinIntent::Recalculate).accepted());
            let chart = &session.host().charts(session.host().sheets()[0].id()).0[0];
            let svg = calc_chart_render::chart_svg(chart, 600., 360.);
            // Each key immediately precedes its label. Axis ticks can have the same text.
            let keys: Vec<_> = svg
                .split("\"chart-label-key\"")
                .skip(1)
                .map(|part| {
                    part.split_once("</text>")
                        .unwrap()
                        .0
                        .split_once("/>")
                        .unwrap()
                })
                .collect();
            assert_eq!(keys.len(), 4);
            for (value, color) in [
                (47, "FF0000"),
                (11, "FF0000"),
                (22, "0000FF"),
                (35, "0000FF"),
            ] {
                let mark = svg
                    .split('<')
                    .find(|tag| {
                        tag.contains("\"chart-mark\"")
                            && tag.contains(&format!("data-value=\"{value}\""))
                    })
                    .unwrap();
                assert!(mark.contains(&format!("fill=\"#{color}\"")), "{mark}");
                let (key, _) = keys
                    .iter()
                    .find(|(_, label)| label.ends_with(&format!(">{value}")))
                    .unwrap();
                let fill = key
                    .split_once("fill=\"#")
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap();
                println!("{kind} {when}: {value}, mark #{color}, key #{fill}");
                wrong += usize::from(fill != color);
            }
        }
    }
    assert_eq!(wrong, 0, "each key must identify its own amount's series");
}
