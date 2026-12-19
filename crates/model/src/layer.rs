//! Page layers: named sets of shapes that can be hidden, locked or left out of prints together.
//!
//! A page keeps its layers in order; a shape names the layers it belongs to by their indexes in
//! its `LayerMember` cell (`"0;2"`), as the VSDX format does. A shape on no layer is always shown,
//! printed and selectable. A shape on several layers is shown while any of them is visible, prints
//! while any visible one prints, and is locked when any of them is locked.

use crate::{Page, Shape, names};

/// A page layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    /// The layer's shapes are drawn.
    pub visible: bool,
    /// The layer's shapes print (and export).
    pub print: bool,
    /// The layer's shapes cannot be selected.
    pub lock: bool,
}

impl Layer {
    /// A visible, printing, unlocked layer.
    pub fn new(name: impl Into<String>) -> Self {
        Layer { name: name.into(), visible: true, print: true, lock: false }
    }
}

/// The indexes of the layers `s` belongs to (`LayerMember`), in the cell's order.
pub fn layer_members(s: &Shape) -> Vec<usize> {
    let raw = s.text_value(names::LAYER_MEMBER);
    raw.split([';', ',']).filter_map(|p| p.trim().parse().ok()).collect()
}

/// The `LayerMember` value for `layers` (`None` for none).
pub fn format_layer_members(layers: &[usize]) -> Option<String> {
    (!layers.is_empty()).then(|| layers.iter().map(usize::to_string).collect::<Vec<_>>().join(";"))
}

/// The page's layers `s` belongs to (indexes past the page's layers are ignored).
fn layers_of<'a>(page: &'a Page, s: &Shape) -> Vec<&'a Layer> {
    layer_members(s).into_iter().filter_map(|i| page.layers.get(i)).collect()
}

/// Whether `s` is drawn: on no layer, or on a visible one.
pub fn layer_visible(page: &Page, s: &Shape) -> bool {
    let layers = layers_of(page, s);
    layers.is_empty() || layers.iter().any(|l| l.visible)
}

/// Whether `s` prints: on no layer, or on a visible layer that prints.
pub fn layer_prints(page: &Page, s: &Shape) -> bool {
    let layers = layers_of(page, s);
    layers.is_empty() || layers.iter().any(|l| l.visible && l.print)
}

/// Whether `s` is on a locked layer (it cannot be selected).
pub fn layer_locked(page: &Page, s: &Shape) -> bool {
    layers_of(page, s).iter().any(|l| l.lock)
}

/// After layer `removed` of `page` is deleted: drops it from every shape's membership and moves
/// the later layers' indexes down by one.
pub fn forget_layer(page: &mut Page, removed: usize) {
    for s in &mut page.shapes {
        let members = layer_members(s);
        if members.is_empty() {
            continue;
        }
        let kept: Vec<usize> =
            members.into_iter().filter(|i| *i != removed).map(|i| if i > removed { i - 1 } else { i }).collect();
        match format_layer_members(&kept) {
            Some(v) => s.set_value(names::LAYER_MEMBER, v),
            None => {
                s.remove_cell(names::LAYER_MEMBER);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShapeKind;

    fn page_with(layers: &[(bool, bool, bool)]) -> Page {
        let mut page = Page::new("p");
        for (i, (visible, print, lock)) in layers.iter().enumerate() {
            page.layers.push(Layer { name: format!("L{i}"), visible: *visible, print: *print, lock: *lock });
        }
        page
    }

    fn on(layers: &str) -> Shape {
        let mut s = Shape::new(ShapeKind::Rectangle);
        if !layers.is_empty() {
            s.set_value(names::LAYER_MEMBER, layers);
        }
        s
    }

    #[test]
    fn a_shape_is_shown_while_any_of_its_layers_is() {
        let page = page_with(&[(false, true, false), (true, false, true)]);
        assert!(layer_visible(&page, &on("")));
        assert!(!layer_visible(&page, &on("0")));
        assert!(layer_visible(&page, &on("0;1")));
        assert!(layer_prints(&page, &on("")));
        assert!(!layer_prints(&page, &on("0;1")));
        assert!(layer_locked(&page, &on("0;1")));
        assert!(!layer_locked(&page, &on("0")));
        // an index past the page's layers counts for nothing
        assert!(layer_visible(&page, &on("7")));
    }

    #[test]
    fn deleting_a_layer_renumbers_the_members() {
        let mut page = page_with(&[(true, true, false); 3]);
        page.shapes = vec![on("0;2"), on("1"), on("")];
        forget_layer(&mut page, 1);
        assert_eq!(layer_members(&page.shapes[0]), vec![0, 1]);
        assert!(!page.shapes[1].has_cell(names::LAYER_MEMBER));
        assert!(layer_members(&page.shapes[2]).is_empty());
    }
}
