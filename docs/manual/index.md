# DiagCraft User Manual

DiagCraft is a desktop diagramming application. You place shapes on a page, connect them with
connectors that stay glued when the shapes move, and lay out the result. It is meant for the
everyday diagrams of technical and business work, from flowcharts and organisation charts to
electrical and electronic schematics.

## Contents

| Chapter | Read it when you want to… |
|---|---|
| [1 Introduction](01-introduction.md) | know what DiagCraft does, start it, understand its file formats |
| [2 The workspace](02-workspace.md) | find your way around: toolbars, menus, panels, command palette, status bar, recovery |
| [3 Drawing](03-drawing.md) | place and edit shapes, text, groups and pages; print and export |
| [4 Connectors and routing](04-connectors.md) | connect shapes: glue, AutoConnect, the orthogonal router, moving segments |
| [5 Symbol libraries](05-libraries.md) | use the built-in libraries, KiCad libraries and Visio stencils, write your own |
| [6 Schematics](06-schematic.md) | draw net-aware schematics, run the electrical rules check, export netlists and BOMs |
| [7 Timing diagrams](07-waveforms.md) | draw waveforms (WaveDrom / WaveJSON compatible) |
| [8 Visio files](08-visio-files.md) | open and save `.vsdx` drawings and use Visio stencils |
| [9 Scripting](09-scripting.md) | automate drawings with Rhai scripts, in the app or from the command line |
| [10 AI agents](10-ai-agents.md) | let your own coding agent draw and edit, from the Assistant panel or over MCP |
| [11 Reference](11-reference.md) | look up keyboard shortcuts, menus, the command line, file locations, troubleshooting |
| [Appendix A Glossary](appendix-a-glossary.md) | definitions of the terms used in this manual |

## Conventions

* **Units.** Drawing coordinates are **millimetres**, with the origin at the top-left corner of the
  page and *y* growing downwards. The position of a shape is its **centre**.
* **Keys** are written for Windows and Linux, for example <kbd>Ctrl</kbd>+<kbd>K</kbd>. On macOS
  use <kbd>Cmd</kbd> wherever this manual says <kbd>Ctrl</kbd>.
* **Commands** are named as they appear in the menus, for example *Arrange → Group*. Every menu
  command can also be found by typing part of its name in the command palette
  (<kbd>Ctrl</kbd>+<kbd>K</kbd>).
* **Cells.** Shapes store their properties in named cells. `Prop.Value` denotes the shape-data
  field *Value*; `User.ldSymbol` a user-defined cell. You rarely need cell names, except in scripts.
