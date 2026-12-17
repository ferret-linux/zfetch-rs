#!/usr/bin/env python3
# Generates distro logos for zfetch by rasterizing simple geometric shapes, so new logos share
# one consistent style. Preview: tools/logo_gen.py [names...]   Write assets: tools/logo_gen.py --write
#
# Colors are indices into the theme's art palette (see DEFAULT_ART_COLORS in configloader.rs):
# 0 bright red, 1 bright yellow, 2 bright green, 3 bright cyan, 4 bright blue, 5 bright magenta, 6 red, 7 magenta.
import math, os, re, sys
# Shapes are functions (u, v) -> color index or None; u, v in [0,1], v downward.
# Rendered so the logo looks square on screen (cells are ~2x taller than wide).
def render(shape, w, h, fill, edge, ss=4):
    out = []
    for r in range(h):
        line = []; last = None
        for c in range(w):
            hits = {}
            for i in range(ss):
                for j in range(ss):
                    u = (c + (i + .5) / ss) / w; v = (r + (j + .5) / ss) / h
                    k = shape(u, v)
                    if k is not None: hits[k] = hits.get(k, 0) + 1
            cov = sum(hits.values()) / ss / ss
            if cov < 0.3: line.append((None, ' ')); continue
            col = max(hits, key=hits.get)
            line.append((col, fill if cov >= 0.7 else edge))
        # trim trailing spaces, emit color tags only where the color changes
        while line and line[-1][1] == ' ': line.pop()
        s = ''; cur = None
        first = next((k for k, ch in line if k is not None), None)
        for k, ch in line:
            if k is not None and k != cur:
                s += '{%d}' % k; cur = k
            s += ch
        if not line or first is None: s = '{%d}' % (out_color[0]) + s
        out.append(s)
    while out and not out[0].strip('{}0123456789 '): out.pop(0)
    while out and not out[-1].strip('{}0123456789 '): out.pop()
    return '\n'.join(out)
out_color = [7]

def circle(u, v, cx=.5, cy=.5, r=.5): return (u - cx) ** 2 + (v - cy) ** 2 <= r * r
def rect(u, v, x0, y0, x1, y1): return x0 <= u <= x1 and y0 <= v <= y1
def line_dist(u, v, x0, y0, x1, y1):
    dx, dy = x1 - x0, y1 - y0
    t = max(0, min(1, ((u - x0) * dx + (v - y0) * dy) / (dx * dx + dy * dy)))
    return math.hypot(u - (x0 + t * dx), v - (y0 + t * dy))
def poly(u, v, pts):
    inside = False; n = len(pts)
    for i in range(n):
        (x0, y0), (x1, y1) = pts[i], pts[(i + 1) % n]
        if (y0 > v) != (y1 > v) and u < (x1 - x0) * (v - y0) / (y1 - y0) + x0: inside = not inside
    return inside

def manjaro(u, v):
    g = .08
    if rect(u, v, 0, 0, .3, 1) or rect(u, v, 0, 0, .65, .3) or rect(u, v, .35 + 0, .35 + 0, .65, 1) or rect(u, v, .7, 0, 1, 1):
        return 2
def pop(u, v):
    if not circle(u, v): return None
    # "!_" cut out: slanted stroke, its dot, and an underscore beside the dot
    if line_dist(u, v, .36, .17, .45, .52) < .075: return None
    if circle(u, v, .47, .73, .085): return None
    if rect(u, v, .60, .67, .82, .80): return None
    return 3

def endeavour(u, v):
    tri = poly(u, v, [(.55, .02), (1.0, .80), (.05, .80)])
    if poly(u, v, [(.55, .02), (.62, .14), (.14, .80), (.05, .80)]): return 0          # red leading edge
    if tri: return 5                                                                    # purple sail
    if poly(u, v, [(.14, .80), (1.0, .80), (.90, .98), (.0, .98)]): return 4          # blue base
def zorin(u, v):
    if poly(u, v, [(.14, .04), (.86, .04), (.76, .32), (.04, .32)]): return 4
    if poly(u, v, [(.24, .68), (.96, .68), (.86, .96), (.14, .96)]): return 4
    if poly(u, v, [(.58, .40), (.84, .40), (.42, .60), (.16, .60)]): return 4

def rocky(u, v):
    if not circle(u, v): return None
    # mountain cut: a band rising to two peaks across the lower half
    ridge = .66 - .20 * max(0, 1 - abs(u - .34) / .26) - .12 * max(0, 1 - abs(u - .74) / .2)
    if ridge - .075 < v < ridge + .075: return None
    return 2

def alpine(u, v):
    hexa = [(.25, .05), (.75, .05), (1, .5), (.75, .95), (.25, .95), (0, .5)]
    if not poly(u, v, hexa): return None
    # two peaks drawn as outlines (cut out of the blue)
    if line_dist(u, v, .14, .68, .40, .36) < .05 or line_dist(u, v, .40, .36, .66, .68) < .05: return None
    if line_dist(u, v, .48, .46, .62, .30) < .05 or line_dist(u, v, .62, .30, .88, .62) < .05: return None
    return 4

