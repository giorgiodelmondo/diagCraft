# 8. Visio files

DiagCraft opens and saves Visio drawings (`.vsdx`), opens macro-enabled drawings (`.vsdm`) and
templates (`.vstx`, `.vstm`), and uses Visio stencils (`.vssx`, `.vssm`) as symbol libraries. No
other program needs to be installed for this.

## 8.1 Opening a Visio drawing

Use *File → Open…* (the file dialog has a *Visio drawing* filter) or pass the file on the command
line. DiagCraft reads:

* **Pages**, including their size. Background pages become ordinary pages.
* **Masters** with inheritance: an instance takes everything it does not override from its master,
  including the shapes inside master groups.
* **Styles and themes**: line, fill and text styles and the document theme's colours.
* **Geometry** of every row type. NURBS curves and polylines are converted to drawable curves;
  old-style splines are approximated by straight segments.
* **Connection points, groups, text and text formatting.**
* **Connections**: glued connector ends stay glued.
* **Shape data and formulas**: formulas are kept in their original syntax and evaluated when the
  file is opened.

What DiagCraft cannot show is not thrown away: it is kept with the drawing and written back when
you save as `.vsdx` again. This includes the parts of the file DiagCraft does not use, the cells and
sections it has no editor for, and **pictures** (DiagCraft keeps pictures and writes them back, but
does not display them).

### Warnings

When something could not be imported exactly, the status bar says so after opening, for example
`Opened plan.vsdx (3 warnings; first: Background pages are imported as ordinary pages.)`. Typical
warnings:

* Background pages are imported as ordinary pages.
* Scaled drawings are imported at page scale (the drawing scale is ignored).
* Rich text with several character formats is imported as plain text.
* Glue to connectors or missing shapes is imported as unglued ends.
* Embedded OLE objects and ink are not supported and are skipped.
* Infinite lines and unknown geometry rows are skipped.

Macros in `.vsdm` files are never run.

## 8.2 Saving as a Visio drawing

*File → Save As…* offers **Visio drawing** (`.vsdx`) next to **DiagCraft drawing** (`.diagcraft`).
After that, *File → Save* keeps writing the `.vsdx` file. The command line converts as well:

```text
diagcraft-cli convert drawing.diagcraft drawing.vsdx
```

The written file contains:

* every page, shape, group, connector and its glue, and the text and formatting;
* shapes DiagCraft draws that have no direct equivalent in Visio files (for example diamonds and
  text shapes) as ordinary geometry, tagged so that DiagCraft restores them exactly;
* DiagCraft's glue details (perimeter positions, pin glue) in extra user cells, so a re-opened file
  connects exactly as before;
* waveforms as drawn shapes plus their WaveJSON ([7.5](07-waveforms.md#waveforms-in-files));
* everything that was kept from an imported Visio file.

The same drawing always produces the same file, byte for byte. If something could not be saved
(for example the macros of a `.vsdm` file), the status bar shows a warning after saving.

## 8.3 Visio stencils

*Tools → Open Stencil…* adds the masters of a `.vssx` or `.vssm` stencil to the Shapes panel as a
library of its own. Placing a master copies its shapes onto the page. Opened stencils are not
remembered: they disappear when the libraries are reloaded or DiagCraft is closed
([5.6](05-libraries.md#visio-stencils)).

Opening a stencil with *File → Open…* gives an empty drawing, because a stencil has no pages.
