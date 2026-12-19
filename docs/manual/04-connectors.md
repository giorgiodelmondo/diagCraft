# 4. Connectors and routing

A connector is a line whose two ends are **endpoints**. Each endpoint is either glued to a shape or
free. The **router** computes the path between the two ends: you never draw the bends of a
connector yourself, but you can move its segments by hand ([4.5.1](#moving-segments)).

## 4.1 Drawing a connector

1. Press <kbd>C</kbd> (Connector tool).
2. Press the mouse on the start: a shape's outline, a connection point, an anchor point, or empty
   canvas for a free end.
3. Drag to the end and release. While you drag, the shape under the cursor highlights its outline
   and a dot shows exactly where the end will glue.

New connectors are right-angle connectors with a filled arrow head at the end. The tool stays active
for the next connector; press <kbd>V</kbd> or <kbd>Esc</kbd> to return to the Pointer.

| Modifier | Effect |
|---|---|
| none | glue to a connection point, else to an anchor point, else to the nearest point of the outline, snapped to the corners and side midpoints of the shape's box when close to them |
| <kbd>Shift</kbd> | **dynamic** glue instead of a fixed point of the outline (connection points stay connection points) |
| <kbd>Alt</kbd> | no snapping: the exact point of the outline under the cursor |
| *Glue* toggle off | ends are never glued (free) |

**Re-gluing.** With the Pointer, drag an end of a connector onto another point, shape or empty
space; the same modifiers apply. The ends of a selected connector show as round handles, filled
when the end is glued. You can drag an end without selecting its connector first.

### 4.1.1 AutoConnect {#autoconnect}

With the Pointer, hovering a shape shows four small blue **AutoConnect arrows** just outside its
sides. *View → AutoConnect* turns them on or off (on by default).

| Gesture on an arrow | Result |
|---|---|
| click | if another shape lies in that direction, aligned with this one and at most 80 mm away, the nearest one is connected. Otherwise a **copy** of the shape (same size and style, without its text) is placed 20 mm away in that direction (further out if the place is taken) and connected |
| drag | draws a connector from the shape to wherever you release it |

AutoConnect connectors use dynamic glue at both ends, and the shape connected to becomes the
selection, so repeated clicks build a chain. Each gesture is one undo step.

Arrows are not shown for connectors, text shapes, members of a group, schematic junctions and
symbols with electrical pins (wire those with the Wire tool, [chapter 6](06-schematic.md)).

### 4.1.2 Dropping a shape on a connector {#split-connector}

Move a shape that has no connections yet **onto an existing connector**: while you drag, the
connector under the shape is highlighted; on release, *A → B* becomes *A → shape* and *shape → B*.

* Both parts keep the line style, colour, weight, arrow heads and route style of the original. The
  first part keeps the original's text. The ends at the dropped shape are dynamic; the far ends keep
  their glue. Moved segments of the original are discarded.
* The move and the split are one undo step.
* Text shapes, group members and <kbd>Ctrl</kbd>+drag copies do not split connectors.

## 4.2 Glue modes {#glue-modes}

| Mode | Behaviour | Created by |
|---|---|---|
| **Pinned** | attached to a connection point (a symbol pin, a VSDX connection point); the route leaves in the pin's direction | dropping an end on a connection point |
| **Perimeter** | a fixed point **anywhere on the outline**, also on rotated and curved shapes; it keeps its relative position when the shape is resized | dropping an end on a shape's outline (the default); anchor points |
| **Dynamic** | glued to the shape as a whole; the router chooses the side and the point each time | <kbd>Shift</kbd> while gluing; AutoConnect |
| **Free** | not attached | dropping an end on empty canvas |

Library symbols with electrical pins accept **only** pinned glue, so that every connection is one
the netlist can see. Plain shapes accept every mode.

## 4.3 Auto anchor points {#auto-anchor-points}

Shapes without connection points of their own (rectangles, ellipses, diamonds, drawn shapes) offer
**automatic anchor points** while *View → Auto Anchor Points* is on (the default): for example the
four corners and four side midpoints of a rectangle. The Connector tool snaps to them first.
Gluing to an anchor creates ordinary perimeter glue at that point, so nothing extra is stored in
the file.

## 4.4 Connection points

Library symbols and VSDX masters carry explicit connection points. Symbol pins have a number, a
name, an electrical type (passive, input, output, bidirectional, tri-state, power in, power out,
open collector, open emitter, no-connect, unspecified) and the direction in which a wire leaves
them.

## 4.5 The router

The router draws **right-angle** routes around shapes:

* It looks for a short route with few bends and few crossings of other connectors.
* Routes keep clear of shapes and leave a shape at right angles to its side, or in the direction of
  the pin they are glued to.
* **Stable routes:** when you move a shape, only the connectors that need it are routed again;
  unrelated connectors stay where they are.
* **Channel separation:** parallel segments that share a channel are spread 2 mm apart.
* **Line jumps:** where two connectors cross, one of them gets a small arc (1.2 mm radius), as is
  usual in electrical drawings. *Schematic → Line Jumps* turns them off and on.
* **Straight connectors:** *Arrange → Straight Connector* draws the selected connectors as direct
  lines; *Arrange → Right-Angle Connector* routes them with right angles again.
* **Curved connectors:** *Arrange → Curved Connector* routes the selected connectors like right-angle
  ones but draws them as a smooth curve, which leaves and enters each shape along the end segment and
  passes through the middle of every inner segment. The segments can still be dragged. In VSDX files
  the style is the curved line route (`ConLineRouteExt` = 2).

### 4.5.1 Moving segments by hand {#moving-segments}

A selected right-angle connector shows a small diamond handle at the middle of each segment that is
long enough to grab. Drag a handle to move that segment:

* a horizontal segment moves only up and down, a vertical one only left and right; the position
  snaps to the grid;
* the neighbouring segments stretch so the route stays at right angles, and the glued ends stay
  where they are; dragging an end segment inserts the jog needed next to its end;
* <kbd>Esc</kbd> during the drag puts the route back; every drag is one undo step.

The connector then keeps that **manual route**: when an attached shape moves, the segments you
placed stay where you put them and only the end parts follow the shape. *Arrange → Reset Route*
forgets the manual route, so the connector is routed automatically again.

## 4.6 Connector labels {#connector-labels}

A connector's text is drawn on its route:

* centred on the **longest segment** of the route, over a background in the page colour so the
  line does not run through the text;
* slid along the route when that spot is covered by a shape;
* placed again whenever the route changes, on the canvas, in printouts and in exports.

Connector text is set from scripts (`c.text = "…"`, [chapter 9](09-scripting.md)), by AI agents,
or comes with an imported VSDX drawing.

## 4.7 Connectors in scripts

Glued connectors form a directed graph, from the begin end to the end end. Scripts can follow it
with `shape.outgoing()`, `incoming()`, `neighbors()`, `downstream()` and `upstream()`
([9.3](09-scripting.md#object-model)). Draw connectors in the direction of the flow when scripts
depend on it.
