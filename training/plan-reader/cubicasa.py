"""Turns CubiCasa5k's SVG annotations into our per-pixel labels, packed for training.

python cubicasa.py cubicasa5k.zip train train.pack
"""

import sys
import zipfile
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree

import cv2
import numpy as np
import skia

from draw import ID

LONG_SIDE = 1000
SWING_BIT = 128
KITCHEN = {"BaseCabinet", "DoubleSink", "SideSink", "ElectricalAppliance", "CounterTop", "Island"}
BATH = {"Toilet", "Shower", "ShowerCab", "Bathtub", "BathtubOutside", "Jacuzzi", "Urinal", "Sink", "RoundSink", "CornerSink", "WaterTap"}
OTHER = {"Closet", "CoatCloset", "CoatRack", "Fireplace", "FireplaceCorner", "FireplaceRound", "PlaceForFireplace", "PlaceForFireplaceCorner", "Housing", "SaunaBenchHigh", "SaunaBenchMid", "SaunaBenchLow", "SaunaBench", "Chimney"}  # fmt: skip
WET = {"Bath", "Sauna", "DressingRoom"}


def matrix(text):
    m = skia.Matrix()
    if text and text.startswith("matrix("):
        a, b, c, d, e, f = (float(v) for v in text[7:-1].replace(",", " ").split())
        m.setAll(a, c, e, b, d, f, 0, 0, 1)
    return m


def outline(e):
    """The first polygon directly inside an element, or inside its boundary group."""
    for child in e:
        tag = child.tag.split("}")[-1]
        if tag == "polygon":
            v = [float(x) for x in child.get("points", "").replace(",", " ").split()]
            path = skia.Path()
            if len(v) >= 6:
                path.addPoly([skia.Point(x, y) for x, y in zip(v[::2], v[1::2])], True)
            return path
        if child.get("class") == "BoundaryPolygon":
            return outline(child)
    return None


def shapes(root):
    """(what, details, path) for everything annotated, in picture coordinates."""
    out = []

    def walk(e, m):
        here = skia.Matrix.Concat(m, matrix(e.get("transform")))
        names = (e.get("class") or "").split()
        kind = names[0] if names else ""
        if kind in ("Space", "Wall", "Railing", "Column", "Door", "Window", "FixedFurniture", "Stairs", "Flight"):
            p = outline(e)
            if p is not None:
                p.transform(here)
                out.append((kind, names[1:], p))
            if kind == "Door":
                for sweep in e.iter():
                    if sweep.tag.endswith("path") and "q" in (sweep.get("d") or ""):
                        s = skia.Path()
                        if parse(sweep.get("d"), s):
                            s.transform(here)
                            out.append(("Swing", [], s))
                return
        for child in e:
            walk(child, here)

    walk(root, skia.Matrix())
    return out


def parse(d, path):
    """Reads the `M x,y q a,b c,d l e,f Z` sweeps of annotated doors."""
    for c in "MqlZ":
        d = d.replace(c, f" {c} ")
    t = d.replace(",", " ").split()
    try:
        v = [float(x) for x in t if x not in "MqlZ"]
        path.moveTo(v[0], v[1])
        path.rQuadTo(*v[2:6])
        path.rLineTo(*v[6:8])
        path.close()
    except (ValueError, IndexError, TypeError):
        return False
    return True


def label(svg, width, height, scale):
    found = shapes(ElementTree.fromstring(svg))
    surface, sweeps = skia.Surface(width, height), skia.Surface(width, height)
    c, s = surface.getCanvas(), sweeps.getCanvas()
    for canvas in (c, s):
        canvas.clear(skia.ColorBLACK)
        canvas.scale(scale, scale)

    def put(path, name, extra=0.0):
        paint = skia.Paint(Color=skia.Color(ID[name], 0, 0), AntiAlias=False)
        c.drawPath(path, paint)
        b = path.getBounds()
        thin = 3.0 / scale - min(b.width(), b.height())
        if extra and thin > 0:
            paint.setStyle(skia.Paint.kStroke_Style)
            paint.setStrokeWidth(thin)
            c.drawPath(path, paint)

    spaces = [(names, p) for kind, names, p in found if kind == "Space"]
    for _, p in spaces:
        put(p, "room")
    for kind, names, p in found:
        if kind in ("Stairs", "Flight"):
            put(p, "fixture")
        elif kind == "FixedFurniture" and names:
            b = p.getBounds()
            home = next((n[0] for n, q in spaces if n and q.contains(b.centerX(), b.centerY())), "")
            if names[0] in KITCHEN:
                put(p, "bath" if home in WET else "fixture" if home == "Utility" else "kitchen")
            elif names[0] in BATH:
                dry = "Sink" in names[0] and home in ("Kitchen", "LivingRoom", "Dining")
                put(p, "kitchen" if dry else "bath")
            elif names[0] in OTHER:
                put(p, "fixture")
    for kind, names, p in found:
        if kind in ("Wall", "Railing", "Column"):
            put(p, "wall", 1)
    for kind, names, p in found:
        if kind == "Window":
            put(p, "window", 1)
        elif kind == "Door":
            style = names[0] if names else "Swing"
            put(p, {"None": "passage", "Swing": "door"}.get(style, "sliding"), 1)
        elif kind == "Swing":
            s.drawPath(p, skia.Paint(Color=skia.ColorWHITE, AntiAlias=False))
    read = lambda x: x.makeImageSnapshot().toarray(colorType=skia.kRGB_888x_ColorType)[..., 0]
    return read(surface) | (SWING_BIT * (read(sweeps) > 127)).astype(np.uint8)


def convert(job):
    archive, name = job
    cv2.setNumThreads(1)
    try:
        with zipfile.ZipFile(archive) as z:
            folder = "cubicasa5k" + name.rstrip("/") + "/"
            raw = np.frombuffer(z.read(folder + "F1_scaled.png"), np.uint8)
            svg = z.read(folder + "model.svg")
        image = cv2.imdecode(raw, cv2.IMREAD_COLOR)
        h, w = image.shape[:2]
        k = min(1.0, LONG_SIDE / max(h, w))
        image = cv2.resize(image, None, fx=k, fy=k, interpolation=cv2.INTER_AREA)
        h, w = image.shape[:2]
        labels = label(svg, w, h, k)
        if ((labels & 127) == ID["wall"]).mean() < 0.004:
            return None
        ok1, a = cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, 93])
        ok2, b = cv2.imencode(".png", labels)
        return a.tobytes(), b.tobytes()
    except Exception as e:
        print("skipped", name, repr(e)[:120], flush=True)
        return None


def main(archive, split, target, limit=None):
    with zipfile.ZipFile(archive) as z:
        names = z.read(f"cubicasa5k/{split}.txt").decode().split()[: int(limit) if limit else None]
    index, at = [], 0
    with ProcessPoolExecutor(6) as pool, open(target, "wb") as f:
        for i, pair in enumerate(pool.map(convert, [(archive, n) for n in names], chunksize=8)):
            if pair:
                index.append((at, len(pair[0]), len(pair[1])))
                f.write(pair[0] + pair[1])
                at += len(pair[0]) + len(pair[1])
            if i % 500 == 0:
                print(i, "of", len(names), flush=True)
    np.save(target + ".npy", np.array(index, np.int64))
    print(len(index), "kept")


if __name__ == "__main__":
    main(*sys.argv[1:])
