//! The first bundled extension. It turns bound expression structure into a read-only table.
//! Build the guest with `--no-default-features` and link it with `--max-memory=33554432`.

#[cfg(target_arch = "wasm32")]
mod guest {
    use dna_ext_sdk::{Bindings, Output, RenderRow, RenderTree, SlotValue};
    use std::cell::RefCell;

    thread_local! {
        static INPUT: RefCell<Box<[u8]>> = RefCell::default();
        static OUTPUT: RefCell<Vec<u8>> = RefCell::default();
    }

    #[unsafe(no_mangle)]
    extern "C" fn dna_alloc(length: u32) -> u32 {
        INPUT.with_borrow_mut(|input| {
            *input = vec![0; length as usize].into_boxed_slice();
            input.as_mut_ptr() as u32
        })
    }

    #[unsafe(no_mangle)]
    extern "C" fn dna_render(address: u32, length: u32) -> u32 {
        let tree = INPUT
            .with_borrow(|input| {
                (address == input.as_ptr() as u32 && length as usize == input.len())
                    .then(|| render(input))
                    .flatten()
            })
            .unwrap_or_else(|| RenderTree::Text("Expression structure is unavailable.".into()));
        OUTPUT.with_borrow_mut(|output| {
            *output = serde_json::to_vec(&Output {
                tree,
                intents: Vec::new(),
            })
            .expect("extension output serializes");
            output.as_ptr() as u32
        })
    }

    #[unsafe(no_mangle)]
    extern "C" fn dna_output_len() -> u32 {
        OUTPUT.with_borrow(|output| output.len() as u32)
    }

    fn render(input: &[u8]) -> Option<RenderTree> {
        let mut input: Bindings = serde_json::from_slice(input).ok()?;
        let SlotValue::Expression(mut trace) = input.slots.remove("expression")?.value else {
            return None;
        };
        trace
            .steps
            .sort_by_key(|step| (step.start, std::cmp::Reverse(step.len)));
        let rows = trace
            .steps
            .into_iter()
            .map(|step| RenderRow {
                depth: step.depth.min(12) as u8,
                cells: vec![step.text, step.value],
            })
            .collect();
        Some(RenderTree::Stack(vec![
            RenderTree::Table {
                headers: vec!["Expression".into(), "Value".into()],
                rows,
            },
            RenderTree::Text(trace.note),
        ]))
    }
}

fn main() {}
