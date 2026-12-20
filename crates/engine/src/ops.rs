//! The Edit, Arrange, Insert and Page commands on the editor's selection and page: each is one undo
//! step, and the selection follows the result. Ported from lDiagrams ui/EditActions.cpp and
//! ui/Canvas.cpp (placeShape).

use crate::edit::{self, Align, Axis, ZOrder};
use crate::{Editor, pages};
use diagcraft_model::data::{DataGraphics, DataLink};
use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::protection::{Lock, is_locked};
use diagcraft_model::{CellValue, Shape, ShapeId, ShapeKind, names};

/// The offset of repeated pastes and duplicates, mm.
pub const PASTE_STEP: f64 = 5.0;

/// The size a click with a shape tool gives.
pub fn default_shape_size(kind: ShapeKind) -> Size {
    match kind {
        ShapeKind::Text => Size::new(30.0, 10.0),
        ShapeKind::Ellipse => Size::new(24.0, 24.0),
        _ => Size::new(30.0, 20.0),
    }
}

impl Editor {
    /// `p` on the grid when snapping is on ([`Editor::grid`]), else `p`.
    pub fn snap_point(&self, p: Point) -> Point {
        match self.grid {
            Some(step) if step > 0.0 => Point::new((p.x / step).round() * step, (p.y / step).round() * step),
            _ => p,
        }
    }

    /// Adds `shapes` on top of the shown page as one step labelled `label` and selects the top-level
    /// ones. Inside an entered group they join it.
    pub fn add_shapes(&mut self, label: &str, mut shapes: Vec<Shape>) -> Vec<ShapeId> {
        if shapes.is_empty() {
            return Vec::new();
        }
        let entered = self.entered_group;
        if let Some(g) = entered {
            let ids: Vec<ShapeId> = shapes.iter().map(|s| s.id).collect();
            for s in shapes.iter_mut().filter(|s| s.parent_group_id().is_none_or(|p| !ids.contains(&p))) {
                s.set_value(diagcraft_model::names::GROUP_ID, g.to_string());
            }
        }
        let ids = self
            .edit_page(label, |p| {
                let top = edit::insert_shapes(p, shapes);
                edit::fit_parent_groups(p, &top);
                top
            })
            .unwrap_or_default();
        self.selection = ids.clone();
        ids
    }

    /// A shape tool's click: a shape of the default size centred on `center` (snapped to the grid).
    /// Text shapes say "Text".
    pub fn place_shape(&mut self, kind: ShapeKind, center: Point) -> Option<ShapeId> {
        let mut s = Shape::create(kind, self.snap_point(center), default_shape_size(kind));
        if kind == ShapeKind::Text {
            s.text = "Text".to_owned();
        }
        self.add_shapes(&format!("Add {}", kind.name()), vec![s]).first().copied()
    }

    /// Text pasted from another application: a text shape centred on `center` (snapped to the grid),
    /// sized to the text, selected. Line ends become `\n`; trailing blank lines and over-long texts
    /// are cut. `None` for blank text.
    pub fn paste_text(&mut self, text: &str, center: Point) -> Option<ShapeId> {
        /// The most characters a pasted text keeps.
        const MOST: usize = 100_000;
        let text: String = text.replace("\r\n", "\n").replace('\r', "\n").chars().take(MOST).collect();
        let text = text.trim_end();
        if text.trim().is_empty() {
            return None;
        }
        let mut s = Shape::create(ShapeKind::Text, self.snap_point(center), default_shape_size(ShapeKind::Text));
        let em = s.char_size() * diagcraft_model::text::PT_TO_MM;
        let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
        let lines = text.lines().count().max(1) as f64;
        // about half an em a character, the line height 1.2 em, and a margin
        let size = Size::new((longest * em * 0.55 + 4.0).clamp(10.0, 200.0), lines * em * 1.2 + 2.0);
        s.set_size(size);
        s.text = text.to_owned();
        self.add_shapes("Paste Text", vec![s]).first().copied()
    }

