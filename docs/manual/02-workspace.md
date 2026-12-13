# 2. The workspace

| Area | Content |
|---|---|
| Title bar | the drawing's name (a dot in front of it while there are unsaved changes) and the menu bar: File, Edit, Arrange, Page, Format, View, Tools, Schematic |
| Main toolbar | file, edit, tool and arrange buttons; *Search commands…* (the command palette) in the middle |
| Format bar | the second row: font, size, text style and alignment, colours, line and arrows. While a waveform is being edited, the waveform bar takes its place ([chapter 7](07-waveforms.md)) |
| Shapes panel | left: the symbol libraries and the symbol search |
| Canvas | the current page on a grey pasteboard, the grid and the rulers; the page tabs below it |
| Panels on the right | Inspector, Script Console, Assistant, WaveJSON Source and Schematic, each shown or hidden from the menus |
| Status bar | page, tool, selection, net, zoom, the drawing-aid toggles and messages |

Every button, menu entry and shortcut runs the same command, and every menu command is also in
the command palette. Commands that need a selection are greyed out without one; toggles show a
check mark (menus) or a highlight (buttons) while on.

## 2.1 The main toolbar {#the-main-toolbar}

Hover a button to see its name and shortcut.

| Button | Shortcut | What it does |
|---|---|---|
| New Drawing | <kbd>Ctrl</kbd>+<kbd>N</kbd> | a new drawing with one A4 landscape page (asks to save changes first) |
| Open… | <kbd>Ctrl</kbd>+<kbd>O</kbd> | opens a DiagCraft, lDiagrams or Visio file ([1.3](01-introduction.md#13-file-formats)) |
| Save | <kbd>Ctrl</kbd>+<kbd>S</kbd> | saves; *Save As…* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>) is in the File menu |
| Undo | <kbd>Ctrl</kbd>+<kbd>Z</kbd> | one step back; a script run or an AI agent's message is one step |
| Redo | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> | one step forward |
| Cut, Copy, Paste | <kbd>Ctrl</kbd>+<kbd>X</kbd>, <kbd>C</kbd>, <kbd>V</kbd> | the clipboard ([3.4](03-drawing.md#clipboard)) |
| Delete | <kbd>Delete</kbd> / <kbd>Backspace</kbd> | removes the selection |
| Pointer | <kbd>V</kbd> | select, move, resize, rotate, edit text and vertices |
| Connector | <kbd>C</kbd> | draws connectors ([chapter 4](04-connectors.md)) |
| Text | <kbd>T</kbd> | places a text block and opens it for typing |
| Rectangle, Ellipse, Diamond | <kbd>R</kbd>, <kbd>E</kbd>, <kbd>D</kbd> | basic shapes ([3.1](03-drawing.md#shapes)) |
| Line, Polyline, Arc, Freeform | <kbd>Ctrl</kbd>+<kbd>6</kbd>, <kbd>4</kbd>, <kbd>7</kbd>, <kbd>5</kbd> | drawing tools ([3.12](03-drawing.md#drawing-tools)) |
| Group, Ungroup | <kbd>Ctrl</kbd>+<kbd>G</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> | [3.5](03-drawing.md#groups) |
| Bring to Front, Send to Back | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> | stacking order |
| Rotate Right 90° | <kbd>Ctrl</kbd>+<kbd>R</kbd> | rotates the selection clockwise |
| Flip Horizontal | <kbd>Ctrl</kbd>+<kbd>H</kbd> | mirrors the selection left to right |
| Search commands… | <kbd>Ctrl</kbd>+<kbd>K</kbd> | the command palette (2.4) |

## 2.2 The Format bar {#the-format-bar}

The Format bar shows the format of the **first selected shape** and applies a change to the
**whole selection**, one undo step per change. While you drag in a colour picker the drawing shows
the colour live; it becomes one step when you let go.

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
| File | New Drawing, Open…, Save, Save As…, Export…, Print…, Print Preview… |
| Edit | Undo, Redo; Cut, Copy, Paste, Duplicate, Delete; Select All, Format Painter |
| Arrange | Group, Ungroup; Bring to Front, Bring Forward, Send Backward, Send to Back; Align Left / Center / Right / Top / Middle / Bottom, Distribute Horizontally / Vertically; Rotate Right 90°, Rotate Left 90°, Flip Horizontal, Flip Vertical; Reset Route, Right-Angle Connector, Straight Connector |
| Page | Insert Page, Duplicate Page, Delete Page; Move Page Left, Move Page Right; Previous Page, Next Page |
| Format | Bold, Italic, Underline; Align Text Left, Center Text, Align Text Right, Justify Text; Align Text Top, Align Text Middle, Align Text Bottom; Bullets |
| View | Fit on Screen, Zoom In, Zoom Out; Rulers, Grid, Snap to Grid, Glue, Auto Anchor Points, AutoConnect, Shapes, Inspector; Assistant, Command Palette…; Language |
| Tools | the twelve tools (Pointer, Rectangle, Ellipse, Diamond, Text, Connector, Line, Polyline, Arc, Freeform, Wire, Bus); Symbol Style: IEC 60617, Symbol Style: ANSI / IEEE 315, Import KiCad Symbol Library…, Open Stencil…, Reload Symbol Libraries; Script Console, Run Script…, Reload Startup Scripts; Let AI Agents Use DiagCraft |
| Schematic | Wire, Bus; Place Net Label, Place Ground, Place VCC, Place No-Connect, Place Bus Entry, Place Junction; Annotate (Keep Existing), Annotate (Renumber All), Electrical Rules Check, Clean Up Junctions, Line Jumps, Schematic Panel; Insert Waveform, WaveJSON Source; Export Netlist (KiCad)…, Export Netlist (SPICE)…, Export Netlist (CSV)…, Export Bill of Materials… |
| Help | User Manual, Command Palette… |

**Language.** *View → Language* shows the interface in English or Italian. *Automatic*, the
default, follows the language of the system. The change is immediate and DiagCraft remembers it.

Every command with its shortcut is listed in [11.1](11-reference.md#keyboard-shortcuts).

## 2.4 Command palette

<kbd>Ctrl</kbd>+<kbd>K</kbd> (or a click on *Search commands…* in the toolbar) opens a search over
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

**One shape:** the header names its kind (*Rectangle*, *Path*, *Group*, *Connector*, …), followed by:

| Section | Fields |
|---|---|
| Size & Position | **X**, **Y** (the centre, mm), **W**, **H** (mm) and **Angle** (degrees). Not shown for connectors |
| Fill | **Show** (fill on or off) and **Colour**. Not shown for lines and connectors |
| Line | **Pattern**, **Colour**, **Weight** (mm); for lines and connectors also the **Begin** and **End** arrows |
| Text | **Colour** and **Size (pt)** |

You can drag a field's label sideways to change its value by scrubbing.

**Several shapes:** the header reads *n shapes*; the Fill, Line and Text sections show the first
shape's values and a change applies to every selected shape.

## 2.8 Canvas navigation {#canvas-navigation}

| Action | Mouse / keys |
|---|---|
| Scroll vertically / horizontally | mouse wheel / <kbd>Shift</kbd>+wheel; two-finger pan on a touchpad |
| Zoom at the cursor | <kbd>Ctrl</kbd>+wheel, or pinch on a touchpad |
| Pan | hold <kbd>Space</kbd> and drag |
| Zoom in / out | <kbd>Ctrl</kbd>+<kbd>=</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> (*View → Zoom In / Zoom Out*) |
| Show the whole page | <kbd>Ctrl</kbd>+<kbd>0</kbd> (*View → Fit on Screen*) |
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
* the **drawing-aid toggles**: Grid, Snap to Grid, Rulers, Glue, Auto Anchor Points and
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

## 2.11 Autosave and crash recovery {#autosave}

While a drawing has unsaved changes, DiagCraft writes a **recovery copy** of it every minute, also
for a new drawing that was never saved. Recovery copies are always in the native `.diagcraft`
format, whatever the drawing's own format, and live in the `Recovery` folder of DiagCraft's
settings folder ([11.4](11-reference.md#file-locations)).

The copy is deleted when you save the drawing, when you start or open another drawing, and when you
close the window normally. Only a crash or a killed process leaves it behind.

**Recovering.** At the next start, DiagCraft offers the copies that were left behind, newest first,
in a *Recover Unsaved Work* dialog that names the drawing, how long ago it was saved and where the
original file is:

| Choice | Effect |
|---|---|
| *Recover* | opens the copy as a drawing with unsaved changes; it keeps the name and location of its original file. Other copies wait for the next start. |
| *Discard* | deletes the copy; with several copies, you can apply the choice to all of them |
| close the dialog | keeps the copies for the next start |
