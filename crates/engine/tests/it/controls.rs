//! Control handles: rows of the Controls section dragged on the canvas reshape the geometry that
//! refers to them, as one undo step.

use crate::{near, near_pt};
use diagcraft_engine::controls::{self, ControlBehavior, MOVE_CONTROL, NO_CTL_HANDLES};
use diagcraft_engine::{Editor, PointerAt, edit};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Cell, CellValue, GeomRowType, GeometryRow, GeometrySection, Shape, ShapeId, ShapeKind, names};

const IN: f64 = 25.4;

fn at(x: f64, y: f64) -> PointerAt {
    PointerAt::at(Point::new(x, y))
}

fn formula(s: &Shape, name: &str) -> String {
    s.cell(name).map(|c| c.formula.clone()).unwrap_or_default()
}

/// A 40 x 20 mm right arrow at (50, 50) whose head starts at control row `Row_1`: its X is 10 mm
/// from the right edge (`xcon`), its Y the shaft's top edge at three quarters of the height
/// (`ycon`). Geometry row 2 is the shaft's top-right corner.
fn arrow(xcon: f64, ycon: f64) -> Shape {
    let mut s = Shape::create(ShapeKind::Path, Point::new(50.0, 50.0), Size::new(40.0, 20.0));
    s.ref_size = Size::new(40.0, 20.0);
    let row = |kind, x: f64, y: f64, fx: &str, fy: &str| {
        let mut r = GeometryRow::new(kind, x, y);
        if !fx.is_empty() {
            r.formulas.insert("X".into(), fx.into());
        }
        if !fy.is_empty() {
            r.formulas.insert("Y".into(), fy.into());
        }
        r
    };
    s.geometry.push(GeometrySection {
        rows: vec![
            row(GeomRowType::MoveTo, 0.0, 5.0, "", "Controls.Row_1.Y"),
            row(GeomRowType::LineTo, 30.0, 5.0, "Controls.Row_1", "Controls.Row_1.Y"),
            row(GeomRowType::LineTo, 30.0, 0.0, "Controls.Row_1", ""),
            row(GeomRowType::LineTo, 40.0, 10.0, "", ""),
            row(GeomRowType::LineTo, 30.0, 20.0, "Controls.Row_1", ""),
            row(GeomRowType::LineTo, 30.0, 15.0, "Controls.Row_1", "Height-Controls.Row_1.Y"),
            row(GeomRowType::LineTo, 0.0, 15.0, "", "Height-Controls.Row_1.Y"),
            row(GeomRowType::LineTo, 0.0, 5.0, "", "Controls.Row_1.Y"),
        ],
        ..GeometrySection::default()
    });
    s.set_cell("Control.Row_1.X", Cell::with_formula(30.0 / IN, "Width-10 mm"));
    s.set_cell("Control.Row_1.Y", Cell::with_formula(15.0 / IN, "Height*0.75"));
    s.set_value("Control.Row_1.XDyn", 30.0 / IN);
    s.set_value("Control.Row_1.YDyn", 15.0 / IN);
    s.set_value("Control.Row_1.XCon", xcon);
    s.set_value("Control.Row_1.YCon", ycon);
    s.set_value("Control.Row_1.CanGlue", 0);
    s.set_value("Control.Row_1.Prompt", "Head and shaft");
    s
}

fn editor_with(s: Shape) -> (Editor, ShapeId) {
    let mut e = Editor::default();
    let id = e.edit_page("Add", |p| p.insert(s, None)).unwrap();
    e.set_selection(&[id]);
    (e, id)
}

fn shape(e: &Editor, id: ShapeId) -> &Shape {
    e.page().unwrap().shape(id).unwrap()
}

/// The page position of geometry row `i`.
fn vertex(e: &Editor, id: ShapeId, i: usize) -> Point {
    let s = shape(e, id);
    let r = &s.geometry[0].rows[i];
    s.local_to_page() * Point::new(r.x, r.y)
}

fn drag(e: &mut Editor, from: Point, to: Point) {
    e.press(PointerAt::at(from));
    e.drag(PointerAt::at(from.midpoint(to)));
    e.drag(PointerAt::at(to));
    e.release(PointerAt::at(to));
}

