# 2. The workspace

| Area | Content |
|---|---|
| Title bar | the drawing's name (a dot in front of it while there are unsaved changes) and the menu bar: File, Edit, Arrange, Page, Format, View, Tools, Schematic |
| Quick access bar | Save, Undo and Redo, next to the menus |
| Ribbon | the commands in tabs of titled groups, with *Search commands…* (the command palette) at the right end; a Connector tab while connectors are selected and a Waveform tab while a waveform is edited (2.1) |
| Shapes panel | left: the symbol libraries and the symbol search |
| Drawing tabs | one tab per open drawing, above the canvas, while more than one drawing is open (2.11) |
| Canvas | the current page on a grey pasteboard, the grid and the rulers; the page tabs below it |
| Panels on the right | Inspector, Script Console, Assistant, WaveJSON Source and Schematic, each shown or hidden from the menus |
| Status bar | page, tool, selection, net, zoom, the drawing-aid toggles and messages |

Every button, menu entry and shortcut runs the same command, and every menu command is also in
the command palette. Commands that need a selection are greyed out without one; toggles show a
check mark (menus) or a highlight (buttons) while on.

## 2.1 The ribbon {#the-ribbon}

The ribbon under the menus holds the commands in tabs. Each tab shows titled groups of buttons;
hover a button to see its name and shortcut. *Search commands…* at the right end of the tabs opens
the command palette (2.4).

| Tab | Groups |
|---|---|
| Home | Clipboard (Paste, Cut, Copy, Format Painter); Tools (Pointer, Connector, Text, Rectangle, Ellipse, Diamond, Line, Polyline, Arc, Freeform); Font; Paragraph (text alignment and bullets); Shape Style (fill and line colour, line weight and pattern); Editing (Duplicate, Delete, Select All, Find…, Replace…) |
| Insert | Pages (Insert Page); Illustrations (Insert Picture…); Diagram Parts (Container, Callout); Data (Link Data to Shapes…, Refresh Linked Data, Data Graphics…, Show Data Graphics); Diagrams (Insert Waveform); Symbols (Shapes panel, Open Stencil…, Import KiCad Symbol Library…, Reload Symbol Libraries, Add to My Shapes…) |
| Design | Pages (Page Setup…, duplicate, delete, move and go to pages); Themes; Quick Styles; Symbol Style (IEC 60617, ANSI / IEEE 315) |
| Arrange | Group (Group, Ungroup); Layout (Layout Top to Bottom, Layout Left to Right); Operations (Union, Combine, Fragment, Intersect, Subtract); Order (Bring to Front, Send to Back, and in their menus Bring Forward, Send Backward); Align; Distribute; Rotate and Flip |
| Schematic | Wiring (Wire, Bus); Net Symbols; Check (Electrical Rules Check, Annotate, Clean Up Junctions, Line Jumps, Schematic Panel); Export (netlists, bill of materials) |
| View | Zoom (Fit on Screen, Zoom In and Out, Actual Size, Page Width, Zoom to Selection); Show (Grid, Rulers); Drawing Aids; Panels; Drawings (Next Drawing, Previous Drawing, Close Drawing); Window (Command Palette…, Collapse the Ribbon, Classic Toolbars); Help |
| Tools | Scripts (Script Console, Run Script…, Reload Startup Scripts); AI (Assistant, Let AI Agents Use DiagCraft) |

Two tabs show only when they apply, in the accent colour:

* **Connector**, while one or more connectors are selected: the routing style, Reset Route, Line
  Jumps, the line colour, weight and pattern, and the arrows at both ends.
* **Waveform**, while a waveform is being edited: it opens by itself and gives way to the tab you
  were on when you press *Done* ([chapter 7](07-waveforms.md)).

When the window is narrow, the groups at the right end first drop their labels and then fold into
one button each, which opens the group. The File commands are in the **File** menu; *Save*, *Undo*
and *Redo* also sit next to the menus, in the quick access bar.

**Collapse the ribbon** with a double click on a tab, with <kbd>Ctrl</kbd>+<kbd>F1</kbd> or from the
ribbon's context menu: only the tabs stay, and the same again brings the groups back.
**Classic Toolbars** (*View* menu or *View* tab) shows the toolbar and format bar of earlier
versions instead of the ribbon. DiagCraft remembers the tab shown and both choices.

