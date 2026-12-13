# Appendix A. Glossary

| Term | Meaning |
|---|---|
| **ACP** | Agent Client Protocol: how the Assistant panel talks to a coding agent such as Claude Code or Codex ([chapter 10](10-ai-agents.md)) |
| **Anchor point (auto)** | a corner or side midpoint of a plain shape offered as a glue target; stored as perimeter glue |
| **Annotation** | automatic numbering of reference designators |
| **Assistant** | the panel in which you chat with an AI agent that works on the open drawing |
| **Auto-sized page** | a page that grows and shrinks by whole tiles to hold its content |
| **Bus** | a schematic wire carrying several named nets (`D[0..7]`) |
| **Cell** | a value (with an optional formula) of a shape, for example `PinX`, `LineColor`, `Prop.Value` or `User.ldWaveJSON` |
| **Channel separation** | the spacing of parallel connector segments that share a channel |
| **Command palette** | the search over all commands (<kbd>Ctrl</kbd>+<kbd>K</kbd>) |
| **Connection point** | a named point on a shape (a symbol pin, a Visio connection point) |
| **Connector** | a line whose ends glue to shapes; routed automatically |
| **Dynamic glue** | glue to a shape as a whole; the router chooses the side and the point |
| **Entered group** | a group opened with a second click or a double-click so that its members can be edited (<kbd>Esc</kbd> leaves it) |
| **ERC** | electrical rules check of a schematic |
| **Format Painter** | copies the format of one shape onto the shapes you click next (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>) |
| **Free end** | a connector end that is not glued |
| **Group** | a shape that frames member shapes and moves, rotates and copies them as a unit |
| **Junction** | a small node shape where three or more wires meet; drawn as a dot |
| **`.diagcraft`** | DiagCraft's native file format (JSON text) |
| **`.ldgt`** | the file format of lDiagrams, DiagCraft's predecessor; opened as an import |
| **Library** | a collection of symbols in categories (`library.json` plus one file per category) |
| **Line jump** | a small arc where two connectors cross without being connected |
| **MCP** | Model Context Protocol: lets an AI agent use DiagCraft's tools through `diagcraft-cli mcp` |
| **Net** | a set of electrically connected pins |
| **Net label / power port** | names a net on one page / on every page |
| **Parametric symbol** | a symbol generated from parameters (pin count, number of ways …) by a Rhai function |
| **Perimeter glue** | glue to a fixed point on a shape's outline |
| **Pinned glue** | glue to a specific connection point (pin) |
| **`Prop.*`** | shape data fields (the *Shape Data* of Visio files) |
| **RefDes** | reference designator (`R1`, `U3`), stored in `Prop.RefDes` |
| **Rhai** | the scripting language of DiagCraft ([chapter 9](09-scripting.md)) |
| **Stencil** | a Visio library file (`.vssx`, `.vssm`) |
| **Symbol style** | the IEC 60617 or ANSI / IEEE 315 drawing of symbols, set per drawing |
| **Tile** | the base page size by which an auto-sized page grows |
| **Transaction** | a group of changes that forms one undo step (`ld.transaction` in scripts) |
| **Trusted script** | a script allowed to read and write files and environment variables |
| **`User.*`** | user-defined cells, used for DiagCraft's own information about a shape |
| **WaveJSON** | the JSON format of WaveDrom timing diagrams, used by waveform shapes |
| **Waypoint** | a manual bend of a wire or connector that the router passes through |