    /// A shape tool's drag: a shape filling `rect` (corners snapped to the grid); a rectangle
    /// smaller than 1 mm on a side is a click at its centre.
    pub fn draw_shape(&mut self, kind: ShapeKind, rect: Rect) -> Option<ShapeId> {
        let r = Rect::from_points(self.snap_point(rect.origin()), self.snap_point(Point::new(rect.x1, rect.y1)));
        if r.width() < 1.0 || r.height() < 1.0 {
            return self.place_shape(kind, rect.center());
        }
        let mut s = Shape::create(kind, r.center(), r.size());
        if kind == ShapeKind::Text {
            s.text = "Text".to_owned();
        }
        self.add_shapes(&format!("Add {}", kind.name()), vec![s]).first().copied()
    }

    /// Sets a shape's text as one step "Edit Text"; no step when it is unchanged or the shape's
    /// text is locked.
    pub fn set_text(&mut self, id: ShapeId, text: &str) -> bool {
        let unchanged = self.page().and_then(|p| p.shape(id)).is_none_or(|s| s.text == text);
        if unchanged || !self.can_edit_text(id) {
            return false;
        }
        self.edit_page("Edit Text", |p| {
            if let Some(s) = p.shape_mut(id) {
                edit_symbol_label(s, text);
                diagcraft_model::runs::set_text_keeping_runs(s, text);
            }
        });
        true
    }

    /// Turns style `bit` (bold 1, italic 2, underline 4) on or off for characters `start..end`
    /// of shape `id`'s text: off when all of them have it. Not when the shape's format is locked.
    pub fn toggle_text_style(&mut self, id: ShapeId, start: usize, end: usize, bit: u8) {
        if start >= end || self.page().is_none_or(|p| is_locked(p, id, Lock::Format)) {
            return;
        }
        self.edit_page("Character Format", |p| {
            if let Some(s) = p.shape_mut(id) {
                diagcraft_model::runs::toggle_style(s, start, end, bit);
            }
        });
    }

    // --- clipboard ---------------------------------------------------------------------------

    /// Detached copies of the selection for the clipboard (connectors between selected shapes come
    /// along). Resets the paste offset for `signature` (the serialized payload): the first paste lands
    /// 5 mm away, a cut's first paste in place. A cut takes the shapes that may be deleted only.
    pub fn copy_selection(&mut self, cut: bool, signature: impl FnOnce(&[Shape]) -> String) -> Vec<Shape> {
        let Some(page) = self.page() else { return Vec::new() };
        let ids = if cut { edit::deletable(page, &self.selection()) } else { self.selection() };
        if ids.is_empty() {
            return Vec::new();
        }
        let shapes = edit::copy_shapes(page, &ids);
        self.paste = (signature(&shapes), if cut { -1 } else { 0 });
        if cut {
            self.selection = ids;
            self.delete_selection();
        }
        shapes
    }

    /// Pastes clipboard shapes: at `at` (centred, whole mm) or, repeated, 5 mm further each time.
    pub fn paste(&mut self, shapes: Vec<Shape>, signature: &str, at: Option<Point>) -> Vec<ShapeId> {
        let mut shapes = edit::with_new_ids(shapes, None);
        let Some(bounds) = edit::detached_bounds(&shapes) else { return Vec::new() };
        let delta = match at {
            Some(c) => {
                self.paste = (signature.to_owned(), 0);
                Vec2::new((c.x - bounds.center().x).round(), (c.y - bounds.center().y).round())
            }
            None => {
                if self.paste.0 != signature {
                    self.paste = (signature.to_owned(), 0);
                }
                self.paste.1 += 1;
                Vec2::new(PASTE_STEP, PASTE_STEP) * f64::from(self.paste.1.max(0))
            }
        };
        edit::offset_shapes(&mut shapes, delta);
        self.entered_group = None;
        self.add_shapes("Paste", shapes)
    }

    /// Duplicate (Ctrl+D): copies 5 mm away; inside an entered group they stay members of it.
    pub fn duplicate_selection(&mut self) -> Vec<ShapeId> {
        let ids = self.selection();
        if ids.is_empty() {
            return Vec::new();
        }
        let entered = self.entered_group;
        let copies = self
            .edit_page("Duplicate", |p| edit::duplicate_shapes(p, &ids, Vec2::new(PASTE_STEP, PASTE_STEP), entered))
            .unwrap_or_default();
        self.selection = copies.clone();
        copies
    }

    // --- arrange -----------------------------------------------------------------------------

