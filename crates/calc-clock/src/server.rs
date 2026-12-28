//! The clock as Excel drives an RTD server: numbered topics, and one round trip for each tick.
use crate::{Controls, Ticker};
use std::{collections::BTreeMap, time::Duration};

/// Excel connects the topic of the new arguments and lets go of the one before it, within one calculation. A model
/// without a topic keeps its tick this long, and two topics of one model may stand beside each other this long.
const HANDOVER: Duration = Duration::from_secs(1);

#[derive(Debug)]
struct Model {
    ticker: Ticker,
    /// The topic with the newest arguments.
    topic: Option<i32>,
    /// Excel has yet to take the last tick.
    waiting: bool,
    /// How long the model has been without a topic.
    alone: Duration,
}

#[derive(Debug)]
struct Topic {
    model: String,
    /// How long a newer topic has had the model.
    replaced: Duration,
    /// Excel was told that this topic is served no more, or is about to be.
    ended: bool,
}

/// The value of one topic for Excel's `RefreshData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Tick(u64),
    /// Another formula has this model now, with other arguments: `#N/A`.
    Replaced,
}

/// All models that one Excel shows.
#[derive(Debug, Default)]
pub struct Server {
    models: BTreeMap<String, Model>,
    topics: BTreeMap<i32, Topic>,
    ended: Vec<i32>,
}

impl Server {
    /// `ConnectData`: the tick to show at once, or `None` for arguments that say nothing.
    pub fn connect(&mut self, topic: i32, strings: &[String]) -> Option<u64> {
        let (name, controls) = Controls::read(strings)?;
        let model = match self.models.get_mut(name) {
            Some(model) => {
                model.ticker.change(controls);
                model
            }
            None => self.models.entry(name.to_owned()).or_insert(Model {
                ticker: Ticker::new(controls), topic: None, waiting: false, alone: Duration::ZERO,
            }),
        };
        // The answer of this call carries the tick.
        (model.topic, model.waiting, model.alone) = (Some(topic), false, Duration::ZERO);
        self.topics.insert(topic, Topic { model: name.to_owned(), replaced: Duration::ZERO, ended: false });
        Some(model.ticker.tick())
    }

    /// `DisconnectData`.
    pub fn disconnect(&mut self, topic: i32) {
        self.ended.retain(|&ended| ended != topic);
        if let Some(gone) = self.topics.remove(&topic)
            && let Some(model) = self.models.get_mut(&gone.model)
            && model.topic == Some(topic)
        {
            (model.topic, model.waiting) = (None, false);
        }
    }

    /// `elapsed` more time has gone by. `true` when Excel has to be told that there is something to fetch.
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let mut news = false;
        self.models.retain(|_, model| {
            if model.topic.is_none() {
                model.alone = model.alone.saturating_add(elapsed);
                return model.alone < HANDOVER;
            }
            if model.ticker.advance(elapsed, !model.waiting) {
                model.waiting = true;
                news = true;
            }
            true
        });
        for (&id, topic) in &mut self.topics {
            if !topic.ended && self.models.get(&topic.model).is_none_or(|model| model.topic != Some(id)) {
                topic.replaced = topic.replaced.saturating_add(elapsed);
                if topic.replaced >= HANDOVER {
                    topic.ended = true;
                    self.ended.push(id);
                    news = true;
                }
            }
        }
        news
    }

    /// `RefreshData`: what Excel has not been given yet. From now on the clocks may move on.
    pub fn refresh(&mut self) -> Vec<(i32, Update)> {
        let ticks = self.models.values_mut().filter_map(|model| {
            let news = std::mem::take(&mut model.waiting);
            news.then_some((model.topic?, Update::Tick(model.ticker.tick())))
        });
        ticks.chain(self.ended.drain(..).map(|topic| (topic, Update::Replaced))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strings;

    const TENTH: Duration = Duration::from_millis(100);

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_slow_excel_gets_every_tick() {
        let mut server = Server::default();
        assert_eq!(server.connect(1, &strings(&["m", "tick", "10", "TRUE"])), Some(0));
        let mut seen = Vec::new();
        // Excel fetches every two seconds, as it does unless it is told otherwise.
        for round in 1..=60 {
            server.advance(TENTH);
            if round % 20 == 0 {
                seen.extend(server.refresh());
            }
        }
        assert_eq!(seen, [(1, Update::Tick(1)), (1, Update::Tick(2)), (1, Update::Tick(3))]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_model_keeps_its_tick_when_its_arguments_change_in_either_order() {
        for new_first in [true, false] {
            let mut server = Server::default();
            server.connect(1, &strings(&["m", "tick", "10", "FALSE", "0"]));
            for step in 1..=3u8 {
                let (old, new) = (i32::from(step), i32::from(step) + 1);
                let arguments = strings(&["m", "tick", "10", "FALSE", &step.to_string()]);
                if !new_first {
                    server.disconnect(old);
                }
                assert_eq!(server.connect(new, &arguments), Some(u64::from(step)));
                if new_first {
                    server.disconnect(old);
                }
            }
            assert!(!server.advance(TENTH * 20) && server.refresh().is_empty());
            // A workbook that is closed and opened again starts anew.
            server.disconnect(4);
            server.advance(TENTH * 20);
            assert_eq!(server.connect(5, &strings(&["m", "tick"])), Some(0));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_second_formula_that_takes_the_model_leaves_an_error_in_the_first() {
        let mut server = Server::default();
        server.connect(1, &strings(&["m", "tick", "1", "FALSE"]));
        server.connect(2, &strings(&["m", "tick", "2", "FALSE"]));
        assert!(!server.advance(TENTH));
        assert!(server.advance(TENTH * 10));
        assert_eq!(server.refresh(), [(1, Update::Replaced)]);
        assert!(!server.advance(TENTH * 10));
        assert_eq!(server.connect(3, &strings(&["", "tick"])), None);
    }
}
