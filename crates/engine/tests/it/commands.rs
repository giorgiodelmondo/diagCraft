use diagcraft_engine::{CommandRegistry, CommandSpec};

#[test]
fn fuzzy_search() {
    let mut reg = CommandRegistry::new();
    reg.add(CommandSpec::new("file.save", "Save", "File"));
    reg.add(CommandSpec::new("file.saveAs", "Save As…", "File"));
    reg.add(CommandSpec::new("edit.selectAll", "Select All", "Edit"));
    reg.add(CommandSpec::new("tool.connector", "Connector", "Tools").keywords(&["Dynamic Connector"]));

    let r = reg.search("sav", 50);
    assert!(r.len() >= 2);
    assert_eq!(r[0].command.id, "file.save");

    let r = reg.search("slal", 50);
    assert_eq!(r.first().map(|m| m.command.id.as_str()), Some("edit.selectAll"));

    let r = reg.search("dynamic", 50);
    assert_eq!(r.first().map(|m| m.command.id.as_str()), Some("tool.connector"));

    assert!(reg.search("xyzq", 50).is_empty());
    let all = reg.search("", 0);
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].command.category, "Edit"); // by category, then title

    // re-adding an id replaces it
    reg.add(CommandSpec::new("file.save", "Save Now", "File").shortcut("Ctrl+S"));
    assert_eq!(reg.commands().len(), 4);
    assert_eq!(reg.find("file.save").map(|c| c.title.as_str()), Some("Save Now"));
}