    /// Groups the selection; the group becomes the selection.
    pub fn group_selection(&mut self) -> Option<ShapeId> {
        let ids = self.selection();
        if ids.len() < 2 {
            return None;
        }
        let g = self.edit_page("Group", |p| edit::group(p, &ids)).flatten()?;
        self.selection = vec![g];
        Some(g)
    }

    /// Runs a shape operation on the selection; the new shapes become the selection.
    pub fn shape_op_selection(&mut self, op: crate::boolean::ShapeOp) -> Vec<ShapeId> {
        let ids = self.selection();
        if !self.can_shape_op() {
            return Vec::new();
        }
        let made = self.edit_page(op.label(), |p| crate::boolean::shape_op(p, &ids, op)).unwrap_or_default();
        self.selection = made.clone();
        made
    }

    /// Lays out the selected shapes (two or more), else the whole page; the shapes laid out stay
    /// selected. Returns whether anything moved.
    pub fn layout_selection(&mut self, direction: crate::layout::Direction) -> bool {
        let ids = self.selection();
        self.edit_page("Layout", |p| crate::layout::layout(p, &ids, direction)).unwrap_or(false)
    }

    /// Links table rows to the shapes they describe: the selected shapes, or every shape of the
    /// page when none is selected (one undo step, none when nothing matched). The page remembers
    /// the table (`path`, `sheet`), the key column and the shapes, for Refresh Linked Data.
    pub fn link_data(
        &mut self,
        path: &str,
        sheet: Option<&str>,
        columns: &[String],
        rows: &[Vec<String>],
    ) -> crate::datalink::LinkReport {
        use crate::datalink::{link_rows, remember_link};
        let scope = self.selection();
        let Some(page) = self.page() else { return crate::datalink::LinkReport::default() };
        // a trial run on a copy says whether anything would change
        let trial = link_rows(&mut page.clone(), &scope, columns, rows);
        if trial.shapes == 0 {
            return trial;
        }
        self.edit_page("Link Data", |p| {
            let report = link_rows(p, &scope, columns, rows);
            let link = DataLink {
                path: path.to_owned(),
                sheet: sheet.map(str::to_owned),
                key: report.key.clone(),
                shapes: scope.clone(),
            };
            remember_link(p, link);
            report
        })
        .unwrap_or(trial)
    }

    /// Whether a page of the document remembers a linked table.
    pub fn has_linked_data(&self) -> bool {
        self.session.document().pages.iter().any(|p| !p.data_links.is_empty())
    }

    /// Reads every linked table again with `read` and copies its rows into the shapes it was
    /// linked to, on every page, as one undo step (none when nothing changed). A table that cannot
    /// be read changes nothing and is the error.
    pub fn refresh_linked_data(
        &mut self,
        read: &dyn Fn(&DataLink) -> Result<crate::datalink::TableRows, String>,
    ) -> Result<crate::datalink::RefreshReport, crate::datalink::RefreshError> {
        let tables = crate::datalink::read_links(self.session.document(), read)?;
        if tables.is_empty() {
            return Ok(crate::datalink::RefreshReport::default());
        }
        self.cancel();
        Ok(self.session.edit("Refresh Linked Data", |doc| crate::datalink::refresh_links(doc, &tables)))
    }

    /// Sets the shown page's data graphics (one undo step, none when they are the same).
    pub fn set_data_graphics(&mut self, graphics: DataGraphics) {
        if self.page().is_some_and(|p| p.data_graphics != graphics) {
            self.edit_page("Data Graphics", |p| p.data_graphics = graphics);
        }
    }

    /// Puts a container behind the selection (around it), or of `size` at `center` when nothing
    /// is selected; the container becomes the selection.
    pub fn insert_container(&mut self, center: Point, size: Size) -> Option<ShapeId> {
        let ids = self.selection();
        let id = self.edit_page("Insert Container", |p| crate::containers::insert_container(p, &ids, center, size))?;
        self.selection = vec![id];
        Some(id)
    }

    /// Adds a callout on the one selected shape; the callout becomes the selection.
    pub fn insert_callout(&mut self) -> Option<ShapeId> {
        let [target] = self.selection()[..] else { return None };
        let id = self.edit_page("Insert Callout", |p| crate::containers::insert_callout(p, target)).flatten()?;
        self.selection = vec![id];
        Some(id)
    }

