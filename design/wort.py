# "range" as one outline from Hanken Grotesk, with a plain one-storey g: the bowl of q and a drawn tail. Writes app/src/word.json, which marke.mjs reads too.
import json
import pathops
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
f = instantiateVariableFont(TTFont("fonts/HankenGrotesk.woff2"), {"wght": 690})
gs, cmap = f.getGlyphSet(), f.getBestCmap()
def bounds(n): b = BoundsPen(gs); gs[n].draw(b); return b.bounds
def glyph(n, x=0, sy=1, y=0): p = pathops.Path(); gs[n].draw(TransformPen(p.getPen(glyphSet=gs), (1, 0, 0, sy, x, y))); return p
def g(x):
    q, l = bounds("q"), bounds("l")
    w = l[2] - l[0]; right = x + q[2]; c = right - w / 2
    top, low = q[3], 34; sy = (top - low) / (top + 10); bowl = glyph("q", x, sy, top - top * sy)  # the bowl sits a little higher, so the tail has room
    cut = pathops.Path(); p = cut.getPen(); p.moveTo((right - w, 30)); p.lineTo((right + 9, 30)); p.lineTo((right + 9, -400)); p.lineTo((right - w, -400)); p.closePath()
    tail = pathops.Path(); p = tail.getPen(); t = w * .86; y = -222 + t / 2
    p.moveTo((c - 330, y + 22)); p.curveTo((c - 280, y + 4), (c - 225, y), (c - 170, y)); p.curveTo((c - 60, y), (c + (w - t) / 2, y + 45), (c + (w - t) / 2, y + 150)); p.lineTo((c + (w - t) / 2, 120)); p.endPath()
    tail.stroke(t, pathops.LineCap.BUTT_CAP, pathops.LineJoin.ROUND_JOIN, 4)
    return pathops.op(pathops.op(bowl, cut, pathops.PathOp.DIFFERENCE), tail, pathops.PathOp.UNION)
track, x, word = -22, 0, pathops.Path()
for ch in "range":
    n = "q" if ch == "g" else cmap[ord(ch)]
    if ch == "r": x -= bounds(n)[0]
    word = pathops.op(word, g(x) if ch == "g" else glyph(n, x), pathops.PathOp.UNION)
    x += f["hmtx"][n][0] + track + (12 if ch == "r" else 0)  # r and a need a little air
pen = SVGPathPen(None, lambda v: str(round(v))); word.draw(TransformPen(pen, (1, 0, 0, -1, 0, 0)))
b = word.bounds
json.dump({"width": round(b[2]), "d": pen.getCommands()}, open("../app/src/word.json", "w"))
print([round(v) for v in b], len(pen.getCommands()))
