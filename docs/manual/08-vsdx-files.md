# 8. VSDX files

DiagCraft opens and saves VSDX drawings (`.vsdx`) and templates (`.vstx`), opens macro-enabled
drawings (`.vsdm`) and templates (`.vstm`), uses VSDX stencils (`.vssx`, `.vssm`) as symbol
libraries and saves shapes as stencils (`.vssx`). No
other program needs to be installed for this.

## 8.1 Opening a VSDX drawing

Use *File → Open…* (the file dialog has a *VSDX drawing* filter) or pass the file on the command
line. DiagCraft reads:

* **Pages**, including their size, and background pages with the pages drawn on them.
* **Masters** with inheritance: an instance takes everything it does not override from its master,
  including the shapes inside master groups.
* **Styles and themes**: line, fill and text styles and the document theme's colours.
* **Geometry** of every row type. NURBS curves and polylines are converted to drawable curves;
  old-style splines are approximated by straight segments.
* **Connection points, groups, text and text formatting.**
* **Connections**: glued connector ends stay glued.
* **Shape data and formulas**: formulas are kept in their original syntax and evaluated when the
  file is opened.
* **Protection**: the `LockWidth`, `LockHeight`, `LockAspect`, `LockMoveX`, `LockMoveY`,
  `LockRotate`, `LockTextEdit`, `LockFormat`, `LockSelect` and `LockDelete` cells of a shape (or of
  its master) protect it in DiagCraft as they do in VSDX editors ([3.13](03-drawing.md#protection)),
  and are written back when you save.
* **Control handles** (the Controls section): the yellow handles of a shape reshape it as in the
  application that made it ([3.2](03-drawing.md)); every cell of the section is kept and saved
  back, with the new positions after a drag.

What DiagCraft cannot show is not thrown away: it is kept with the drawing and written back when
you save as `.vsdx` again. This includes the parts of the file DiagCraft does not use, the cells and
sections it has no editor for, and **pictures** (DiagCraft keeps pictures and writes them back, but
does not display them).

### Warnings

When something could not be imported exactly, the status bar says so after opening, for example
`Opened plan.vsdx (3 warnings; first: Embedded OLE objects and ink are not supported yet and were skipped.)`. Typical
warnings:

* Glue to connectors or missing shapes is imported as unglued ends.
* Embedded OLE objects and ink are not supported and are skipped.
* Infinite lines and unknown geometry rows are skipped.

Macros in `.vsdm` files are never run.

## 8.2 Saving as a VSDX drawing

*File → Save As…* offers **VSDX drawing** (`.vsdx`) and **VSDX template** (`.vstx`) next to
**DiagCraft drawing** (`.diagcraft`). After that, *File → Save* keeps writing the same file. A
template holds the same content as a drawing; opening it (with *File → Open…* or by dropping it on
the window) starts a new, untitled drawing made from it, and the template stays unchanged. The command line converts as well:

```text
diagcraft-cli convert drawing.diagcraft drawing.vsdx
```

The written file contains:

* every page, shape, group, connector and its glue, and the text and formatting;
* shapes DiagCraft draws that have no direct equivalent in VSDX files (for example diamonds and
  text shapes) as ordinary geometry, tagged so that DiagCraft restores them exactly;
* DiagCraft's glue details (perimeter positions, pin glue) in extra user cells, so a re-opened file
  connects exactly as before;
* waveforms as drawn shapes plus their WaveJSON ([7.5](07-waveforms.md#waveforms-in-files));
* everything that was kept from an imported VSDX file.

The same drawing always produces the same file, byte for byte. If something could not be saved
(for example the macros of a `.vsdm` file), the status bar shows a warning after saving.

## 8.3 VSDX stencils

*Tools → Open Stencil…* adds the masters of a `.vssx` or `.vssm` stencil to the Shapes panel as a
library of its own. Placing a master copies its shapes onto the page. Opened stencils are not
remembered: they disappear when the libraries are reloaded or DiagCraft is closed
([5.6](05-libraries.md#vsdx-stencils)).

Opening a stencil with *File → Open…* gives an empty drawing, because a stencil has no pages.

## 8.4 Saving stencils {#saving-stencils}

*File → Save as Stencil…* writes the shapes of the shown page to a `.vssx` stencil, one master per
shape: a group becomes one master with its members, connectors are left out. A master is named
after the first line of the shape's text, else after the symbol it was placed from, else after
its kind.

To save a whole library instead, right-click its heading in the Shapes panel and choose *Save as
Stencil…*. This is offered for libraries made of shapes: **My Shapes**
([5.6](05-libraries.md#my-shapes)) and opened stencils. Each symbol becomes a master with its name.

A saved stencil opens in DiagCraft with *Tools → Open Stencil…* and in other programs that read
VSDX stencils.