    /// Whether a shape operation applies to the selection (it replaces the shapes, so none may
    /// have `LockDelete`).
    pub fn can_shape_op(&self) -> bool {
        let ids = self.selection();
        self.page().is_some_and(|p| crate::boolean::can_operate(p, &ids) && edit::deletable(p, &ids).len() == ids.len())
    }

    /// Ungroups the selected groups; their members become the selection.
    pub fn ungroup_selection(&mut self) -> Vec<ShapeId> {
        let Some(page) = self.page() else { return Vec::new() };
        let groups: Vec<ShapeId> =
            self.selection().into_iter().filter(|id| page.shape(*id).is_some_and(Shape::is_group)).collect();
        if groups.is_empty() {
            return Vec::new();
        }
        if self.entered_group.is_some_and(|g| groups.contains(&g)) {
            self.entered_group = None;
        }
        let released = self.edit_page("Ungroup", |p| edit::ungroup(p, &groups)).unwrap_or_default();
        self.selection = released.clone();
        released
    }

    fn arrange(&mut self, label: &str, min: usize, f: impl FnOnce(&mut diagcraft_model::Page, &[ShapeId])) {
        let ids = self.selection();
        if ids.len() >= min {
            self.edit_page(label, |p| f(p, &ids));
        }
    }

    /// Aligns the selection to its bounds (or to the first selected shape with `to_first`).
    pub fn align_selection(&mut self, how: Align, to_first: bool) {
        let anchor = to_first.then(|| self.selection().first().copied()).flatten();
        self.arrange("Align", 2, |p, ids| edit::align(p, ids, how, anchor));
    }

    pub fn distribute_selection(&mut self, axis: Axis) {
        self.arrange("Distribute", 3, |p, ids| edit::distribute(p, ids, axis));
    }

    pub fn order_selection(&mut self, op: ZOrder) {
        let label = match op {
            ZOrder::BringToFront => "Bring to Front",
            ZOrder::SendToBack => "Send to Back",
            ZOrder::BringForward => "Bring Forward",
            ZOrder::SendBackward => "Send Backward",
        };
        self.arrange(label, 1, |p, ids| edit::zorder(p, ids, op));
    }

    /// Rotates the selection by `degrees` clockwise about its centre; nothing turns when a shape of
    /// it may not (protection).
    pub fn rotate_selection(&mut self, degrees: f64) {
        self.arrange("Rotate", 1, |p, ids| {
            edit::unless_protected(p, ids, |p| edit::rotate(p, ids, degrees, None));
        });
    }

    /// Flips the selection; nothing flips when a shape of it may not turn (protection).
    pub fn flip_selection(&mut self, axis: Axis) {
        let label = if axis == Axis::Horizontal { "Flip Horizontal" } else { "Flip Vertical" };
        self.arrange(label, 1, |p, ids| {
            edit::unless_protected(p, ids, |p| edit::flip(p, ids, axis));
        });
    }

    /// Sets a cell on the selection (and the members of selected groups); `None` removes it.
    pub fn set_cell(&mut self, label: &str, name: &str, value: Option<CellValue>) {
        self.arrange(label, 1, |p, ids| edit::set_cell(p, ids, name, value));
    }

    /// Removes the hyperlinks of shape `id` (its `Hyperlink.*` cells), one undo step.
    pub fn remove_hyperlinks(&mut self, id: ShapeId) -> bool {
        let has = |s: &Shape| s.cells.keys().any(|k| k.starts_with("Hyperlink."));
        if !self.page().and_then(|p| p.shape(id)).is_some_and(has) {
            return false;
        }
        self.edit_page("Remove Hyperlink", |p| {
            if let Some(s) = p.shape_mut(id) {
                s.cells.retain(|k, _| !k.starts_with("Hyperlink."));
            }
        })
        .is_some()
    }

    /// Removes the shape data field `name` (a `Prop.*` cell) of shape `id`, one undo step.
    pub fn remove_shape_data(&mut self, id: ShapeId, name: &str) -> bool {
        if self.page().and_then(|p| p.shape(id)).is_none_or(|s| s.value(name).is_none()) {
            return false;
        }
        self.edit_page("Remove Shape Data", |p| p.shape_mut(id).and_then(|s| s.remove_cell(name)).is_some()).is_some()
    }

