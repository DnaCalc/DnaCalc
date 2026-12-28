//! Two inputs at once: a map for each result, with lines of equal height like those on a map of mountains. One input
//! goes across and the other up, so the way they work together is seen, which no curve of one input can show.

use crate::model::{self, FIELD, Input, Shown};
use crate::picture::percent;
use crate::reading::{Called, Drawn};
use crate::state::State;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

/// The steps between the values of the map.
const CELLS: usize = FIELD - 1;

#[derive(Clone, PartialEq)]
struct Drawing {
    across: Input,
    up: Input,
    heights: Vec<Vec<Shown>>,
    /// Where the colours change: the target, or what the worksheet shows.
    middle: Option<f64>,
    target: Option<f64>,
    at: (Option<f64>, Option<f64>),
}

pub(crate) fn page(state: State, drawn: Memo<Option<Drawn>>, results: Memo<Vec<Called>>) -> impl IntoView {
    let pair = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let field = drawn.field.as_ref()?;
        Some((drawn.about.inputs[field.across].clone(), drawn.about.inputs[field.up].clone()))
    }));
    // From where to where an input goes, as its curve says it.
    let ends = move |at| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let curve = drawn.curves.get(drawn.about.inputs.iter().position(|input| input.at == at)?)?.first()?;
        Some(format!("{} to {}", curve.0.first()?.1.text, curve.0.last()?.1.text))
    });
    let one = Memo::new(move |_| state.pair.with(|pair| pair.len() == 1));
    view! {
        {move || one.get().then(|| view! { <p class="dna-whatif-part" role="status">"Choose Pair at a second input to see the two together."</p> })}
        {move || pair.get().map(|(across, up)| view! {
            <h3 class="dna-whatif-part">
                "Two inputs together"
                <small>{format!("{} goes across, {} goes up. The lines join places with the same result.", across.label, up.label)}</small>
            </h3>
            <div class="dna-whatif-pairing">
                <span>"↑ "{up.label.clone()}" "<small>{move || ends(up.at)}</small></span>
                <span>"→ "{across.label.clone()}" "<small>{move || ends(across.at)}</small></span>
                <small>{move || drawn.with(|drawn| drawn.as_ref().is_some_and(|drawn| drawn.about.targets.iter().any(Option::is_some))).then_some("The thick line is the target.")}</small>
                <small>"Yellow is less than the target, or than now where there is none."</small>
                <small>"Drag on the map to try both."</small>
                <button type="button" data-what-if="unpair" on:click=move |_| state.pair.update(Vec::clear)>"Close"</button>
            </div>
            {(0..results.with(Vec::len)).map(|at| map(state, drawn, at)).collect_view()}
        })}
    }
}

fn map(state: State, drawn: Memo<Option<Drawn>>, at: usize) -> impl IntoView {
    let drawing = Memo::new(move |_| drawn.with(|drawn| {
        let drawn = drawn.as_ref()?;
        let field = drawn.field.as_ref()?;
        let target = *drawn.about.targets.get(at)?;
        Some(Drawing {
            across: drawn.about.inputs[field.across].clone(),
            up: drawn.about.inputs[field.up].clone(),
            heights: field.heights.get(at)?.clone(),
            middle: target.or(drawn.now.results.get(at)?.number),
            target,
            at: (drawn.at[field.across].number, drawn.at[field.up].number),
        })
    }));
    let point = move |event: &web_sys::PointerEvent| {
        let Some(panel) = event.current_target().and_then(|panel| panel.dyn_into::<web_sys::Element>().ok()) else { return };
        let room = panel.get_bounding_client_rect();
        let part = |at: f64, from: f64, length: f64| ((at - from) / length).clamp(0.0, 1.0);
        let (x, y) = (part(f64::from(event.client_x()), room.left(), room.width()), 1.0 - part(f64::from(event.client_y()), room.top(), room.height()));
        if let Some((across, up)) = drawing.with_untracked(|drawing| drawing.as_ref().map(|own| (own.across.clone(), own.up.clone()))) {
            state.try_value(across.at, model::pointed(&across, across.low + (across.high - across.low) * x));
            state.try_value(up.at, model::pointed(&up, up.low + (up.high - up.low) * y));
        }
    };
    view! {
        <div class="dna-whatif-field" data-what-if="field"
            on:pointerdown=move |event| {
                if event.button() != 0 { return; }
                if let Some(panel) = event.current_target().and_then(|panel| panel.dyn_into::<web_sys::Element>().ok()) {
                    let _ = panel.set_pointer_capture(event.pointer_id());
                }
                state.dragging.set(true);
                point(&event);
            }
            on:pointermove=move |event| if state.dragging.get_untracked() && event.buttons() & 1 == 1 { point(&event) }
            on:pointerup=move |_| state.dragging.set(false)
            on:pointercancel=move |_| state.dragging.set(false)>
            {move || drawing.get().map(picture)}
        </div>
    }
}