#[test]
fn rows_and_handles() {
    let (e, id) = editor_with(arrow(4.0, 0.0));
    let rows = controls::control_rows(shape(&e, id));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, "Row_1");
    assert_eq!((rows[0].x_behavior, rows[0].y_behavior), (ControlBehavior::OffsetMax, ControlBehavior::Proportional));
    assert_eq!(rows[0].prompt, "Head and shaft");
    let handles = e.control_handles();
    assert_eq!(handles.len(), 1);
    // box top-left (30, 40): 30 mm right, 15 mm up from the bottom
    assert!(near_pt(handles[0].point, Point::new(60.0, 45.0)), "{:?}", handles[0].point);
    assert_eq!(e.control_handle_at(&at(60.2, 45.1)).map(|h| h.row), Some("Row_1".to_owned()));
    assert!(e.control_handle_at(&at(64.0, 45.0)).is_none());
}

#[test]
fn dragging_a_handle_moves_the_row_and_the_geometry_as_one_step() {
    let (mut e, id) = editor_with(arrow(4.0, 0.0));
    let steps = e.session.undo_count();
    drag(&mut e, Point::new(60.0, 45.0), Point::new(55.0, 42.0));
    assert_eq!(e.session.undo_count(), steps + 1);
    assert_eq!(e.session.undo_text(), Some(MOVE_CONTROL));
    let s = shape(&e, id);
    // 15 mm from the right edge, 18 mm up: 90 % of the height
    assert_eq!(formula(s, "Control.Row_1.X"), "Width-0.590551 in");
    assert_eq!(formula(s, "Control.Row_1.Y"), "Height*0.9");
    assert!(near(s.number("Control.Row_1.X") * IN, 25.0));
    assert!(near(s.number("Control.Row_1.Y") * IN, 18.0));
    // the geometry follows through the formula engine
    assert!(near_pt(vertex(&e, id, 1), Point::new(55.0, 42.0)), "{:?}", vertex(&e, id, 1));
    assert!(near_pt(vertex(&e, id, 2), Point::new(55.0, 40.0)));
    assert!(near_pt(vertex(&e, id, 5), Point::new(55.0, 58.0)), "{:?}", vertex(&e, id, 5));
    assert!(near_pt(e.control_handles()[0].point, Point::new(55.0, 42.0)));

    // resizing keeps the head 15 mm long and the shaft at 90 % of the height
    let page = e.page_index();
    e.session.edit_page("Resize", page, |p| edit::set_cell(p, &[id], names::WIDTH, Some(CellValue::Number(80.0))));
    assert!(near_pt(e.control_handles()[0].point, Point::new(75.0, 42.0)), "{:?}", e.control_handles()[0].point);
    assert!(near(vertex(&e, id, 1).x, 75.0));

    // undo the resize, then the drag: one step
    assert!(e.undo());
    assert!(e.undo());
    let s = shape(&e, id);
    assert_eq!(formula(s, "Control.Row_1.X"), "Width-10 mm");
    assert!(near_pt(vertex(&e, id, 1), Point::new(60.0, 45.0)));
    assert!(near_pt(e.control_handles()[0].point, Point::new(60.0, 45.0)));
}

#[test]
fn the_drag_is_previewed_and_escape_restores() {
    let (mut e, id) = editor_with(arrow(4.0, 0.0));
    let steps = e.session.undo_count();
    e.press(at(60.0, 45.0));
    e.drag(at(50.0, 45.0));
    assert_eq!(e.control_drag().map(|(s, r)| (s, r.to_owned())), Some((id, "Row_1".to_owned())));
    assert!(e.session.is_previewing());
    assert!(near(vertex(&e, id, 1).x, 50.0));
    assert!(e.escape());
    assert!(near(vertex(&e, id, 1).x, 60.0));
    assert_eq!(e.session.undo_count(), steps);
}

