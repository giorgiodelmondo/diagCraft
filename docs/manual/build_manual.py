#!/usr/bin/env python3
"""Builds the DiagCraft User Manual as one self-contained HTML file from docs/manual/*.md.

    python docs/manual/build_manual.py [--out PATH]

Default output: docs/manual/DiagCraft-User-Manual.html (git-ignored). Help > User Manual (F1) opens
it from the installed `docs/manual` folder; the packaging scripts run this script.

Needs python-markdown (pip install markdown; Debian: python3-markdown) with the tables,
fenced_code, attr_list, admonition and toc extensions. Links between chapters
([text](05-libraries.md#anchor), [text](05-libraries.md)) become links inside the one document.
"""
from __future__ import annotations

import argparse
import html
import re
import sys
from pathlib import Path

try:
    import markdown
except ImportError:  # pragma: no cover
    sys.exit("python-markdown is missing: pip install markdown (Debian: apt install python3-markdown)")

HERE = Path(__file__).resolve().parent
OUT = HERE / "DiagCraft-User-Manual.html"

CSS = """
body { font: 15px/1.55 system-ui, -apple-system, "Segoe UI", sans-serif; margin: 0; color: #1f2328; background: #fff; }
nav { position: fixed; top: 0; bottom: 0; left: 0; width: 17rem; overflow-y: auto; padding: 1.2rem 1rem;
      background: #f6f8fa; border-right: 1px solid #d0d7de; box-sizing: border-box; font-size: 14px; }
nav a { display: block; padding: .2rem .3rem; color: #1f2328; text-decoration: none; border-radius: 4px; }
nav a:hover, nav a:focus { background: #dde3ea; }
main { margin-left: 17rem; padding: 1.5rem 3rem 4rem; max-width: 56rem; }
h1 { border-bottom: 1px solid #d0d7de; padding-bottom: .3rem; margin-top: 3rem; }
section:first-child h1 { margin-top: 0; }
a { color: #0969da; }
code, kbd { font: 13px ui-monospace, "Cascadia Mono", Consolas, monospace; }
code { background: #eff1f3; padding: .1rem .3rem; border-radius: 4px; }
pre { background: #f6f8fa; padding: .8rem 1rem; overflow-x: auto; border-radius: 6px; }
pre code { background: none; padding: 0; }
kbd { border: 1px solid #b6bec7; border-bottom-width: 2px; border-radius: 4px; padding: 0 .3rem; background: #fff; }
table { border-collapse: collapse; margin: 1rem 0; }
th, td { border: 1px solid #d0d7de; padding: .35rem .6rem; text-align: left; vertical-align: top; }
th { background: #f6f8fa; }
.admonition { border-left: 4px solid #0969da; background: #ddf4ff; padding: .5rem 1rem; margin: 1rem 0; border-radius: 4px; }
.admonition.warning { border-color: #bf8700; background: #fff8c5; }
.admonition-title { font-weight: 600; margin: .2rem 0; }
@media (prefers-color-scheme: dark) {
  body { color: #e6edf3; background: #0d1117; }
  nav { background: #161b22; border-color: #30363d; }
  nav a { color: #e6edf3; } nav a:hover, nav a:focus { background: #30363d; }
  h1 { border-color: #30363d; } a { color: #4493f8; }
  code, pre, th { background: #161b22; } th, td { border-color: #30363d; }
  kbd { background: #161b22; border-color: #484f58; }
  .admonition { background: #0c2d6b; } .admonition.warning { background: #3d2e00; }
}
@media print { nav { display: none; } main { margin: 0; max-width: none; } }
"""


def chapters() -> list[Path]:
    """index.md first, then the numbered chapters, then the appendices."""
    files = sorted(p for p in HERE.glob("*.md") if p.name != "index.md")
    return [HERE / "index.md", *files]


def chapter_id(path: Path) -> str:
    return "chapter-" + path.stem


def relink(text: str, names: set[str]) -> str:
    """Links to other chapters become links inside the document."""

    def repl(m: re.Match[str]) -> str:
        target, anchor = m.group(2), m.group(3)
        if target not in names:
            return m.group(0)
        return f"]({'#' + anchor if anchor else '#chapter-' + Path(target).stem})"

    return re.sub(r"\]\((([\w.-]+\.md))(?:#([\w-]+))?\)", repl, text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()

    files = chapters()
    names = {p.name for p in files}
    sections, toc = [], []
    for path in files:
        text = relink(path.read_text(encoding="utf-8"), names)
        md = markdown.Markdown(extensions=["tables", "fenced_code", "attr_list", "admonition", "toc"])
        body = md.convert(text)
        title = next((line[2:].strip() for line in text.splitlines() if line.startswith("# ")), path.stem)
        title = re.sub(r"\s*\{#[\w-]+\}$", "", title)
        sections.append(f'<section id="{chapter_id(path)}">\n{body}\n</section>')
        toc.append(f'<a href="#{chapter_id(path)}">{html.escape(title)}</a>')

    page = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>DiagCraft User Manual</title>
<style>{CSS}</style>
</head>
<body>
<nav aria-label="Chapters">
{chr(10).join(toc)}
</nav>
<main>
{chr(10).join(sections)}
</main>
</body>
</html>
"""
    args.out.write_text(page, encoding="utf-8", newline="\n")
    print(f"manual written to {args.out}")


if __name__ == "__main__":
    main()
