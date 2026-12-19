//! Built-in templates: new drawings that start from a small example made of library shapes
//! (flowchart, BPMN process, organisation chart, floor plan, roadmap), to edit rather than draw
//! from nothing. They are built from the catalog's symbols, so they look like what the Shapes panel
//! places.

use crate::connect::{ConnectOptions, EndSpec, ShapeEnd, connector};
use crate::symbols::{PlaceOptions, create_symbol};
use diagcraft_library::Catalog;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::scale::Unit;
use diagcraft_model::{Document, ShapeId, ShapeKind, names};

/// A built-in template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Template {
    pub id: &'static str,
    /// English; the app translates it.
    pub name: &'static str,
    pub description: &'static str,
}

/// The built-in templates, in menu order.
pub const TEMPLATES: [Template; 5] = [
    Template { id: "flowchart", name: "Flowchart", description: "A process with a decision, on an A4 page" },
    Template { id: "bpmn", name: "BPMN Process", description: "A pool with events, tasks and a gateway" },
    Template { id: "orgchart", name: "Organisation Chart", description: "An executive, managers and their staff" },
    Template {
        id: "floorplan",
        name: "Floor Plan",
        description: "Two rooms with doors, windows and furniture on an A3 page at 1:50",
    },
    Template { id: "roadmap", name: "Roadmap", description: "A year in months with phases and milestones" },
];

/// Builds a page from catalog symbols.
struct Builder<'a> {
    catalog: &'a Catalog,
    doc: Document,
}

impl Builder<'_> {
    fn page(&mut self) -> &mut diagcraft_model::Page {
        &mut self.doc.pages[0]
    }

    /// Symbol `symbol` centred at (x, y) with `text` (empty: its own); the id of its top shape.
    fn place(&mut self, symbol: &str, x: f64, y: f64, text: &str) -> Result<ShapeId, String> {
        let shapes = create_symbol(self.catalog, &self.doc, 0, symbol, Point::new(x, y), &PlaceOptions::default())?;
        let top = shapes.iter().find(|s| s.parent_group_id().is_none()).map(|s| s.id).ok_or("no shapes")?;
        let page = self.page();
        page.shapes.extend(shapes);
        if !text.is_empty()
            && let Some(s) = page.shape_mut(top)
        {
            s.text = text.to_owned();
        }
        Ok(top)
    }

    /// Like [`Builder::place`], then sized w x h (plain rectangles: walls, rooms).
    fn place_sized(&mut self, symbol: &str, x: f64, y: f64, w: f64, h: f64, text: &str) -> Result<ShapeId, String> {
        let id = self.place(symbol, x, y, text)?;
        if let Some(s) = self.page().shape_mut(id) {
            s.set_value(names::WIDTH, w);
            s.set_value(names::HEIGHT, h);
        }
        Ok(id)
    }

    /// Sets cell `name` of shape `id`.
    fn set(&mut self, id: ShapeId, name: &str, v: f64) {
        if let Some(s) = self.page().shape_mut(id) {
            s.set_value(name, v);
        }
    }

    /// The text of the first member of group `id` of kind `kind`.
    fn member_text(&mut self, id: ShapeId, kind: ShapeKind, text: &str) {
        if let Some(s) = self.page().shapes.iter_mut().find(|s| s.parent_group_id() == Some(id) && s.kind == kind) {
            s.text = text.to_owned();
        }
    }

    /// A connector from `a` to `b` with an arrow head (`arrow`: 0 none) and `text`.
    fn link(&mut self, a: ShapeId, b: ShapeId, arrow: i32, dashed: bool, text: &str) -> Result<ShapeId, String> {
        self.link_ends(ShapeEnd::new(a), ShapeEnd::new(b), arrow, dashed, text)
    }

    /// A line of report from connection point `pa` of `a` to `pb` of `b` (the box points: 1 top,
    /// 2 right, 3 bottom, 4 left).
    fn tree_link(&mut self, a: ShapeId, pa: &str, b: ShapeId, pb: &str) -> Result<ShapeId, String> {
        self.link_ends(ShapeEnd::pin(a, pa), ShapeEnd::pin(b, pb), 0, false, "")
    }

    fn link_ends(&mut self, a: ShapeEnd, b: ShapeEnd, arrow: i32, dashed: bool, text: &str) -> Result<ShapeId, String> {
        let mut options = ConnectOptions { end_arrow: Some(arrow), ..ConnectOptions::default() };
        if !text.is_empty() {
            options.props.text = Some(text.to_owned());
        }
        let mut c = connector(self.page(), &EndSpec::Shape(a), &EndSpec::Shape(b), &options)?;
        if dashed {
            c.set_value(names::LINE_PATTERN, 3.0);
        }
        let id = c.id;
        self.page().shapes.push(c);
        Ok(id)
    }

    /// A free connector from `a` to `b` with arrow heads at both ends (dimension lines).
    fn dimension(&mut self, a: Point, b: Point, text: &str) -> Result<(), String> {
        let mut options = ConnectOptions {
            begin_arrow: Some(1),
            end_arrow: Some(1),
            route: Some("straight".into()),
            ..Default::default()
        };
        options.props.text = Some(text.to_owned());
        let mut c = connector(self.page(), &EndSpec::Point(a), &EndSpec::Point(b), &options)?;
        c.set_value(names::LINE_WEIGHT, 0.18);
        self.page().shapes.push(c);
        Ok(())
    }
}

