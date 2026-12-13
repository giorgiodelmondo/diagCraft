"""Generates the DiagCraft application icon set from one geometry description.

Outputs (next to this script): diagcraft.svg (scalable, Linux hicolor), diagcraft.ico (Windows:
16..256 px), diagcraft-<N>.png (hicolor sizes + the window icon).

    python packaging/icons/make_icons.py        (needs Pillow)

Design on a 256 x 256 grid: blue rounded tile, two blocks joined by an orthogonal connector with
glue dots, and a small square wave (timing diagram) under it.
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
TOP, BOTTOM = (0x2F, 0x7B, 0xF0), (0x17, 0x3A, 0x8C)
WHITE, ACCENT, WAVE = (255, 255, 255), (0xFF, 0xA9, 0x2E), (0x9F, 0xE6, 0xFF)

TILE = (8, 8, 248, 248, 52)            # x0 y0 x1 y1 radius
BLOCK_A = (36, 44, 108, 100, 12)
BLOCK_B = (148, 112, 220, 168, 12)
CONNECTOR = [(108, 72), (184, 72), (184, 112)]
DOTS = [(108, 72), (184, 112)]
WAVE_PTS = [(36, 216), (64, 216), (64, 192), (100, 192), (100, 216), (136, 216), (136, 192),
            (172, 192), (172, 216), (220, 216)]
STROKE, WAVE_STROKE, DOT_R = 10, 9, 11


def svg() -> str:
    def rect(r, fill, extra=""):
        x0, y0, x1, y1, rad = r
        return f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" rx="{rad}" fill="{fill}"{extra}/>'

    hexc = lambda c: "#%02x%02x%02x" % c
    pts = lambda p: " ".join(f"{x},{y}" for x, y in p)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="{hexc(TOP)}"/><stop offset="1" stop-color="{hexc(BOTTOM)}"/>
  </linearGradient></defs>
  {rect(TILE, "url(#g)")}
  <polyline points="{pts(CONNECTOR)}" fill="none" stroke="{hexc(WHITE)}" stroke-width="{STROKE}" stroke-linejoin="round"/>
  {rect(BLOCK_A, hexc(WHITE))}
  {rect(BLOCK_B, hexc(WHITE))}
  {"".join(f'<circle cx="{x}" cy="{y}" r="{DOT_R}" fill="{hexc(ACCENT)}"/>' for x, y in DOTS)}
  <polyline points="{pts(WAVE_PTS)}" fill="none" stroke="{hexc(WAVE)}" stroke-width="{WAVE_STROKE}" stroke-linejoin="miter" stroke-linecap="square"/>
</svg>
'''


def render(size: int) -> Image.Image:
    ss = 1024 / 256
    big = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    # gradient tile through a rounded-rect mask
    grad = Image.new("RGBA", (1024, 1024))
    gd = ImageDraw.Draw(grad)
    for y in range(1024):
        t = y / 1023
        gd.line([(0, y), (1023, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)) + (255,))
    mask = Image.new("L", (1024, 1024), 0)
    x0, y0, x1, y1, r = TILE
    ImageDraw.Draw(mask).rounded_rectangle([x0 * ss, y0 * ss, x1 * ss, y1 * ss], radius=r * ss, fill=255)
    big.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(big)
    d.line([(x * ss, y * ss) for x, y in CONNECTOR], fill=WHITE, width=int(STROKE * ss), joint="curve")
    for b in (BLOCK_A, BLOCK_B):
        x0, y0, x1, y1, r = b
        d.rounded_rectangle([x0 * ss, y0 * ss, x1 * ss, y1 * ss], radius=r * ss, fill=WHITE)
    for x, y in DOTS:
        d.ellipse([(x - DOT_R) * ss, (y - DOT_R) * ss, (x + DOT_R) * ss, (y + DOT_R) * ss], fill=ACCENT)
    w = WAVE_STROKE * ss
    for (ax, ay), (bx, by) in zip(WAVE_PTS, WAVE_PTS[1:]):  # square caps: extend each segment by w/2
        d.rectangle([min(ax, bx) * ss - w / 2, min(ay, by) * ss - w / 2, max(ax, bx) * ss + w / 2,
                     max(ay, by) * ss + w / 2], fill=WAVE)
    return big.resize((size, size), Image.LANCZOS)


def main() -> None:
    (HERE / "diagcraft.svg").write_text(svg(), encoding="utf-8", newline="\n")
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = {s: render(s) for s in sizes}
    for s in (16, 32, 48, 64, 128, 256):
        images[s].save(HERE / f"diagcraft-{s}.png")
    images[256].save(HERE / "diagcraft.ico", sizes=[(s, s) for s in sizes],
                     append_images=[images[s] for s in sizes[:-1]])
    print("icons written to", HERE)


if __name__ == "__main__":
    main()
