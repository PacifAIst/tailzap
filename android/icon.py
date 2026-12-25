# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only

"""Draws the app's icon from the same lines as web/icon.svg. Android can't draw dashed lines, so every ring of
the tail becomes a line of its own.

    python3 icon.py      writes res/drawable/icon_front.xml, icon_plain.xml and bolt.xml
"""

from pathlib import Path

# The tail, from below: a straight part that the round mask of a phone may show, then two curves.
TAIL = [((330, 740), (330, 680), (330, 620), (330, 560)),
        ((330, 560), (330, 470), (118, 470), (128, 356)),
        ((128, 356), (137, 258), (342, 292), (342, 178))]
BOLT = "M318,214 L236,128 L308,120 L264,32 L422,150 L350,158 L408,224 Z"
RING, GAP = 32, 62
OUT = Path(__file__).parent / "res/drawable"


def cut(curve, a, b):
    """The part of a curve between two moments."""
    def split(points, t):
        left, right = [points[0]], [points[-1]]
        while len(points) > 1:
            points = [tuple(p + (q - p) * t for p, q in zip(one, two)) for one, two in zip(points, points[1:])]
            left.append(points[0])
            right.append(points[-1])
        return left, right[::-1]
    return split(split(curve, b)[0], a / b if b else 0)[1]


def point(curve, t):
    return cut(curve, 0, t)[-1] if t else curve[0]


def moments():
    """Where every ring starts and ends: the number of the curve and the moment on it."""
    steps, far, last = [], 0.0, TAIL[0][0]
    for number, curve in enumerate(TAIL):
        for n in range(1, 2001):
            here = point(curve, n / 2000)
            far += sum((p - q) ** 2 for p, q in zip(here, last)) ** 0.5
            last = here
            steps.append((far, number, n / 2000))
    # The first ring of the drawing starts 40 after the end of the straight part.
    start = next(far for far, number, t in steps if number == 0 and t == 1.0) + 40 - 2 * (RING + GAP)
    while start < far:
        ends = [next(((n, t) for f, n, t in steps if f >= place), None) for place in (start, start + RING)]
        if start > 0 and None not in ends:
            yield ends
        start += RING + GAP


def write(points, move=True):
    start = "M%.1f,%.1f " % points[0] if move else ""
    return start + "C" + " ".join("%.1f,%.1f" % p for p in points[1:])


def line(data, color, width, cap="butt"):
    return (f'        <path android:pathData="{data}" android:strokeColor="{color}" '
            f'android:strokeWidth="{width}" android:strokeLineCap="{cap}" />')


tail = " ".join(write(curve, n == 0) for n, curve in enumerate(TAIL))
rings = []
for (n, a), (m, b) in moments():
    rings.append(write(cut(TAIL[n], a, b)) if n == m else write(cut(TAIL[n], a, 1)) + " " + write(cut(TAIL[m], 0, b), False))

HEAD = '<?xml version="1.0" encoding="utf-8"?>\n<!-- Copyright (C) 2026 Manuel Herrador Muñoz\n     SPDX-License-Identifier: AGPL-3.0-only -->\n<!-- Made by icon.py. -->\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
# The middle 512 points of the drawing are what a phone shows for sure, and a little more air around them.
SIZE = 512 * 108 / 72 / 0.88
SHIFT = (SIZE - 512) / 2


def icon(name, lines):
    text = HEAD + f'    android:width="108dp" android:height="108dp"\n    android:viewportWidth="{SIZE:.1f}" android:viewportHeight="{SIZE:.1f}">\n'
    text += f'    <group android:translateX="{SHIFT:.1f}" android:translateY="{SHIFT:.1f}">\n' + "\n".join(lines) + "\n    </group>\n</vector>\n"
    (OUT / name).write_text(text, "utf-8")


def bolt(color):
    return (f'        <path android:pathData="{BOLT}" android:fillColor="{color}" android:strokeColor="{color}" '
            'android:strokeWidth="16" android:strokeLineJoin="round" />')


icon("icon_front.xml", [line(tail, "#ff8a1f", 92, "round")] + [line(ring, "#e05a00", 92) for ring in rings] + [bolt("#ffe03d")])
# For themed icons, only how much one can see through it counts.
icon("icon_plain.xml", [line(tail, "#99ffffff", 92, "round"), bolt("#ffffffff")])
# For the note about a running call. Android shows it in white, and small.
SMALL = 20 / 208
(OUT / "bolt.xml").write_text(HEAD + '    android:width="24dp" android:height="24dp"\n    android:viewportWidth="24" android:viewportHeight="24">\n'
    f'    <group android:scaleX="{SMALL:.4f}" android:scaleY="{SMALL:.4f}" android:translateX="{12 - 329 * SMALL:.2f}" android:translateY="{12 - 128 * SMALL:.2f}">\n'
    + bolt("#ffffff") + "\n    </group>\n</vector>\n", "utf-8")