/// A new drawing from template `id` ([`TEMPLATES`]), its shapes from `catalog`.
pub fn build(catalog: &Catalog, id: &str) -> Result<Document, String> {
    let mut b = Builder { catalog, doc: Document::default() };
    match id {
        "flowchart" => flowchart(&mut b)?,
        "bpmn" => bpmn(&mut b)?,
        "orgchart" => orgchart(&mut b)?,
        "floorplan" => floorplan(&mut b)?,
        "roadmap" => roadmap(&mut b)?,
        _ => return Err(format!("unknown template '{id}'")),
    }
    Ok(b.doc)
}

fn flowchart(b: &mut Builder) -> Result<(), String> {
    b.page().size = Size::new(210.0, 297.0);
    b.page().name = "Flowchart".into();
    let start = b.place("general:terminator", 105.0, 65.0, "Start")?;
    let read = b.place("general:process", 105.0, 100.0, "Read the order")?;
    let check = b.place("general:decision", 105.0, 137.0, "In stock?")?;
    let ship = b.place("general:process", 105.0, 175.0, "Ship the goods")?;
    let order = b.place("general:process", 160.0, 137.0, "Reorder")?;
    let end = b.place("general:terminator", 105.0, 215.0, "End")?;
    b.link(start, read, 1, false, "")?;
    b.link(read, check, 1, false, "")?;
    b.link(check, ship, 1, false, "Yes")?;
    b.link(check, order, 1, false, "No")?;
    b.link(order, ship, 1, false, "")?;
    b.link(ship, end, 1, false, "")?;
    Ok(())
}

fn bpmn(b: &mut Builder) -> Result<(), String> {
    b.page().size = Size::new(297.0, 210.0);
    b.page().name = "Process".into();
    let pool = b.place("bpmn:pool", 148.5, 105.0, "")?;
    b.member_text(pool, ShapeKind::Text, "Shop");
    let start = b.place("bpmn:start_event", 86.0, 105.0, "Order received")?;
    let take = b.place("bpmn:task", 112.0, 105.0, "Check the order")?;
    let gate = b.place("bpmn:exclusive_gateway", 140.0, 105.0, "")?;
    let ship = b.place("bpmn:task", 170.0, 92.0, "Ship")?;
    let refund = b.place("bpmn:task", 170.0, 118.0, "Refund")?;
    let shipped = b.place("bpmn:end_event", 208.0, 92.0, "Shipped")?;
    let refunded = b.place("bpmn:end_event", 208.0, 118.0, "Refunded")?;
    b.link(start, take, 1, false, "")?;
    b.link(take, gate, 1, false, "")?;
    b.link(gate, ship, 1, false, "In stock")?;
    b.link(gate, refund, 1, false, "Sold out")?;
    b.link(ship, shipped, 1, false, "")?;
    b.link(refund, refunded, 1, false, "")?;
    Ok(())
}

