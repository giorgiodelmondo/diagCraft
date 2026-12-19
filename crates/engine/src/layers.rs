//! Page layers: adding, changing and removing them, and putting shapes on them. Each change is
//! one undo step; shapes a hidden or locked layer takes out of reach leave the selection.

use crate::Editor;
use diagcraft_model::layer::{forget_layer, format_layer_members};
use diagcraft_model::{Layer, ShapeId, names};

impl Editor {
    /// The shown page's layers.
    pub fn layers(&self) -> &[Layer] {
        self.page().map_or(&[], |p| p.layers.as_slice())
    }

    /// Adds a layer named `name` (trimmed; nothing when empty or taken) to the shown page; its index.
    pub fn add_layer(&mut self, name: &str) -> Option<usize> {
        let name = name.trim();
        if name.is_empty() || self.layers().iter().any(|l| l.name == name) {
            return None;
        }
        self.edit_page("Add Layer", |p| {
            p.layers.push(Layer::new(name));
            p.layers.len() - 1
        })
    }

    /// Replaces layer `index` of the shown page (its name, visibility, printing, lock).
    pub fn set_layer(&mut self, index: usize, layer: Layer) -> bool {
        if self.layers().get(index).is_none_or(|l| *l == layer) || layer.name.trim().is_empty() {
            return false;
        }
        let done = self.edit_page("Layer Properties", |p| p.layers[index] = layer).is_some();
        self.keep_reachable();
        done
    }

    /// Removes layer `index` of the shown page; its shapes stay, on their other layers.
    pub fn remove_layer(&mut self, index: usize) -> bool {
        if index >= self.layers().len() {
            return false;
        }
        let done = self
            .edit_page("Remove Layer", |p| {
                p.layers.remove(index);
                forget_layer(p, index);
            })
            .is_some();
        self.keep_reachable();
        done
    }

    /// Puts shapes `ids` on layer `layer` only (`None`: on no layer), one undo step.
    pub fn assign_layer(&mut self, ids: &[ShapeId], layer: Option<usize>) -> bool {
        if ids.is_empty() || layer.is_some_and(|i| i >= self.layers().len()) {
            return false;
        }
        let value = layer.and_then(|i| format_layer_members(&[i]));
        let done = self
            .edit_page("Assign to Layer", |p| {
                for id in ids {
                    if let Some(s) = p.shape_mut(*id) {
                        match &value {
                            Some(v) => s.set_value(names::LAYER_MEMBER, v.as_str()),
                            None => {
                                s.remove_cell(names::LAYER_MEMBER);
                            }
                        }
                    }
                }
            })
            .is_some();
        self.keep_reachable();
        done
    }

    /// Drops from the selection the shapes a hidden or locked layer put out of reach.
    fn keep_reachable(&mut self) {
        let Some(page) = self.page() else { return };
        let kept: Vec<ShapeId> = self.selection().into_iter().filter(|id| self.is_selectable(page, *id)).collect();
        if kept.len() != self.selection().len() {
            self.set_selection(&kept);
        }
    }
}
