//! The Bridge textarea and the active view's optional reference movement.

use crate::KeyInput;
use leptos::prelude::*;
use std::rc::Rc;

type PointKey = Rc<dyn Fn(&KeyInput) -> bool>;

/// The shell mounts the textarea. A worksheet view can attach the reference editor it uses.
#[derive(Clone, Copy)]
pub struct FormulaBar {
    pub field: NodeRef<leptos::html::Textarea>,
    point_key: StoredValue<Option<PointKey>, LocalStorage>,
}

impl Default for FormulaBar {
    fn default() -> Self {
        Self {
            field: NodeRef::new(),
            point_key: StoredValue::new_local(None),
        }
    }
}

impl FormulaBar {
    pub fn set_point_key(self, point: impl Fn(&KeyInput) -> bool + 'static) {
        self.point_key.set_value(Some(Rc::new(point)));
    }

    pub fn clear_point_key(self) {
        self.point_key.try_set_value(None);
    }

    pub(crate) fn point(self, key: &KeyInput) -> bool {
        self.point_key.try_get_value().flatten().is_some_and(|point| point(key))
    }
}