fn orgchart(b: &mut Builder) -> Result<(), String> {
    b.page().size = Size::new(297.0, 210.0);
    b.page().name = "Organisation".into();
    let ceo = b.place("orgchart:executive", 148.5, 45.0, "Name\nChief Executive")?;
    let assistant = b.place("orgchart:assistant", 200.0, 45.0, "Name\nAssistant")?;
    let sales = b.place("orgchart:manager", 78.5, 90.0, "Name\nSales")?;
    let ops = b.place("orgchart:manager", 148.5, 90.0, "Name\nOperations")?;
    let finance = b.place("orgchart:manager", 218.5, 90.0, "Name\nFinance")?;
    b.tree_link(ceo, "2", assistant, "4")?;
    for m in [sales, ops, finance] {
        b.tree_link(ceo, "3", m, "1")?;
    }
    for (x, title) in [(58.5, "Name\nAccount Manager"), (98.5, "Name\nAccount Manager")] {
        let p = b.place("orgchart:position", x, 135.0, title)?;
        b.tree_link(sales, "3", p, "1")?;
    }
    let p = b.place("orgchart:position", 148.5, 135.0, "Name\nPlanner")?;
    b.tree_link(ops, "3", p, "1")?;
    let v = b.place("orgchart:vacancy", 218.5, 135.0, "Vacant\nAccountant")?;
    b.tree_link(finance, "3", v, "1")?;
    Ok(())
}

fn floorplan(b: &mut Builder) -> Result<(), String> {
    {
        let page = b.page();
        page.size = Size::new(420.0, 297.0);
        page.name = "Ground Floor".into();
        page.scale = 50.0;
        page.units = Unit::Metre;
    }
    // inside: x 130..290, y 90..210 (8 m x 6 m at 1:50); a partition at x 230
    b.place_sized("floorplan:room", 180.0, 150.0, 100.0, 120.0, "Living Room\n30 m²")?;
    b.place_sized("floorplan:room", 260.0, 150.0, 60.0, 120.0, "Bedroom\n18 m²")?;
    b.place_sized("floorplan:wall", 210.0, 88.0, 168.0, 4.0, "")?;
    b.place_sized("floorplan:wall", 210.0, 212.0, 168.0, 4.0, "")?;
    b.place_sized("floorplan:wall", 128.0, 150.0, 4.0, 120.0, "")?;
    b.place_sized("floorplan:wall", 292.0, 150.0, 4.0, 120.0, "")?;
    b.place_sized("floorplan:thin_wall", 230.0, 150.0, 2.0, 120.0, "")?;
    b.place("floorplan:door", 160.0, 201.0, "")?;
    let inner = b.place("floorplan:door", 240.0, 186.0, "")?;
    b.set(inner, names::ANGLE, 90.0);
    b.place("floorplan:window", 180.0, 88.0, "")?;
    b.place("floorplan:window", 260.0, 88.0, "")?;
    b.place("floorplan:sofa", 165.0, 101.0, "")?;
    b.place("floorplan:table", 195.0, 176.0, "")?;
    for x in [187.0, 203.0] {
        b.place("floorplan:chair", x, 163.0, "")?;
        let c = b.place("floorplan:chair", x, 189.0, "")?;
        b.set(c, names::ANGLE, 180.0);
    }
    b.place("floorplan:bed", 260.0, 120.0, "")?;
    b.place("floorplan:wardrobe", 275.0, 196.0, "")?;
    b.dimension(Point::new(126.0, 225.0), Point::new(294.0, 225.0), "8.40 m")?;
    b.dimension(Point::new(308.0, 86.0), Point::new(308.0, 214.0), "6.40 m")?;
    Ok(())
}

fn roadmap(b: &mut Builder) -> Result<(), String> {
    b.page().size = Size::new(297.0, 210.0);
    b.page().name = "Roadmap".into();
    b.place("timeline:year_months", 148.5, 105.0, "")?;
    b.place("timeline:first_phase", 96.5, 75.0, "Plan")?;
    b.place("timeline:phase", 134.5, 75.0, "Build")?;
    b.place("timeline:phase", 172.5, 75.0, "Test")?;
    b.place("timeline:event", 82.5, 130.0, "Kick-off")?;
    b.place("timeline:milestone", 154.5, 130.0, "Beta")?;
    b.place("timeline:milestone", 202.5, 130.0, "Launch")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_templates_are_refused() {
        assert!(build(&Catalog::new(), "nothing").is_err());
        // without the libraries the shapes are missing
        assert!(build(&Catalog::new(), "flowchart").is_err());
    }
}
