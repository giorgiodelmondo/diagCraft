use diagcraft_model::data::{DataGraphicItem, DataGraphicKind, DataGraphics, ValueColor};
use diagcraft_model::{CellValue, Color, Shape, ShapeKind};

#[test]
fn colours_come_from_the_table_or_the_range() {
    let mut item = DataGraphicItem::new("Status", DataGraphicKind::Color);
    item.low = Color::rgb(0, 0, 0);
    item.high = Color::rgb(200, 100, 0);
    assert_eq!(item.fill_color(&CellValue::from(50.0)), Some(Color::rgb(100, 50, 0)));
    assert_eq!(item.fill_color(&CellValue::from(500.0)), Some(Color::rgb(200, 100, 0)));
    assert_eq!(item.fill_color(&CellValue::from("n/a")), None);
    item.colors = vec![ValueColor { value: "Up".into(), color: Color::rgb(0, 255, 0) }];
    assert_eq!(item.fill_color(&CellValue::from(" up ")), Some(Color::rgb(0, 255, 0)));
    assert_eq!(item.fill_color(&CellValue::from(50.0)), None);
}

#[test]
fn icons_follow_the_thresholds_and_the_fill_needs_the_field() {
    let item = DataGraphicItem::new("Load", DataGraphicKind::Icon);
    assert_eq!(item.icon_color(&CellValue::from(10.0)), Some(item.icons[0]));
    assert_eq!(item.icon_color(&CellValue::from(50.0)), Some(item.icons[1]));
    assert_eq!(item.icon_color(&CellValue::from("90")), Some(item.icons[2]));
    let mut s = Shape::new(ShapeKind::Rectangle);
    let graphics = DataGraphics { show: true, items: vec![DataGraphicItem::new("Load", DataGraphicKind::Color)] };
    assert_eq!(graphics.fill_of(&s), None);
    s.set_value("Prop.Load", 100.0);
    assert_eq!(graphics.fill_of(&s), Some(graphics.items[0].high));
    assert_eq!(DataGraphics { show: false, ..graphics }.fill_of(&s), None);
}

#[test]
fn data_graphics_read_back_from_json() {
    let mut item = DataGraphicItem::new("Prop.Status", DataGraphicKind::Color);
    item.colors = vec![ValueColor { value: "Down".into(), color: Color::rgb(255, 0, 0) }];
    assert_eq!(item.cell(), "Prop.Status");
    let graphics = DataGraphics { show: false, items: vec![item, DataGraphicItem::new("Load", DataGraphicKind::Bar)] };
    let json = serde_json::to_value(&graphics).unwrap();
    assert_eq!(json["items"][0]["colors"][0]["color"], "#ff0000");
    assert_eq!(serde_json::from_value::<DataGraphics>(json).unwrap(), graphics);
    // missing fields take their defaults
    let read: DataGraphics = serde_json::from_str(r#"{"items":[{"field":"X","kind":"icon"}]}"#).unwrap();
    assert!(read.show);
    assert_eq!(read.items[0], DataGraphicItem::new("X", DataGraphicKind::Icon));
}