    /// Sets the shape data field `name` (a `Prop.*` cell) of shape `id` to `value`, one undo step.
    /// A symbol's label that showed its designator and value follows them.
    pub fn set_shape_data(&mut self, id: ShapeId, name: &str, value: CellValue) -> bool {
        let unchanged = self.page().and_then(|p| p.shape(id)).is_none_or(|s| s.value(name) == Some(&value));
        if unchanged {
            return false;
        }
        self.edit_page("Edit Shape Data", |p| {
            if let Some(s) = p.shape_mut(id) {
                let shown = symbol_label_text(s);
                s.set_value(name, value);
                if shown.is_some_and(|t| t == s.text)
                    && let Some(now) = symbol_label_text(s)
                {
                    s.text = now;
                }
            }
        });
        true
    }

    /// Sets or clears a `CharStyle` bit (1 bold, 2 italic, 4 underline) on the selection, one undo step.
    pub fn set_char_style(&mut self, label: &str, bit: i64, on: bool) {
        self.arrange(label, 1, |p, ids| edit::set_char_style(p, ids, bit, on));
    }

    /// Copies the format of `source` onto the selection (Format Painter).
    pub fn apply_format_from(&mut self, source: ShapeId) {
        let Some(src) = self.page().and_then(|p| p.shape(source)).cloned() else { return };
        self.arrange("Format Painter", 1, |p, ids| edit::apply_format(p, &src, ids));
    }

    // --- pages -------------------------------------------------------------------------------

    /// Adds a page after the shown one and shows it.
    pub fn add_page(&mut self) {
        let at = self.page_index() + 1;
        self.cancel();
        let index = self.session.edit("Add Page", |d| {
            let mut page = diagcraft_model::Page::new(d.next_page_name());
            // a new page after a foreground page takes its background
            page.back_page = d.pages.get(at - 1).filter(|p| !p.background).and_then(|p| p.back_page);
            d.insert_page(page, Some(at))
        });
        self.set_page(index);
    }

    /// Duplicates the shown page after it and shows the copy.
    pub fn duplicate_page(&mut self) {
        let at = self.page_index();
        self.cancel();
        let index = self.session.edit("Duplicate Page", |d| {
            pages::duplicate_page(d, at, None).map(|copy| d.insert_page(copy, Some(at + 1)))
        });
        if let Some(index) = index {
            self.set_page(index);
        }
    }

    /// Deletes the shown page unless it is the last one.
    pub fn delete_page(&mut self) -> bool {
        let at = self.page_index();
        self.cancel();
        let removed = self.session.edit("Delete Page", |d| pages::remove_page(d, at));
        if removed {
            self.page = usize::MAX; // force the change below
            self.set_page(at.saturating_sub(1).min(self.session.document().pages.len().saturating_sub(1)));
        }
        removed
    }

    /// Renames page `index`.
    pub fn rename_page(&mut self, index: usize, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            self.cancel();
            self.session.edit("Rename Page", |d| pages::rename_page(d, index, name));
        }
    }

    /// Moves page `from` to `to`; the shown page stays shown.
    pub fn move_page(&mut self, from: usize, to: usize) {
        let shown = self.page_index();
        self.cancel();
        if self.session.edit("Move Page", |d| d.move_page(from, to)) {
            self.page = match shown {
                s if s == from => to,
                s if from < s && to >= s => s - 1,
                s if from > s && to <= s => s + 1,
                s => s,
            };
        }
    }

    /// Page Setup of the shown page.
    /// Makes the shown page a background page, or a foreground one again.
    pub fn set_background_page(&mut self, on: bool) {
        let at = self.page_index();
        self.cancel();
        self.session.edit("Background Page", |d| pages::set_background(d, at, on));
    }

    /// Draws background page `back` behind the shown page (`None`: none).
    pub fn set_back_page(&mut self, back: Option<usize>) {
        let at = self.page_index();
        self.cancel();
        self.session.edit("Background", |d| pages::set_back_page(d, at, back));
    }

    pub fn page_setup(&mut self, setup: pages::PageSetup) {
        let at = self.page_index();
        self.cancel();
        self.session.edit("Page Setup", |d| pages::page_setup(d, at, setup));
    }

    /// Makes `theme` the document's and recolours it, as one undo step.
    pub fn apply_theme(&mut self, theme: &crate::themes::Theme) {
        self.cancel();
        self.session.edit("Apply Theme", |d| crate::themes::apply_theme(d, theme));
    }

    /// Formats the selection with a quick style of the document's theme.
    pub fn apply_quick_style(&mut self, style: crate::themes::QuickStyle) {
        let ids = self.selection();
        if ids.is_empty() {
            return;
        }
        let theme = crate::themes::document_theme(self.session.document());
        self.edit_page("Quick Style", |p| crate::themes::apply_quick_style(&theme, p, &ids, style));
    }

    /// Page Setup of every page, as one undo step.
    pub fn page_setup_all(&mut self, setup: pages::PageSetup) {
        self.cancel();
        self.session.edit("Page Setup", |d| {
            let mut changed = false;
            for i in 0..d.pages.len() {
                changed |= pages::page_setup(d, i, setup);
            }
            changed
        });
    }
}