LOGOS = {"manjaro": (manjaro, '#', '+'), "pop": (pop, '+', '.'), "endeavouros": (endeavour, '+', '.'),
         "zorin": (zorin, '=', '-'), "rocky": (rocky, '+', '.'),
         "alpine": (alpine, '#', '+')}
# Writes src/assets/distros/{full,small}/<file>.txt (run from the repo root): --write
FILES = {"manjaro": "manjaro", "endeavouros": "endeavour", "pop": "pop", "zorin": "zorin", "rocky": "rocky", "alpine": "alpine"}

if __name__ == "__main__" and "--write" in sys.argv:
    for name, fname in FILES.items():
        f, fill, edge = LOGOS[name]
        open(f"src/assets/distros/full/{fname}.txt", "w").write(render(f, 34, 17, fill, edge))
        open(f"src/assets/distros/small/{fname}-small.txt", "w").write(render(f, 20, 10, fill, edge))
elif __name__ == "__main__" and not any(a.startswith("--") for a in sys.argv[1:]):
    names = sys.argv[1:] or list(LOGOS)
    for n in names:
        f, fill, edge = LOGOS[n]
        print(f"== {n} full"); print(render(f, 34, 17, fill, edge))
        print(f"== {n} small"); print(render(f, 20, 10, fill, edge))


# ---- WM / DE logos: the projects' real logos, drawn in Braille ----
# Icons are from Simple Icons (https://simpleicons.org, CC0), kept in tools/icons/.
# Each Braille character is 2x4 dots; terminal cells are about 1:2, so dots are square.
# Needs rsvg-convert and Pillow (only to regenerate).

# id: (icon file, color index)
WM_DE = {
    "hyprland": ("hyprland", 3), "sway": ("sway", 2), "niri": ("niri", 5), "i3": ("i3", 4),
    "bspwm": ("bspwm", 7), "awesome": ("awesomewm", 4), "gnome": ("gnome", 4), "kde": ("kde", 4),
    "plasma": ("kdeplasma", 4), "xfce": ("xfce", 4), "cinnamon": ("cinnamon", 1), "pantheon": ("elementary", 4),
}

def braille(svg, cols, rows, color, ss=4):
    import io, subprocess
    from PIL import Image
    dw, dh = cols * 2, rows * 4                     # dot grid
    png = subprocess.run(["rsvg-convert", "-w", str(dw * ss), "-h", str(dh * ss), "-a", svg],
                         check=True, capture_output=True).stdout
    icon = Image.open(io.BytesIO(png)).convert("RGBA").getchannel("A")
    # center the (aspect-preserved) raster on the dot grid, then average each dot's area
    canvas = Image.new("L", (dw * ss, dh * ss), 0)
    canvas.paste(icon, ((dw * ss - icon.width) // 2, (dh * ss - icon.height) // 2))
    dots = canvas.resize((dw, dh), Image.Resampling.BOX).load()
    bits = ((0, 0, 0x01), (0, 1, 0x02), (0, 2, 0x04), (1, 0, 0x08), (1, 1, 0x10), (1, 2, 0x20), (0, 3, 0x40), (1, 3, 0x80))
    lines = []
    for r in range(rows):
        line = ""
        for c in range(cols):
            mask = sum(b for x, y, b in bits if dots[c * 2 + x, r * 4 + y] >= 128)
            line += chr(0x2800 + mask) if mask else " "
        lines.append(line.rstrip())
    while lines and not lines[0]: lines.pop(0)
    while lines and not lines[-1]: lines.pop()
    pad = min(len(l) - len(l.lstrip()) for l in lines if l)
    return "\n".join("{%d}" % color + l[pad:] for l in lines)

def wm_de_art(key):
    icon, color = WM_DE[key]
    svg = os.path.join(os.path.dirname(os.path.abspath(__file__)), "icons", icon + ".svg")
    return braille(svg, 34, 17, color), braille(svg, 20, 10, color)

if __name__ == "__main__" and "--wm" in sys.argv:
    os.makedirs("src/assets/wm", exist_ok=True)
    for f in os.listdir("src/assets/wm"):
        os.remove(os.path.join("src/assets/wm", f))
    for key in WM_DE:
        full, small = wm_de_art(key)
        open(f"src/assets/wm/{key}.txt", "w").write(full)
        open(f"src/assets/wm/{key}-small.txt", "w").write(small)
elif __name__ == "__main__" and "--wm-preview" in sys.argv:
    for key in sys.argv[sys.argv.index("--wm-preview") + 1:] or WM_DE:
        full, small = wm_de_art(key)
        print("==", key); print(re.sub(r"\{\d\}", "", full)); print(re.sub(r"\{\d\}", "", small))