fn picture(drawing: Drawing) -> impl IntoView {
    let numbers: Vec<Vec<Option<f64>>> = drawing.heights.iter().map(|row| row.iter().map(|shown| shown.number).collect()).collect();
    let all = || numbers.iter().flatten().flatten().copied();
    let middle = drawing.middle.unwrap_or_else(|| all().sum::<f64>() / all().count().max(1) as f64);
    let far = all().map(|height| (height - middle).abs()).fold(0.0, f64::max);
    let cells = (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| (row, column))).filter_map(|(row, column)| {
        let corners = [numbers[row][column]?, numbers[row][column + 1]?, numbers[row + 1][column]?, numbers[row + 1][column + 1]?];
        let height = corners.iter().sum::<f64>() / 4.0 - middle;
        let depth = if far > 0.0 { height.abs() / far * 0.8 } else { 0.0 };
        Some(view! {
            <rect class=if height < 0.0 { "below" } else { "above" } fill-opacity=format!("{depth:.3}")
                x=column.to_string() y=(CELLS - 1 - row).to_string() width="1" height="1" shape-rendering="crispEdges"></rect>
        })
    }).collect_view();
    let lines = |level: f64| model::contour(&numbers, level).into_iter()
        .map(|(from, to)| format!("M{:.2} {:.2}L{:.2} {:.2}", from.0, CELLS as f64 - from.1, to.0, CELLS as f64 - to.1)).collect::<String>();
    // The heights are those of values that were tried, so that each has the text of its cell. They lie on the way
    // from the lowest corner to the highest.
    let (low, high) = all().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| (low.min(own), high.max(own)));
    let levels: Vec<(&Shown, usize, usize)> = (1..=4).filter_map(|step| {
        let wanted = low + (high - low) * f64::from(step) / 5.0;
        let near = |shown: &Shown| shown.number.map_or(f64::INFINITY, |number| (number - wanted).abs());
        // Texts stand inside the map, each in a row of its own.
        let row = 2 + 3 * step as usize;
        let inner = 2..CELLS - 3;
        let column = inner.min_by(|a, b| near(&drawing.heights[row][*a]).total_cmp(&near(&drawing.heights[row][*b])))?;
        let shown = &drawing.heights[row][column];
        (shown.number.is_some() && near(shown) <= (high - low) / 10.0).then_some((shown, row, column))
    }).collect();
    let paths = levels.iter().filter_map(|(shown, _, _)| shown.number).map(|level| view! { <path class="height" d=lines(level)></path> }).collect_view();
    let texts = levels.iter().map(|(shown, row, column)| view! {
        <span class="dna-whatif-height" style:left=percent(*column as f64 / CELLS as f64 * 100.0) style:top=percent(100.0 - *row as f64 / CELLS as f64 * 100.0)>{shown.text.clone()}</span>
    }).collect_view();
    let place = |input: &Input, value: Option<f64>| value.map(|value| (value - input.low) / (input.high - input.low) * 100.0).filter(|place| (0.0..=100.0).contains(place));
    let (x, y) = (place(&drawing.across, drawing.at.0), place(&drawing.up, drawing.at.1).map(|y| 100.0 - y));
    let size = CELLS.to_string();
    view! {
        <svg viewBox=format!("0 0 {size} {size}") preserveAspectRatio="none" role="img" aria-label=format!("{} across, {} up", drawing.across.label, drawing.up.label)>
            {cells}
            {paths}
            {drawing.target.map(|target| view! { <path class="target" d=lines(target)></path> })}
        </svg>
        {texts}
        {x.map(|x| view! { <i class="dna-whatif-cross across" style:left=percent(x)></i> })}
        {y.map(|y| view! { <i class="dna-whatif-cross up" style:top=percent(y)></i> })}
        {x.zip(y).map(|(x, y)| view! { <b class="dna-whatif-mark" style:left=percent(x) style:top=percent(y)></b> })}
    }
}