| Command | Shortcut |
|---|---|
| New Drawing, Open…, Save, Save As… | <kbd>Ctrl</kbd>+<kbd>N</kbd>, <kbd>Ctrl</kbd>+<kbd>O</kbd>, <kbd>Ctrl</kbd>+<kbd>S</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> |
| Undo, Redo | <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>; a script run or an AI agent's message is one step |
| Cut, Copy, Paste | <kbd>Ctrl</kbd>+<kbd>X</kbd>, <kbd>C</kbd>, <kbd>V</kbd> ([3.4](03-drawing.md#clipboard)) |
| Delete | <kbd>Delete</kbd> / <kbd>Backspace</kbd> |
| Pointer, Connector, Text | <kbd>V</kbd>, <kbd>C</kbd>, <kbd>T</kbd> |
| Rectangle, Ellipse, Diamond | <kbd>R</kbd>, <kbd>E</kbd>, <kbd>D</kbd> ([3.1](03-drawing.md#shapes)) |
| Line, Polyline, Arc, Freeform | <kbd>Ctrl</kbd>+<kbd>6</kbd>, <kbd>4</kbd>, <kbd>7</kbd>, <kbd>5</kbd> ([3.12](03-drawing.md#drawing-tools)) |
| Group, Ungroup | <kbd>Ctrl</kbd>+<kbd>G</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> ([3.5](03-drawing.md#groups)) |
| Bring to Front, Send to Back | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> |
| Rotate Right 90°, Flip Horizontal | <kbd>Ctrl</kbd>+<kbd>R</kbd>, <kbd>Ctrl</kbd>+<kbd>H</kbd> |
| Collapse the Ribbon | <kbd>Ctrl</kbd>+<kbd>F1</kbd> |
| Search commands… | <kbd>Ctrl</kbd>+<kbd>K</kbd> (2.4) |

## 2.2 Format controls {#the-format-bar}

The format controls of the *Home* tab (Font, Paragraph, Shape Style) and of the *Connector* tab show the format of the **first selected shape** and applies a change to the
**whole selection**, one undo step per change. While you drag in a colour picker the drawing shows
the colour live; it becomes one step when you let go. In *Shape Style*, the two colour wells are
labelled *Fill* and *Line*; resting the pointer on any well or list names what it sets.

| Control | Shortcut | Values |
|---|---|---|
| Font | — | the installed font families; *Default font* uses the application font |
| Font size | — | 6 to 72 pt |
| Bold, Italic, Underline | <kbd>Ctrl</kbd>+<kbd>B</kbd>, <kbd>I</kbd>, <kbd>U</kbd> | toggles |
| Text Color | — | colour picker |
| Align Text Left, Center Text, Align Text Right, Justify Text | — | horizontal alignment |
| Align Text Top, Middle, Bottom | — | vertical position of the text in the shape |
| Bullets | — | a bullet in front of every paragraph |
| Fill Color | — | colour picker (not for lines and connectors) |
| Line Color | — | colour picker |
| Line weight | — | 0.10, 0.18, 0.25, 0.35, 0.50, 0.70, 1.00, 1.40, 2.00 mm |
| Line pattern | — | None, Solid, Dashed, Dotted, Dash dot, Dash dot dot, Long dash |
| Begin arrow, End arrow | — | lines and connectors: None, Filled triangle, Wide filled triangle, Open arrow, Open triangle, Filled circle, Open circle, Filled diamond, Open diamond |

The text commands are also in the **Format** menu.

## 2.3 Menus {#menus}

| Menu | Commands |
|---|---|
| File | New Drawing, New from Template, Open…, Open Recent, Save, Save As…, Save as Template…, Save as Stencil…, Export…, Print…, Print Preview…, Close Drawing |
| Edit | Undo, Redo; Cut, Copy, Paste, Duplicate, Delete; Select All, Find…, Replace…, Format Painter |
| Arrange | Group, Ungroup; Layout Top to Bottom, Layout Left to Right; Union, Combine, Fragment, Intersect, Subtract; Bring to Front, Bring Forward, Send Backward, Send to Back; Align Left / Center / Right / Top / Middle / Bottom, Distribute Horizontally / Vertically; Rotate Right 90°, Rotate Left 90°, Flip Horizontal, Flip Vertical; Reset Route, Right-Angle Connector, Straight Connector, Curved Connector |
| Page | Insert Page, Page Setup…, Duplicate Page, Delete Page, Background Page, Background; Move Page Left, Move Page Right; Previous Page, Next Page |
| Format | Bold, Italic, Underline; Align Text Left, Center Text, Align Text Right, Justify Text; Align Text Top, Align Text Middle, Align Text Bottom; Bullets |
| View | Fit on Screen, Zoom In, Zoom Out, Actual Size, Page Width, Zoom to Selection; Rulers, Grid, Snap to Grid, Glue, Auto Anchor Points, AutoConnect, Shapes, Inspector; Assistant, Command Palette…, Collapse the Ribbon, Classic Toolbars; Language |
| Tools | the twelve tools (Pointer, Rectangle, Ellipse, Diamond, Text, Connector, Line, Polyline, Arc, Freeform, Wire, Bus); Symbol Style: IEC 60617, Symbol Style: ANSI / IEEE 315, Import KiCad Symbol Library…, Open Stencil…, Add to My Shapes…, Reload Symbol Libraries; Script Console, Run Script…, Reload Startup Scripts; Let AI Agents Use DiagCraft |
| Schematic | Wire, Bus; Place Net Label, Place Ground, Place VCC, Place No-Connect, Place Bus Entry, Place Junction; Annotate (Keep Existing), Annotate (Renumber All), Electrical Rules Check, Clean Up Junctions, Line Jumps, Schematic Panel; Insert Waveform, WaveJSON Source; Export Netlist (KiCad)…, Export Netlist (SPICE)…, Export Netlist (CSV)…, Export Bill of Materials… |
| Help | User Manual, Command Palette… |

**Language.** *View → Language* shows the interface in English or Italian. *Automatic*, the
default, follows the language of the system. The change is immediate and DiagCraft remembers it.

Every command with its shortcut is listed in [11.1](11-reference.md#keyboard-shortcuts).

## 2.4 Command palette

<kbd>Ctrl</kbd>+<kbd>K</kbd> (or a click on *Search commands…* at the right end of the ribbon) opens a search over
every menu command and every command that a script registered. Type part of a command's name; the
search tolerates typos and knows common synonyms. Use the arrow keys to pick an entry,
<kbd>Enter</kbd> to run it and <kbd>Esc</kbd> to close the palette. Entries show the menu they
belong to (script commands are listed under *Scripts*) and their shortcut.

## 2.5 Shapes panel

The Shapes panel (<kbd>F2</kbd>, *View → Shapes*) lists every library with its categories as
groups of tiles with a thumbnail of each symbol. Click a group header to open or close it.

| To… | Do |
|---|---|
| place a symbol where you want it | drag its tile onto the canvas |
| place it in the middle of the view | double-click the tile, or select it and press <kbd>Enter</kbd> |
| set the parameters of a parametric symbol | right-click the tile → *Place with Parameters…* |
| find a symbol | type in *Search symbols*: names, keywords, categories and synonyms are searched, best matches first |

Thumbnails are drawn in the drawing's symbol style (IEC or ANSI, [5.3](05-libraries.md#iec-and-ansi)).
See [chapter 5](05-libraries.md) for the libraries themselves.

## 2.6 Panels

| Panel | Opens with | Purpose |
|---|---|---|
| **Shapes** | <kbd>F2</kbd>, *View → Shapes* | libraries and search (2.5) |
| **Inspector** | <kbd>F3</kbd>, *View → Inspector* | properties of the selection or the page (2.7) |
| **Script Console** | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>J</kbd>, *Tools → Script Console* | run Rhai code and see script output ([chapter 9](09-scripting.md)) |
| **Assistant** | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd>, *View → Assistant* | chat with an AI agent that edits the drawing ([chapter 10](10-ai-agents.md)) |
| **WaveJSON Source** | *Schematic → WaveJSON Source* | the text of the selected waveform ([7.5](07-waveforms.md#wavejson-source)) |
| **Schematic** | *Schematic → Schematic Panel*; opens with *Electrical Rules Check* | nets and ERC findings ([chapter 6](06-schematic.md)) |

Each command toggles its panel: run it again to hide the panel.

## 2.7 Inspector {#inspector}

The Inspector (<kbd>F3</kbd>) shows the properties of what is selected. Every value you type is
one undo step; colours picked in a colour picker show live and land as one step.

**Nothing selected:** the page. Its *Name* field renames the page (a double click on a page tab
puts the cursor there).

*Layers* lists the page's layers: named sets of shapes that are shown, printed or locked together.
Each row holds the layer's name (type to rename it), then three toggles: the eye shows or hides the
layer's shapes, the sheet lets them print or leaves them out of prints and exports, the padlock
locks them (they stay visible but cannot be selected). The bin removes the layer; its shapes stay
on the page. Type a name in *New layer* and press <kbd>Enter</kbd> to add one. A shape on no layer
is always shown and selectable; a shape on several layers (from a VSDX file) is shown while any of
them is visible. Layers are kept in both the native file and VSDX files (the page's `Layer` section
and each shape's `LayerMember` cell).

**One shape:** the header names its kind (*Rectangle*, *Path*, *Group*, *Connector*, …), followed by:

| Section | Fields |
|---|---|
| Size & Position | **X**, **Y** (the centre, mm), **W**, **H** (mm) and **Angle** (degrees). Not shown for connectors |
| Layer | the layer the shape is on (*None* for none); picking one puts the shape on it. Shown when the page has layers, also for several shapes |
| Shape Data | the shape's data fields (`Prop.*` cells: *Reference*, *Value*, then the others by name), each editable; the bin beside a field removes it, and *New field* adds one: type its name and press <kbd>Enter</kbd> (spaces become underscores) |
| Hyperlink | the shape's link (an address — a web page or a file — and a description, kept in the `Hyperlink` section of a VSDX file); type an address to add one; the open button follows it and the bin removes it. A shape with a link also offers *Open Hyperlink* in its right-click menu |
| Comment | a note on the shape, several lines; it is kept in the shape's `Comment` cell (the screen tip of a VSDX file). Shapes with a comment carry a small yellow mark at their top right corner, and resting the pointer on a shape shows its comment and hyperlink as a tip |
| Fill | **Show** (fill on or off), **Pattern**, **Colour** and **Transparency (%)** (a slider from 0 to 100 with the value beside it; dragging shows it live, and you can type the value too). A pattern other than *Solid* draws lines, grids or dots in the colour over a **Background** colour: horizontal, vertical and diagonal lines and grids, each fine, wide or dense, and three sizes of dots; the pattern keeps to the page, so neighbouring shapes line up, and `.vsdx` files keep it as their `FillPattern` (2 to 24; older drawings' patterns 25 to 40 are read as gradients). **Gradient** blends the colour into an **End Colour**, **Linear** at an **Angle (°)** (0 = left to right, 90 = top to bottom, turning with the shape) or **Radial** from the centre outwards. Gradients are drawn on the canvas and in PDF, SVG and PNG, and kept in `.vsdx` files. Not shown for lines and connectors |
| Shadow | **Show** a drop shadow 2 mm right and down of the shape, its **Colour** and **Transparency (%)**. Not shown for lines and connectors |
| Line | **Pattern**, **Colour**, **Weight** (mm), **Transparency (%)**; for lines and connectors also the **Begin** and **End** arrows |
| Text | **Colour** and **Size (pt)** |
| Protection | check boxes that protect the shape from changes, the Protection cells of a VSDX file: **Width**, **Height**, **Aspect ratio**, **X position**, **Y position**, **Rotation and flips**, **Text**, **Format**, **Selection** and **Deletion**. Each change is one undo step; see [3.13](03-drawing.md#protection) for what each one does |

You can drag a field's label sideways to change its value by scrubbing.

**Several shapes:** the header reads *n shapes*; the Fill, Line and Text sections show the first
shape's values and a change applies to every selected shape. *Protection* shows a dash in a box
where the selected shapes differ; a click sets that lock for all of them.

### Linking data to shapes {#link-data}

*Insert → Link Data to Shapes…* (also in the *Tools* menu and the command palette) reads a table
and copies its rows into the shape data of the shapes they describe: an Excel workbook (`.xlsx`,
`.xlsm`, `.xlsb`; its first sheet) or delimited text (`.csv`, `.tsv`, `.txt`; comma, semicolon or
tab, found from the text). The first row names the columns.

* A row describes a shape when its value in the **key column** equals the shape's text, its
  *Reference*, or its data field named like that column (case and surrounding spaces ignored).
  The key column is found for you: the one whose values describe the most shapes.
* Every column becomes a data field named after it (spaces become underscores), the key column
  included; numbers written plainly are stored as numbers. Empty cells leave a field as it is.
* It acts on the selected shapes, or on the whole page when nothing is selected, in one step
  *Undo* takes back.
* The status bar says how many rows were linked, to how many shapes, by which column, and how
  many rows matched no shape.

**Refreshing.** The page remembers the table it was linked from: the file, the sheet read, the
key column and the shapes it was linked to (the selection at the time, or the whole page). The
link is saved with the drawing, in `.diagcraft` files and in VSDX files (as DiagCraft's own page
data, which other programs ignore). Linking the same table again replaces the link.

*Insert → Refresh Linked Data* (also in the *Tools* menu and the command palette) reads every
linked table of the drawing again, on every page, and copies its rows into the same shapes by the
same key column, in one step *Undo* takes back. The status bar says how many shapes changed. When
a table cannot be read (moved, renamed, deleted, or the sheet is gone), a message names the file
and nothing changes. The command is enabled only when a page has linked data.

### Data graphics {#data-graphics}

Data graphics show the shapes' data on the drawing. They belong to the page and apply to every
shape of the page that has the field they name; the shapes themselves are not changed. They show
on the canvas, in print, and in PDF, SVG, PNG, JPEG and web page exports.

*Insert → Data Graphics…* lists the page's data graphics. Type a shape data field in **Field**
and press **Add**, or pick an item and press **Edit** or **Delete**; the note under the list
names the fields the page's shapes have. Each item shows one field one way (**Show as**):

| Show as | What it draws | Settings |
|---|---|---|
| Text | the value as a small label under the shape | *Label with the field name*: `Field: value` |
| Color by value | the shape's fill in a colour chosen by the value | *Colours by value*: `Up=#2e9e44; Down=#d93025` (case ignored); left empty, numbers are coloured between *Colour at the minimum* and *Colour at the maximum* over *Minimum*..*Maximum* |
| Data bar | a small bar under the shape, filled as far as the number lies between *Minimum* and *Maximum* | *Colour at the maximum, bar colour* |
| Icon | a coloured dot at the shape's top right corner | below the *First threshold* the first colour, below the *Second threshold* the second, else the third |

Labels and bars stack under the shape in the order of the list; icons line up leftwards from the
top right corner. A colour by value paints over the shape's own fill: turning the data graphics
off, or deleting the item, shows the shape's fill again. Shapes without the field, or whose value
is not a number where one is needed, draw as they are.

*Insert → Show Data Graphics* shows or hides the page's data graphics without deleting them.
Every change is one step *Undo* takes back. Data graphics are saved with the drawing, in
`.diagcraft` files and in VSDX files (as DiagCraft's own page data: other programs do not draw
them).

## 2.8 Canvas navigation {#canvas-navigation}

| Action | Mouse / keys |
|---|---|
| Scroll vertically / horizontally | mouse wheel / <kbd>Shift</kbd>+wheel; two-finger pan on a touchpad |
| Zoom at the cursor | <kbd>Ctrl</kbd>+wheel, or pinch on a touchpad |
| Pan | hold <kbd>Space</kbd> and drag |
| Zoom in / out | <kbd>Ctrl</kbd>+<kbd>=</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> (*View → Zoom In / Zoom Out*) |
| Show the whole page | <kbd>Ctrl</kbd>+<kbd>0</kbd> (*View → Fit on Screen*) |
| Show the page at its real size (100 %) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd> (*View → Actual Size*) |
| Fit the page's width | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd> (*View → Page Width*) |
| Fit the selection | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>3</kbd> (*View → Zoom to Selection*) |
| Previous / next page | <kbd>Ctrl</kbd>+<kbd>Page Up</kbd> / <kbd>Ctrl</kbd>+<kbd>Page Down</kbd> |

A new or opened drawing is shown whole. The status bar shows the zoom as a percentage, where 100 %
is the page at its real size.

**Rulers.** The rulers along the top and left edges are in millimetres and follow the zoom and
scrolling. *View → Rulers* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>) shows or hides them.

## 2.9 Status bar {#status-bar}

From left to right:

* *Page n of m: name*;
* the current tool (*Waveform* while a waveform is edited);
* the selection (*No selection*, *n selected*);
* in a schematic, the net of the selected wire or port ([6.3](06-schematic.md#net-highlight));
* the zoom;
* the **drawing-aid toggles**: Grid, Snap to Grid, Snap to Shapes, Rulers, Glue, Auto Anchor Points and
  AutoConnect (also in the View menu);
* the last message: what a command did, import warnings, hints;
* while AI agents may connect, *Agents: on, port n* ([chapter 10](10-ai-agents.md)).

| Toggle | Default | What it does |
|---|---|---|
| Grid | on | shows the 5 mm grid over the page ([3.9](03-drawing.md#grid-and-snapping)) |
| Snap to Grid | on | moves, resizes, new shapes and placed symbols snap to the grid |
| Rulers | on | shows the rulers |
| Glue | on | off: connector ends never glue ([chapter 4](04-connectors.md)) |
| Auto Anchor Points | on | corners and side midpoints of plain shapes become glue targets ([4.3](04-connectors.md#auto-anchor-points)) |
| AutoConnect | on | blue arrows around the shape under the pointer ([4.1.1](04-connectors.md#autoconnect)) |

## 2.10 Pages tabs

The page tabs under the canvas list the pages of the drawing. Click a tab to show its page, drag it
to reorder the pages, click **+** to add a page, double-click a tab to rename the page. See
[3.7](03-drawing.md#pages).

## 2.11 Drawing tabs {#drawing-tabs}

A window holds several drawings. *New Drawing*, *New from Template*, *Open…*, *Open Recent* and
drawings dropped on the window each open a drawing in a new tab after the shown one; the others
stay open as they were, with their pages, zoom, selection and undo history. Only a new drawing
nothing was done to yet is replaced by the next drawing you open, so the window does not fill
with empty tabs.

While more than one drawing is open, the **drawing tabs** above the canvas list them; a tab shows
`*` after the name while its drawing has unsaved changes, and its full path as a tooltip. Click a
tab to show its drawing, drag it to reorder, click its **×** (or middle-click it) to close the
drawing, click **+** for a new drawing. <kbd>Ctrl</kbd>+<kbd>Tab</kbd> and
<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> show the next and the previous drawing (also in the ribbon's *View* tab, *Drawings* group).

*File → Close Drawing* (<kbd>Ctrl</kbd>+<kbd>W</kbd>) closes the shown drawing, asking first
whether to save its changes; closing the last drawing leaves a new, empty one. Closing the window
asks in turn about every drawing with unsaved changes, showing each one as it asks; *Cancel*
keeps the window open.

## 2.12 Autosave and crash recovery {#autosave}

While a drawing has unsaved changes, DiagCraft writes a **recovery copy** of it every minute, also
for a new drawing that was never saved. Recovery copies are always in the native `.diagcraft`
format, whatever the drawing's own format, and live in the `Recovery` folder of DiagCraft's
settings folder ([11.4](11-reference.md#file-locations)).

Each open drawing has its own copy. A copy is deleted when you save or close its drawing, and when
you close the window normally. Only a crash or a killed process leaves it behind.

**Recovering.** At the next start, DiagCraft offers the copies that were left behind, newest first,
in a *Recover Unsaved Work* dialog that names the drawing, how long ago it was saved and where the
original file is:

| Choice | Effect |
|---|---|
| *Recover* | opens the copy as a drawing with unsaved changes, in a tab of its own; it keeps the name and location of its original file. The next copy is offered after it. |
| *Discard* | deletes the copy; with several copies, you can apply the choice to all of them |
| close the dialog | keeps the copies for the next start |
