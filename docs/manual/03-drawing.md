# 3. Drawing

## 3.1 Shapes {#shapes}

| Shape | Tool / key | Default size | Notes |
|---|---|---|---|
| Rectangle | <kbd>R</kbd> | 30 × 20 mm | process step, block |
| Ellipse | <kbd>E</kbd> | 24 × 24 mm | |
| Diamond | <kbd>D</kbd> | 30 × 20 mm | decision |
| Text | <kbd>T</kbd> | 30 × 10 mm | no fill, no line; opens for typing at once |
| Connector | <kbd>C</kbd> | — | [chapter 4](04-connectors.md) |
| Line, Polyline, Arc, Freeform | <kbd>Ctrl</kbd>+<kbd>6</kbd>, <kbd>4</kbd>, <kbd>7</kbd>, <kbd>5</kbd> | drawn | [3.12](#drawing-tools) |
| Library symbol | Shapes panel | the symbol's box | [chapter 5](05-libraries.md) |
| Waveform | *Schematic → Insert Waveform* | its natural size | [chapter 7](07-waveforms.md) |
| Group | <kbd>Ctrl</kbd>+<kbd>G</kbd> | box of its members | [3.5](#groups) |

With the Rectangle, Ellipse, Diamond or Text tool, **click** on the page to place a shape of the
default size centred on the click, or **drag** to draw it at the size you want. Positions snap to
the grid while *Snap to Grid* is on (hold <kbd>Alt</kbd> for a free position). The tool stays
active, so you can place several shapes in a row; press <kbd>Esc</kbd> or <kbd>V</kbd> to return to
the Pointer.

The **General Shapes** library in the Shapes panel has many more ready-made shapes: flowchart
symbols, basic shapes, block arrows, containers and callouts.

**Pictures.** *Tools → Insert Picture…* (or *Insert → Picture* in the ribbon) puts a PNG, JPEG, GIF,
BMP, WebP or TIFF picture in the middle of the view, at 96 dots per inch but no larger than half the
view; dropping a picture file on the window does the same. A picture is a shape like any other: move,
resize, rotate, flip, group, put it on a layer or give it a line. Pictures are saved inside the
drawing, in both the native file and VSDX files (where pictures from other editors open too), and
they print and export to PDF, SVG and PNG. Pictures a file holds in a format DiagCraft cannot draw
(EMF and WMF metafiles, SVG) show as a crossed grey box and are kept as they are.

## 3.2 Selecting, moving, resizing, rotating

| Action | How |
|---|---|
| Select | click a shape or a connector (a click on a group member selects the group, 3.5) |
| Add to or remove from the selection | <kbd>Shift</kbd>+click or <kbd>Ctrl</kbd>+click |
| Select with a rectangle | drag on empty canvas: the shapes completely inside are selected (with <kbd>Shift</kbd> or <kbd>Ctrl</kbd>: added) |
| Select all | <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| Move | drag the selection; its centre snaps to the grid (<kbd>Alt</kbd>: free). Glued connectors follow and re-route. <kbd>Esc</kbd> during the drag puts everything back |
| Copy by dragging | <kbd>Ctrl</kbd>+drag ([3.4](#clipboard)) |
| Nudge | arrow keys: 1 mm; <kbd>Shift</kbd>+arrow: 0.1 mm |
| Resize | drag one of the handles around the selection; the moved sides snap to the grid (<kbd>Alt</kbd>: free); the smallest size is 1 mm |
| Rotate | drag the round rotation handle above the selection |
| Reshape | drag a yellow diamond control handle of the one selected shape (see below) |
| Rotate 90° | <kbd>Ctrl</kbd>+<kbd>R</kbd> (right), <kbd>Ctrl</kbd>+<kbd>L</kbd> (left) |
| Flip | <kbd>Ctrl</kbd>+<kbd>H</kbd> (horizontal), <kbd>Ctrl</kbd>+<kbd>J</kbd> (vertical) |
| Exact position, size and angle | Inspector → *Size & Position* (X and Y are the centre) |
| Delete | <kbd>Delete</kbd> or <kbd>Backspace</kbd>; connectors glued to a deleted shape stay, with free ends |
| Cancel | <kbd>Esc</kbd> cancels a drag, then leaves an entered group, then clears the selection |
| Context menu | right-click a shape (it is selected first, unless it already is) for Cut, Copy, Paste, Duplicate, Delete, Format Painter, Group, Ungroup, stacking order, rotate and flip, Zoom to Selection; right-click the empty page for Paste, Select All, zoom, Grid and Snap to Grid. <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key opens it for the selection |

Shapes can be protected from these changes one by one ([3.13](#protection)); a whole layer can
be locked against selection ([2.7](02-workspace.md#inspector)).

Every gesture and command is one undo step (<kbd>Ctrl</kbd>+<kbd>Z</kbd>, redo
<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>). The undo history lasts for the session and starts
over when another drawing is opened.

**Control handles.** Some shapes have yellow diamond handles of their own when they are the only
shape selected: the corner radius of the *Rounded Rectangle*, where the head of the *Right Arrow* and
*Left Arrow* starts and how thick their shaft is, the pointer of the *Rectangular Callout*, and the
handles of shapes from VSDX files (their Controls section). Dragging one reshapes the shape as you
go: the parts of the outline that depend on the handle follow it. Pointing at a handle shows what it
does, when the shape says so. The handle snaps to the grid (<kbd>Alt</kbd>: free), <kbd>Esc</kbd>
during the drag cancels, and the whole drag is one undo step. A control handle is reached before the
resize handles it may sit on.

A handle remembers how it follows a resize: some move in proportion to the shape, others keep their
distance from an edge or from the centre (a block arrow's head keeps its length); some move along
one direction only. Handles a shape hides (VSDX shapes with *NoCtlHandles* set, or rows marked
hidden) are not shown.

## 3.3 Text

**Editing in place.** Double-click a shape with the Pointer: a text field opens over the shape with
its text selected, so typing replaces it. <kbd>Enter</kbd> starts a new line;
<kbd>Ctrl</kbd>+<kbd>Enter</kbd> or a click elsewhere keeps the text (one undo step);
<kbd>Esc</kbd> drops the change. A new text block placed with the Text tool opens for typing right
away.

**Find and Replace.** *Edit → Find…* (<kbd>Ctrl</kbd>+<kbd>F</kbd>) selects the shapes whose
text holds what you type; with *All pages* it goes to the first page, from the shown one on, that
has any. *Edit → Replace…* replaces it everywhere on the page, or on every page, as one undo step.
Both can also look in the shapes' data values (*Search shape data too*) and tell upper and lower
case apart (*Match case*). The status bar says how many shapes were found or how many
replacements were made.

Groups and connectors have no text field of their own on the canvas. Connector text, which scripts
and AI agents can set, is drawn on the connector's route ([4.6](04-connectors.md#connector-labels)).

**Formatting.** Text formatting applies to the whole selection, one undo step per change, from the
the format controls of the ribbon's *Home* tab, the Format menu or the command palette:

| Setting | Where |
|---|---|
| Font family | Home tab |
| Size | Home tab, Inspector → *Text* |
| Bold, italic, underline | Home tab, Format menu, <kbd>Ctrl</kbd>+<kbd>B</kbd> / <kbd>I</kbd> / <kbd>U</kbd> |
| Colour | Home tab, Inspector → *Text* |
| Horizontal alignment: left, centre, right, justified | Home tab, Format menu |
| Vertical alignment: top, middle, bottom | Home tab, Format menu |
| Bullets | Home tab, Format menu |

Text is laid out inside the shape's text block (by default the shape's box), centred unless
formatted otherwise, and wraps at the block's width. The canvas, printing and export use the same
layout.

**Several formats in one shape.** While a shape's text is open for typing, Bold, Italic and
Underline (<kbd>Ctrl</kbd>+<kbd>B</kbd> / <kbd>I</kbd> / <kbd>U</kbd>, or the Home tab) apply to the
selected characters only: select a word and press <kbd>Ctrl</kbd>+<kbd>B</kbd> to make just that
word bold; pressed again over all-bold characters, it turns bold off. The rest of the text keeps the
shape's format, and the formatted parts keep theirs as you type around them (new characters take the
format of the one before them). Formatting the whole shape afterwards (with the shape selected, not
its text open) applies to the formatted parts too. Parts formatted apart are drawn on the canvas and
exported to PDF, SVG and PNG; they are read from and written to VSDX files, together with their own
colour and size.

## 3.4 Clipboard and duplicate {#clipboard}

| Command | Keys | Behaviour |
|---|---|---|
| Cut / Copy | <kbd>Ctrl</kbd>+<kbd>X</kbd> / <kbd>Ctrl</kbd>+<kbd>C</kbd> | the selected shapes go to the system clipboard; they paste into any page, into another drawing and into another DiagCraft window. Other applications receive the shapes' text |
| Paste | <kbd>Ctrl</kbd>+<kbd>V</kbd> | pastes the shapes; a repeated paste lands 5 mm further each time. What was copied in another application pastes too, in the middle of the view: picture files (PNG, JPEG, GIF, BMP, WebP, TIFF) copied in the file manager, a picture copied from a browser or an image editor, or text, which becomes a text shape sized to it |
| Duplicate | <kbd>Ctrl</kbd>+<kbd>D</kbd> | a copy 5 mm away; inside an entered group the copy stays a member |
| Copy by dragging | <kbd>Ctrl</kbd>+drag | the copy lands where you release the mouse |

**<kbd>Ctrl</kbd>+drag.** Hold <kbd>Ctrl</kbd> while dragging the selection: the originals stay
where they are and the copies follow the cursor (the cursor shows a copy sign). The state of
<kbd>Ctrl</kbd> when you release decides: released without <kbd>Ctrl</kbd>, the drag is a normal
move. <kbd>Esc</kbd> cancels. The drop is one undo step and selects the copies. A
<kbd>Ctrl</kbd>+click without moving still adds or removes the shape from the selection.

Connectors whose ends are both glued to copied shapes are copied along and glued to the copies.
Pasted shapes get new identities.

## 3.5 Groups {#groups}

*Arrange → Group* (<kbd>Ctrl</kbd>+<kbd>G</kbd>, needs two or more shapes) combines the selection
into a group; *Ungroup* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>) dissolves the selected
groups. Groups can be nested.

* A **click** selects the outermost group; moving, resizing, rotating, flipping, copying and
  deleting act on the whole group.
* A **second click** on a selected group, or a **double-click**, **enters** the group and selects
  the member under the pointer, which you can then edit on its own; the group's box follows the
  member edits. <kbd>Esc</kbd> leaves the group and selects it again.
* Connectors glue to the **members** of a group, never to the group's box.
* In `.vsdx` files groups are written and read as VSDX groups.

**Containers and callouts** (*Insert → Diagram Parts*, the *Tools* menu and the command palette):

* *Container* puts a box with a heading (*Container*, edit it like any text) behind the selected
  shapes, around them with a margin, or a 120 × 80 mm one in the middle of the view when nothing
  is selected. Moving the container moves the shapes that lie inside it; a shape moved on its own
  stays free, so dragging a shape out of the box takes it out of the container and dragging one
  in puts it in. Resizing the container leaves its shapes where they are. Unlike a group, the
  shapes inside stay ordinary shapes you click and edit directly.
* *Callout* (one shape selected) adds a note above and to the right of the shape, joined to it by
  a leader line glued at both ends. The note moves with its shape and can be moved on its own;
  the leader follows both.
* Containers and callouts are kept in `.diagcraft` files. In `.vsdx` files they are written as a
  box, a note and a glued line; a callout read back from `.vsdx` no longer moves with its shape.

**Themes and quick styles** (ribbon *Design* tab, and the command palette):

* A **theme** (*Classic*, *Slate*, *Forest*, *Sunset*, *Ocean*, *Mono*) is a pair of accent colours
  with a text and a connector colour. Choosing one recolours the whole drawing, every page: boxes,
  drawn shapes, containers and callouts take a pale fill and the line of the first accent, text
  the theme's text colour, connectors its connector colour. Library symbols, pictures and
  waveforms keep their own colours. The theme is kept with the drawing (its button shows checked)
  and *Undo* takes it back. New shapes are not themed until you apply a theme or a quick style.
* A **quick style** formats the selected shapes in the drawing's theme: *Subtle* (pale fill),
  *Moderate* (mid fill) or *Intense* (the accent itself, white text), on *Accent 1* or *Accent 2*.
  A quick style removes a gradient fill; shapes with no fill keep none.

## 3.6 Arrange: align, distribute, stacking order {#arrange}

| Command | Keys | Needs | Effect |
|---|---|---|---|
| Align Left / Center / Right | — | 2+ shapes | left edges / vertical centre lines / right edges to the bounding box of the selection |
| Align Top / Middle / Bottom | — | 2+ shapes | top edges / horizontal centre lines / bottom edges likewise |
| Distribute Horizontally / Vertically | — | 3+ shapes | equal gaps; the outermost shapes stay where they are |
| Bring to Front / Send to Back | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> | 1+ | top / bottom of the stacking order |
| Bring Forward / Send Backward | — | 1+ | one step up / down |

**Automatic layout** (*Arrange → Layout* on the ribbon, the *Arrange* menu and the command
palette): *Layout Top to Bottom* and *Layout Left to Right* arrange the shapes linked by glued
connectors in layers, each connector running from one layer to a later one where it can (loops are
turned around), with the order in each layer chosen to cut crossings and every layer centred on
one axis. It acts on the selected shapes, or on the whole page when fewer than two are selected;
the laid-out shapes keep the top-left corner of their bounds. Shapes no connector links (titles,
notes) are left where they are, so move them afterwards if they overlap. The connectors involved
lose their manual routes and route afresh. *Undo* restores the previous arrangement.

**Shape operations** (*Arrange → Operations* on the ribbon, the *Arrange* menu and the command
palette) combine the **areas** of two or more selected shapes into new drawn shapes (*Path*),
which replace them and become the selection. Connectors, lines and shapes inside groups do not
take part; connectors glued to the sources are unglued. Each result takes the line, fill, text
format, transparency, shadow and layer of the shape it comes from.

| Command | Result |
|---|---|
| Union | one shape covering every source, with the format of the front-most |
| Combine | one shape covering what an odd number of sources cover: overlaps become holes |
| Fragment | every non-overlapping piece as a shape of its own, each with the format of the front-most source covering it |
| Intersect | one shape covering only what every source covers |
| Subtract | the back-most source minus every source in front of it |

Curved outlines stay curves. In `.vsdx` files the results are written as ordinary geometry.

## 3.7 Pages {#pages}

| Task | How |
|---|---|
| Add a page | the **+** button right of the page tabs, or *Page → Insert Page*. New pages are A4 landscape (297 × 210 mm) and named *Page-n* |
| Size and orientation | *Page → Page Setup…* (also on the ribbon's Design tab): a paper size (A5 to A0, Letter, Legal, Tabloid) or a custom width and height, portrait or landscape, Auto Size on or off, for the shown page or for all pages. With Auto Size the size you choose is the tile the page grows by ([3.8](#auto-size-pages)) |
| Drawing scale and units | *Page Setup…* → *Drawing scale (1 : n)* and *Drawing units* (millimetres, centimetres, metres, inches, feet): at 1 : 100 in metres, 10 mm of paper read 1 m. The rulers and the Inspector's X, Y, W and H show and take drawing lengths; line weights and text sizes stay paper sizes. In `.vsdx` files the page is stored in drawing units with its *PageScale* and *DrawingScale*, and scaled files are read back at their scale |
| Duplicate | *Page → Duplicate Page* |
| Delete | *Page → Delete Page* (a drawing keeps at least one page) |
| Background pages | *Page → Background Page* (also on the ribbon's Design tab) makes the shown page a background: a title block, a frame or a logo drawn once. *Page → Background* picks the background a page is drawn on; its shapes show behind the page's own, in print and in exports, but can only be edited on the background page itself. A background can have a background of its own; a page inserted after another takes its background. `.vsdx` background pages are read and written as such |
| Rename | double-click the tab and type in the Inspector's *Name* field |
| Reorder | drag a tab, or *Page → Move Page Left / Right* |
| Go to another page | click its tab, or <kbd>Ctrl</kbd>+<kbd>Page Up</kbd> / <kbd>Ctrl</kbd>+<kbd>Page Down</kbd> |

All page operations are undoable.

## 3.8 Pages that grow with their content {#auto-size-pages}

Pages grow automatically: a page is always the smallest grid of whole **tiles** that holds its base
size (the tile, A4 landscape for new pages) and every shape, including symbol labels. Place a shape
beyond the right edge and the page grows by one tile to the right; move the content back and it
shrinks again. Content above or left of the page grows it upwards or to the left; the shapes
themselves never move.

The tile size of a page is set in *Page → Page Setup…*, where Auto Size can also be turned off
for a page of fixed size; scripts use `page.set_size(w, h)` ([chapter 9](09-scripting.md)). Pages imported from VSDX files keep the size and resize behaviour they had
there.

## 3.9 Grid and snapping {#grid-and-snapping}

**Grid.** The grid has a line every 5 mm, every fifth line darker (25 mm). When you zoom out, lines
closer than a few pixels are thinned out. *View → Grid* hides or shows it; *View → Grid Spacing*
(also the arrow beside *Grid* on the ribbon's View tab) sets the spacing to 1, 2, 5 or 10 mm, which
DiagCraft remembers.

**Snap to Grid** (*View → Snap to Grid*, on by default) snaps to the grid:

* a moved selection's centre;
* the sides of a shape being resized;
* new shapes, placed symbols and inserted waveforms, and the points of the drawing tools.

**Snap to Shapes** (*View → Snap to Shapes*, on by default) lines a moved selection up with the
other shapes on the page: when its left or right edge, its centre, or its top or bottom edge comes
within a few pixels of the same line of another shape, it snaps there and a dashed guide shows the
line it shares, across both shapes. Connectors are not snapped to.

Hold <kbd>Alt</kbd> while dragging or drawing to turn snapping off for that gesture. Schematic
wires snap to a 1 mm grid of their own ([6.2](06-schematic.md#wire-tool)).

## 3.10 Printing and export {#print-export}

| Command | Keys | Output |
|---|---|---|
| File → Print… | <kbd>Ctrl</kbd>+<kbd>P</kbd> | the print dialog |
| File → Print Preview… | — | the same dialog, opened for previewing the pages |
| File → Export… | <kbd>Ctrl</kbd>+<kbd>E</kbd> | PDF, SVG, PNG, JPEG or web page (HTML) files |

**Print.** The print dialog shows a preview of each page, one page per sheet, at the page's own
size; step through the pages with its pager. Choose the printer (or *Save as PDF*), copies,
collation, two-sided printing and grayscale, and in the *Pages* section:

* *Print*: **All pages** or **Current page**;
* *Shrink pages larger than the paper* (on by default): a page larger than the sheet is scaled down
  to fit; off, it prints at its real size;
* *Print at full size on several sheets* (tiling): each page prints at its real size, split over as
  many sheets of the chosen *Sheet* size (A5 to A0, Letter, Legal, Tabloid; *Landscape sheets* turns
  them) as it needs, row by row. Neighbouring sheets share the *Overlap* (10 mm by default, up to
  30 mm), so the prints can be trimmed and taped together. The preview's caption tells how many
  sheets the shown page takes. *Save as PDF* writes the sheets too.

The status bar reports when the job was sent to the printer.

**Export.** *File → Export…* first asks for the options, then for the file; the file's extension
chooses the format:

| Option | Effect |
|---|---|
| All pages | PDF and web page: one file with every page; SVG, PNG and JPEG: one file per page |
| Selected shapes only | only the selection (with group members) of the current page |
| PNG and JPEG resolution (dpi) | 36 to 1200 dpi, 200 by default; the JPEG file records it |
| Transparent background | no white page behind the drawing (not in JPEG, which has no transparency) |

A **web page** (`.html`) is one file to open in any browser or put on a website: the drawing's
name as its title, a list of the pages when there are several, and each page as a vector picture
that fits the window. Shapes with a hyperlink ([2.7](02-workspace.md#inspector)) are links you can click, in the
web page and in SVG files.

The grid, the selection and other on-screen aids never appear in printouts or exports.

## 3.11 Styles and the Format Painter

Fill colour, line colour, weight and pattern, arrow heads and text format are set for the whole
selection with the **format controls** ([2.2](02-workspace.md#the-format-bar)) and the **Inspector**
([2.7](02-workspace.md#inspector)).

**Format Painter** (*Edit → Format Painter*, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>):
select one shape and run the command; the status bar says *Format Painter: select the shapes to
format*. The next shapes you select take the source shape's format (fill, line and text).

## 3.12 Drawing tools and vertex editing {#drawing-tools}

The drawing tools are on the ribbon's *Home* tab, in the Tools menu and in the command palette. They stay
active after a shape is drawn; <kbd>Esc</kbd> (with nothing in progress) returns to the Pointer.
Points snap to the grid (<kbd>Alt</kbd>: free).

| Tool | Keys | How |
|---|---|---|
| Line | <kbd>Ctrl</kbd>+<kbd>6</kbd> | press at one end, drag, release at the other; <kbd>Shift</kbd> constrains to 45° steps |
| Polyline | <kbd>Ctrl</kbd>+<kbd>4</kbd> | click each vertex (<kbd>Shift</kbd>: 45° steps from the previous one); **double-click** or <kbd>Enter</kbd> finishes; <kbd>Backspace</kbd> removes the last point; <kbd>Esc</kbd> cancels. Clicking the **first point** again closes the shape into a filled polygon |
| Arc | <kbd>Ctrl</kbd>+<kbd>7</kbd> | drag from one end to the other: a quarter circle; hold <kbd>Ctrl</kbd> to bulge to the other side. Change the curvature afterwards with the bow handle |
| Freeform | <kbd>Ctrl</kbd>+<kbd>5</kbd> | press and draw freehand; the stroke is smoothed and simplified into a polyline |

Open lines have no fill; polygons get the default fill. Line colour, weight, pattern and arrow heads
apply, and arrow heads are drawn at the ends of open lines, polylines and arcs. Each drawn shape is
one undo step.

**Vertex editing.** Select a single drawn shape with the Pointer to see its vertices:

| Action | How |
|---|---|
| Move a vertex | drag its square handle (grid snapping, <kbd>Alt</kbd>: free); <kbd>Esc</kbd> during the drag cancels |
| Change an arc's curvature | drag the diamond bow handle on the arc |
| Add a vertex | <kbd>Ctrl</kbd>+click on a segment |
| Delete a vertex | point at the vertex (its handle lights up) and press <kbd>Delete</kbd> |

Open shapes (lines, polylines, arcs) show only their vertex handles; closed polygons also show the
resize handles. Every vertex gesture is one undo step.

## 3.13 Protecting shapes {#protection}

The *Protection* section of the Inspector ([2.7](02-workspace.md#inspector)) locks the selected
shapes against kinds of change. The locks are the shape's Protection cells (`LockWidth`,
`LockMoveX`, `LockDelete`, ...): they are kept in the native file and read from and written to VSDX
files, so shapes protected in a VSDX file arrive protected.

| Lock | What the shape refuses |
|---|---|
| Width, Height | resizes that change that side, by the handles, the Inspector or a multi-shape resize. With the height locked only the left and right handles are offered |
| Aspect ratio | resizes that change the proportions: only the corner handles are offered, and they keep the proportions |
| X position, Y position | moving along that axis, by dragging, nudging with the arrow keys, aligning, distributing or *Layout*: a shape locked in X still moves up and down. Resizing is not moving |
| Rotation and flips | the rotation handle (not shown), *Rotate*, *Flip* and a typed angle |
| Text | editing its text: a double click does not open the text field |
| Format | fill, line, shadow and text formatting, *Bold*, *Italic* and *Underline*, the Format Painter, quick styles and themes. Its place, size, text and locks can still change |
| Selection | clicks, rectangles and *Select All* pass it by. *Undo* takes back a lock just set; later, a script clears it with `set_cell("LockSelect", 0)` ([chapter 9](09-scripting.md)) |
| Deletion | *Delete* and *Cut* (a cut takes only the shapes that may be deleted) and shape operations that replace it. A group with a member that may not be deleted is not deleted either |

When several shapes are selected, the others still move, take the format or are deleted; a resize,
rotation or flip that would change a protected shape is refused for the whole selection. A lock on
a group protects the group as a whole and every member of it: a group locked in place does not
move, and neither do its members inside it. Copies made with *Duplicate*, <kbd>Ctrl</kbd>+drag or
the clipboard carry the locks with them.