impl Editor {
    /// The selected connectors.
    fn selected_connectors(&self) -> Vec<ShapeId> {
        let Some(page) = self.page() else { return Vec::new() };
        self.selection().into_iter().filter(|id| page.shape(*id).is_some_and(Shape::is_connector)).collect()
    }

    /// Drops the manual routes (moved segments) of the selected connectors. `false` when none had one.
    pub fn reset_route(&mut self) -> bool {
        let ids: Vec<ShapeId> = self.selected_connectors();
        let manual = self
            .page()
            .is_some_and(|p| ids.iter().any(|id| p.shape(*id).is_some_and(|s| s.has_cell(names::WAYPOINTS))));
        if manual {
            self.edit_page("Reset Route", |p| edit::set_cell(p, &ids, names::WAYPOINTS, None));
        }
        manual
    }

    /// Routes the selected connectors in `style`: `orthogonal` (right angles), `straight` or
    /// `curved` (routed with right angles, drawn as a smooth curve).
    pub fn set_route_style(&mut self, style: &str) {
        let ids = self.selected_connectors();
        let label = match style {
            "straight" => "Straight Connector",
            "curved" => "Curved Connector",
            _ => "Right-Angle Connector",
        };
        if !ids.is_empty() {
            self.edit_page(label, |p| edit::set_cell(p, &ids, names::ROUTE_STYLE, Some(style.into())));
        }
    }
}

/// The label a library symbol shows for its designator and value ("RefDes\nValue"); `None` for
/// shapes without a symbol label.
fn symbol_label_text(s: &Shape) -> Option<String> {
    if !s.has_cell(diagcraft_labels::cells::TEXT_W) {
        return None;
    }
    let (reference, value) = (s.text_value(REF_DES), s.text_value(VALUE));
    Some(match (reference.is_empty(), value.is_empty()) {
        (true, _) => value,
        (false, true) => reference,
        (false, false) => format!("{reference}\n{value}"),
    })
}

/// The designator and value cells of library symbols.
const REF_DES: &str = "Prop.RefDes";
const VALUE: &str = "Prop.Value";

/// The cells a library symbol's label shows (`Prop.RefDes` / `Prop.Value`, the label being
/// "RefDes\nValue"): editing the label edits them too, as long as the label still showed them.
fn edit_symbol_label(s: &mut Shape, text: &str) {
    if !diagcraft_labels::has_symbol_label(s) || !s.has_cell(REF_DES) {
        return;
    }
    let (reference, value) = (s.text_value(REF_DES), s.text_value(VALUE));
    if symbol_label_text(s).is_none_or(|shown| s.text != shown) {
        return;
    }
    let (new_ref, new_value) = match text.split_once('\n') {
        _ if reference.is_empty() => (reference.clone(), text.to_owned()),
        Some((r, v)) => (r.trim().to_owned(), v.to_owned()),
        None => (text.trim().to_owned(), String::new()),
    };
    if new_ref != reference {
        s.set_value(REF_DES, new_ref);
    }
    if new_value != value {
        s.set_value(VALUE, new_value);
    }
}