#[test]
fn locked_axes_stay_and_offsets_follow_their_edge() {
    // X locked: only the shaft moves
    let (mut e, id) = editor_with(arrow(1.0, 0.0));
    drag(&mut e, Point::new(60.0, 45.0), Point::new(52.0, 43.0));
    let s = shape(&e, id);
    assert_eq!(formula(s, "Control.Row_1.X"), "Width-10 mm");
    assert!(near_pt(e.control_handles()[0].point, Point::new(60.0, 43.0)));

    // X from the left edge (a plain value), Y from the middle
    let (mut e, id) = editor_with(arrow(2.0, 3.0));
    drag(&mut e, Point::new(60.0, 45.0), Point::new(52.0, 47.0));
    let s = shape(&e, id);
    assert_eq!(formula(s, "Control.Row_1.X"), "");
    assert!(near(s.number("Control.Row_1.X") * IN, 22.0));
    // 13 mm up from the bottom: 3 mm above the middle
    assert_eq!(formula(s, "Control.Row_1.Y"), "Height*0.5+0.11811 in");
    let page = e.page_index();
    e.session.edit_page("Resize", page, |p| {
        edit::set_cell(p, &[id], names::WIDTH, Some(CellValue::Number(80.0)));
        edit::set_cell(p, &[id], names::HEIGHT, Some(CellValue::Number(40.0)));
    });
    // left edge 10, 22 mm in; centre 50, 3 mm above it
    assert!(near_pt(e.control_handles()[0].point, Point::new(32.0, 47.0)), "{:?}", e.control_handles()[0].point);

    // both proportional
    let (mut e, id) = editor_with(arrow(0.0, 0.0));
    drag(&mut e, Point::new(60.0, 45.0), Point::new(40.0, 45.0));
    assert_eq!(formula(shape(&e, id), "Control.Row_1.X"), "Width*0.25");

    // a guarded formula does not move
    let mut s = arrow(0.0, 0.0);
    s.set_cell("Control.Row_1.Y", Cell::with_formula(15.0 / IN, "GUARD(Height*0.75)"));
    let (mut e, id) = editor_with(s);
    drag(&mut e, Point::new(60.0, 45.0), Point::new(40.0, 41.0));
    assert!(near_pt(e.control_handles()[0].point, Point::new(40.0, 45.0)));
    assert_eq!(formula(shape(&e, id), "Control.Row_1.Y"), "GUARD(Height*0.75)");
}

#[test]
fn hidden_fixed_and_switched_off_handles_are_not_shown() {
    for (xcon, ycon) in [(5.0, 0.0), (0.0, 9.0), (1.0, 1.0)] {
        let (mut e, id) = editor_with(arrow(xcon, ycon));
        assert!(e.control_handles().is_empty(), "XCon {xcon} YCon {ycon}");
        // a press there moves the shape instead
        drag(&mut e, Point::new(60.0, 45.0), Point::new(62.0, 45.0));
        assert!(near_pt(shape(&e, id).pin(), Point::new(52.0, 50.0)));
    }
    let mut s = arrow(0.0, 0.0);
    s.set_value(NO_CTL_HANDLES, 1);
    let (e, _) = editor_with(s);
    assert!(e.control_handles().is_empty());
    // two shapes selected: none
    let (mut e, id) = editor_with(arrow(0.0, 0.0));
    let other = e.edit_page("Add", |p| crate::add_rect(p, (150.0, 50.0), (10.0, 10.0))).unwrap();
    e.set_selection(&[id, other]);
    assert!(e.control_handles().is_empty());
}

#[test]
fn turned_and_mirrored_shapes_map_handles_both_ways() {
    let mut s = arrow(0.0, 0.0);
    s.set_value(names::ANGLE, 30.0);
    s.set_value(names::FLIP_X, 1);
    let (mut e, id) = editor_with(s);
    let target = Point::new(47.0, 52.0);
    let page = e.page_index();
    e.session.edit_page("Move", page, |p| controls::move_control(p, id, "Row_1", target));
    assert!(near_pt(e.control_handles()[0].point, target), "{:?}", e.control_handles()[0].point);
    // geometry row 2 sits on the handle
    assert!(near_pt(vertex(&e, id, 1), target), "{:?}", vertex(&e, id, 1));
}

#[test]
fn the_grid_snaps_the_handle() {
    let (mut e, id) = editor_with(arrow(0.0, 0.0));
    e.grid = Some(5.0);
    drag(&mut e, Point::new(60.0, 45.0), Point::new(56.2, 41.4));
    assert!(near_pt(e.control_handles()[0].point, Point::new(55.0, 40.0)));
    assert!(near_pt(vertex(&e, id, 1), Point::new(55.0, 40.0)));
}
