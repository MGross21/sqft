"""Draws a Layout the way listings do, together with its per-pixel labels."""

import math

import cv2
import numpy as np
import skia
from shapely.geometry import Point, Polygon
from shapely.ops import unary_union

from layout import EMPTY, parts, quad

CLASSES = [
    "outside", "room", "wall", "door", "sliding", "window", "passage",
    "kitchen", "bath", "fixture", "bed", "sofa", "table",
]  # fmt: skip
ID = {n: i for i, n in enumerate(CLASSES)}

ITEM_CLASS = {
    "tub": "bath", "shower": "bath", "toilet": "bath", "vanity": "bath",
    "fridge": "kitchen", "stove": "kitchen", "sink": "kitchen", "dishwasher": "kitchen",
    "washer": "fixture", "dryer": "fixture", "stairs": "fixture", "fireplace": "fixture",
    "bed": "bed", "sofa": "sofa", "dining": "table",
}  # fmt: skip

NAMES = {
    "living": ["Living Room", "Living", "Living/Dining", "Great Room", "Family Room", "Living Area", "Lounge", "Living / Dining Room"],
    "bedroom": ["Bedroom", "Bedroom 1", "Bedroom 2", "Master Bedroom", "Primary Bedroom", "Bed 1", "Bed Room", "Guest Bedroom", "BR 2", "Study", "Office", "Den"],
    "bathroom": ["Bath", "Bathroom", "Bath 2", "Master Bath", "W.C.", "Shower", "Ensuite", "Powder"],
    "kitchen": ["Kitchen", "Kit.", "Kitchen/Dining", "Kitchenette", "Dining"],
    "closet": ["Closet", "CL", "CLO.", "W.I.C.", "Walk-In Closet", "Linen", "W/D", "Storage", "Pantry", "Utility"],
    "storage": ["Storage", "Utility", "Laundry", "Store", "Pantry"],
    "balcony": ["Balcony", "Patio", "Deck", "Terrace", "Porch"],
    "stair": ["Stairs", "UP", "DN"],
}  # fmt: skip

_fonts = None


def fonts():
    global _fonts
    if _fonts is None:
        mgr = skia.FontMgr()
        skip = ("Emoji", "Symbols", "Math", "Icons", "Braille", "Pixel")
        names = sorted({mgr.getFamilyName(i) for i in range(mgr.countFamilies())})
        good = []
        for n in names:
            if any(s in n for s in skip):
                continue
            face = mgr.matchFamilyStyle(n, skia.FontStyle.Normal())
            if face and all(face.unicharToGlyph(ord(c)) for c in "Aa09'\"x"):
                good.append(n)
        mono = [n for n in good if "Mono" in n or "NF" in n]
        _fonts = [n for n in good if n not in mono] * 3 + mono[:3]
    return _fonts


def rgb(c, a=255):
    return skia.Color(*(int(np.clip(v, 0, 255)) for v in c), a)


def to_path(g):
    path = skia.Path()
    for p in parts(g):
        for ring in [p.exterior, *p.interiors]:
            path.addPoly([skia.Point(x, y) for x, y in ring.coords[:-1]], True)
    path.setFillType(skia.PathFillType.kEvenOdd)
    return path


class Artist:
    def __init__(self, layout, rng, size):
        self.lay, self.rng, self.size = layout, rng, size
        self.surface = skia.Surface(size, size)
        self.labels = skia.Surface(size, size)
        self.swings = skia.Surface(size, size)
        self.writing = skia.Surface(size, size)
        self.c = self.surface.getCanvas()
        self.l = self.labels.getCanvas()
        self.s = self.swings.getCanvas()
        self.l.clear(skia.ColorBLACK)
        self.s.clear(skia.ColorBLACK)
        self.t = self.writing.getCanvas()
        self.t.clear(skia.ColorBLACK)
        self.palette()

    def chance(self, p):
        return self.rng.random() < p

    def pick(self, options, p=None):
        return options[int(self.rng.choice(len(options), p=p))]

    def color(self, lo, hi, tint):
        base = self.rng.uniform(lo, hi)
        return tuple(base + self.rng.uniform(-tint, tint) for _ in range(3))

    def palette(self):
        r = self.rng.random()
        if r < 0.62:
            self.paper = (255, 255, 255)
        elif r < 0.86:
            self.paper = self.color(215, 252, 12)
        elif r < 0.93:
            self.paper = self.color(90, 210, 60)
        else:
            self.paper = (0, 0, 0) if self.chance(0.6) else self.color(10, 70, 25)
        r = self.rng.random()
        if r < 0.6:
            self.ink = self.color(0, 45, 4)
        elif r < 0.85:
            self.ink = self.color(40, 120, 10)
        else:
            self.ink = self.color(20, 110, 50)
        self.wall_style = self.pick(
            ["solid", "filled", "hollow", "hatched", "light", "mixed", "faint"],
            p=[0.42, 0.13, 0.13, 0.07, 0.11, 0.09, 0.05],
        )
        self.floor_style = self.pick(["blank", "tint", "kinds", "textured"], p=[0.42, 0.16, 0.24, 0.18])
        if self.wall_style == "light":
            self.floor_style = self.pick(["kinds", "textured"], p=[0.3, 0.7])
        dark = self.paper[0] < 80
        self.floor = (255, 255, 255) if dark or self.chance(0.75) else self.paper
        if self.paper[0] < 215 and self.chance(0.9):
            self.floor = self.color(235, 255, 6)
        if self.floor_style == "tint":
            self.floor = self.color(205, 250, 14)

    # Colours and strokes

    def paint(self, color, width=None, alpha=255, dash=None, aa=True):
        p = skia.Paint(Color=rgb(color, alpha), AntiAlias=aa)
        if width is not None:
            p.setStyle(skia.Paint.kStroke_Style)
            p.setStrokeWidth(width)
            p.setStrokeJoin(skia.Paint.kMiter_Join)
        if dash:
            p.setPathEffect(skia.DashPathEffect.Make(list(dash), 0))
        return p

    def line(self, a, b, paint):
        self.c.drawLine(float(a[0]), float(a[1]), float(b[0]), float(b[1]), paint)

    def fill(self, g, color, alpha=255):
        self.c.drawPath(to_path(g), self.paint(color, alpha=alpha))

    def outline(self, g, color, width, dash=None):
        self.c.drawPath(to_path(g), self.paint(color, width, dash=dash))

    def label(self, g, name, at_least=0.0):
        paint = skia.Paint(Color=skia.Color(ID[name], 0, 0), AntiAlias=False)
        path = to_path(g)
        self.l.drawPath(path, paint)
        extra = 3.2 * self.px - at_least
        if at_least and extra > 0:
            paint.setStyle(skia.Paint.kStroke_Style)
            paint.setStrokeWidth(extra)
            self.l.drawPath(path, paint)

    # Page

    def run(self):
        lay, rng, size = self.lay, self.rng, self.size
        self.c.clear(rgb(self.paper))
        x0, y0, x1, y1 = unary_union([lay.footprint, lay.rails]).bounds
        w, h = x1 - x0, y1 - y0
        fill = rng.uniform(0.55, 0.97) if self.chance(0.85) else rng.uniform(1.0, 1.6)
        self.ppm = ppm = min(size * fill / max(w, h), 170)
        slim = min([g.thickness for g in lay.gaps], default=0.1)
        self.ppm = ppm = min(max(ppm, 1.9 / slim), 170)
        self.px = 1 / ppm
        self.thin = rng.uniform(0.7, 2.2) * self.px * size / 640
        self.m = m = skia.Matrix()
        free_x, free_y = size - w * ppm, size - h * ppm
        m.setTranslate(-x0, -y0)
        m.postScale(ppm, ppm)
        m.postTranslate(free_x * rng.uniform(0.1, 0.9), free_y * rng.uniform(0.1, 0.9))
        if self.chance(0.12):
            m.postRotate(rng.normal(0, 2.5), size / 2, size / 2)
        elif self.chance(0.07):
            m.postRotate(rng.uniform(-45, 45), size / 2, size / 2)
            m.postScale(0.8, 0.8, size / 2, size / 2)
        if self.chance(0.08):
            q = [skia.Point(*(np.array(p) * size + rng.normal(0, 0.03 * size, 2))) for p in ((0, 0), (1, 0), (1, 1), (0, 1))]
            tilt = skia.Matrix()
            tilt.setPolyToPoly([skia.Point(0, 0), skia.Point(size, 0), skia.Point(size, size), skia.Point(0, size)], q)
            m.postConcat(tilt)
        self.box = (x0, y0, x1, y1)
        self.clutter()
        for c in (self.c, self.l, self.s):
            c.save()
            c.concat(m)
        self.floors()
        self.fixtures()
        if self.chance(0.75):
            self.masonry()
            self.openings()
        else:
            self.openings(gaps_only=True)
            self.masonry()
            self.openings()
        self.fans()
        self.room_text()
        self.dimension_lines()
        for c in (self.c, self.l, self.s):
            c.restore()
        self.captions()
        image = self.surface.makeImageSnapshot().toarray(colorType=skia.kRGB_888x_ColorType)[..., :3].copy()
        labels = self.labels.makeImageSnapshot().toarray(colorType=skia.kRGB_888x_ColorType)[..., 0].copy()
        swings, writing = (
            (s.makeImageSnapshot().toarray(colorType=skia.kRGB_888x_ColorType)[..., 0] > 127).astype(np.uint8)
            for s in (self.swings, self.writing)
        )
        return image, labels, np.stack([swings, writing])

    # Floors

    def texture(self, g, kind, base):
        rng, c = self.rng, self.c
        x0, y0, x1, y1 = g.bounds
        c.save()
        c.clipPath(to_path(g), doAntiAlias=True)
        dark = tuple(v - rng.uniform(10, 45) for v in base)
        if kind == "wood":
            step, tone_spread = rng.uniform(0.08, 0.2), rng.uniform(1, 14)
            vertical = self.wood_vertical
            lo, hi, a, b = (x0, x1, y0, y1) if vertical else (y0, y1, x0, x1)
            for v in np.arange(lo, hi, step):
                shade = tuple(np.array(base) + rng.normal(0, tone_spread))
                r = skia.Rect(v, a, v + step, b) if vertical else skia.Rect(a, v, b, v + step)
                c.drawRect(r, self.paint(shade))
                for s in np.arange(a + rng.uniform(0, 1.2), b, 1.4):
                    p, q = ((v, s), (v + step, s)) if vertical else ((s, v), (s, v + step))
                    self.line(p, q, self.paint(dark, self.px * 0.7))
                p, q = ((v, a), (v, b)) if vertical else ((a, v), (b, v))
                self.line(p, q, self.paint(dark, self.px * 0.7))
        elif kind == "tile":
            step = rng.uniform(0.15, 0.6)
            paint = self.paint(dark, self.px * rng.uniform(0.6, 1.3))
            for v in np.arange(x0, x1, step):
                self.line((v, y0), (v, y1), paint)
            for v in np.arange(y0, y1, step):
                self.line((x0, v), (x1, v), paint)
        c.restore()

    def floors(self):
        rng, lay = self.rng, self.lay
        self.label(lay.footprint, "wall")
        tones = {}
        self.wood_vertical = self.chance(0.5)
        wood = (rng.uniform(150, 235), 0, 0)
        wood = (wood[0], wood[0] * rng.uniform(0.75, 0.95), wood[0] * rng.uniform(0.5, 0.88))
        carpet = self.color(170, 235, 10)
        tile_wet = self.chance(0.35)
        for room in lay.rooms:
            g, kind = room.shape, room.kind
            self.label(g, "room")
            tone = self.floor
            if self.floor_style == "kinds":
                if kind not in tones:
                    tones[kind] = self.color(190, 240, 32) if self.chance(0.8) else self.floor
                tone = tones[kind]
            elif self.floor_style == "textured":
                tone = {"living": wood, "kitchen": wood, "bedroom": carpet if self.chance(0.6) else wood}.get(kind, self.color(200, 245, 8))
            if kind == "shaft":
                tone = self.pick([self.floor, self.paper, self.color(120, 220, 5)])
            if kind == "balcony" and self.chance(0.4):
                tone = self.pick([self.paper, self.color(170, 230, 15)])
            self.fill(g, tone)
            if self.floor_style == "textured" and kind in ("living", "kitchen", "bedroom") and tone == wood:
                self.texture(g, "wood", wood)
            elif kind in ("bathroom", "kitchen", "balcony") and (tile_wet or self.floor_style == "textured") and self.chance(0.7):
                self.texture(g, "tile", tone)
            if kind == "shaft" and self.chance(0.4):
                x0, y0, x1, y1 = g.bounds
                ink = self.paint(self.ink, self.thin)
                self.line((x0, y0), (x1, y1), ink)
                self.line((x0, y1), (x1, y0), ink)
            if kind == "closet" and self.chance(0.4):
                self.closet_rod(g)
            if kind == "stair":
                self.steps(*self.long_frame(g))
                self.label(g, "fixture")

    def long_frame(self, g):
        x0, y0, x1, y1 = g.bounds
        o = np.array([x0, y0])
        if x1 - x0 >= y1 - y0:
            return o, np.array([1.0, 0]), np.array([0, 1.0]), x1 - x0, y1 - y0
        return o, np.array([0, 1.0]), np.array([1.0, 0]), y1 - y0, x1 - x0

    def closet_rod(self, g):
        o, d, n, w, h = self.long_frame(g)
        ink = self.paint(self.ink, self.thin * 0.8, dash=self.pick([None, (0.1, 0.06)]))
        self.line(o + n * h * 0.5, o + n * h * 0.5 + d * w, ink)
        if self.chance(0.4):
            for s in np.arange(0.1, w, 0.12):
                p = o + d * s + n * h * 0.5
                self.line(p - n * h * 0.3, p + n * h * 0.3 + d * self.rng.uniform(-0.05, 0.05), ink)

    # Walls

    def masonry(self):
        rng, lay = self.rng, self.lay
        walls, style = lay.walls, self.wall_style
        self.label(walls, "wall", min([g.thickness for g in lay.gaps], default=0.1))
        c = self.c
        if style == "solid":
            tone = self.ink if self.paper[0] > 80 or self.floor[0] > 200 else self.color(180, 255, 10)
            self.fill(walls, tone)
        elif style in ("filled", "faint"):
            tone = self.color(90, 200, 14) if style == "filled" else self.color(165, 215, 40)
            self.fill(walls, tone)
            if style == "filled" and self.chance(0.7):
                self.outline(walls, self.ink, self.thin)
        elif style == "hollow":
            self.fill(walls, self.floor)
            self.outline(walls, self.ink, self.thin * rng.uniform(1, 1.6))
        elif style == "hatched":
            self.fill(walls, self.floor)
            c.save()
            c.clipPath(to_path(walls), doAntiAlias=True)
            x0, y0, x1, y1 = walls.bounds
            step, paint = rng.uniform(3.5, 8) * self.px, self.paint(self.ink, self.thin * 0.7)
            span = y1 - y0
            for v in np.arange(x0 - span, x1, step * 1.4):
                self.line((v, y0), (v + span, y1), paint)
            c.restore()
            self.outline(walls, self.ink, self.thin)
        elif style == "light":
            if self.chance(0.6):
                c.drawPath(to_path(walls), skia.Paint(
                    Color=skia.Color(0, 0, 0, int(rng.uniform(40, 120))), AntiAlias=True,
                    ImageFilter=skia.ImageFilters.Blur(0.05, 0.05)))  # fmt: skip
            self.fill(walls, self.color(228, 255, 5))
            if self.chance(0.88):
                self.outline(walls, self.color(60, 190, 6), self.thin * 0.8)
        elif style == "mixed":
            t = np.median([g.thickness for g in lay.gaps]) if lay.gaps else 0.1
            core = walls.buffer(-t * 0.55, join_style=2).buffer(t * 0.6, join_style=2)
            self.fill(walls, self.pick([self.floor, self.color(150, 210, 5)]))
            self.outline(walls, self.ink, self.thin)
            shell = lay.footprint.exterior.buffer(t * 1.1) if hasattr(lay.footprint, "exterior") else core
            self.fill(walls.intersection(shell), self.ink)
        if lay.rails is not EMPTY and not lay.rails.is_empty:
            self.label(lay.rails, "wall", 0.04)
            r = rng.random()
            if r < 0.4:
                self.fill(lay.rails, self.ink)
            elif r < 0.8:
                self.outline(lay.rails, self.ink, self.thin)
            else:
                self.fill(lay.rails, self.color(130, 200, 8))

    # Openings

    def openings(self, gaps_only=False):
        rng = self.rng
        if not hasattr(self, "door_look"):
            self.door_look = dict(
                arc=self.pick(["solid", "dashed", "none", "straight", "sector"], p=[0.7, 0.08, 0.09, 0.05, 0.08]),
                leaf=self.pick(["line", "box", "filled", "thick"], p=[0.45, 0.3, 0.12, 0.13]),
                angle=self.pick([90, 45, 30, 75], p=[0.76, 0.17, 0.04, 0.03]),
                sill=self.pick(["none", "lines", "white", "one"], p=[0.6, 0.2, 0.1, 0.1]),
                ink=self.ink if self.chance(0.8) else self.color(50, 200, 60),
            )
            self.window_look = self.pick(
                ["two", "three", "box", "one", "thick", "blue", "sill", "mullion", "bare"],
                p=[0.2, 0.2, 0.17, 0.08, 0.08, 0.1, 0.08, 0.06, 0.03],
            )
            self.window_tone = self.pick([(255, 255, 255), self.floor, self.color(150, 220, 20)])
            self.arrows = self.chance(0.4)
        for g in self.lay.gaps:
            if gaps_only:
                self.fill(g.shape.buffer(self.px * 0.3), self.floor)
                continue
            self.label(g.shape, g.kind, g.thickness)
            if g.kind == "window":
                self.window(g)
            else:
                self.door(g)
        if not gaps_only and rng.random() < 0.15:
            self.header_lines()

    def header_lines(self):
        """Dashed ceiling lines cross open floors in many plans."""
        ink = self.paint(self.ink, self.thin * 0.7, dash=(0.12, 0.08))
        for room in self.lay.rooms:
            if room.kind == "living" and self.chance(0.6):
                x0, y0, x1, y1 = room.shape.bounds
                self.c.save()
                self.c.clipPath(to_path(room.shape), doAntiAlias=True)
                if self.chance(0.5):
                    v = self.rng.uniform(x0, x1)
                    self.line((v, y0), (v, y1), ink)
                else:
                    v = self.rng.uniform(y0, y1)
                    self.line((x0, v), (x1, v), ink)
                self.c.restore()

    def window(self, g):
        look, ink = self.window_look, self.paint(self.ink, self.thin)
        d, n, half, t = g.along, g.into, g.length / 2, g.thickness / 2
        c = g.center
        lines = {"two": (-1, 1), "three": (-1, 0, 1), "one": (0,), "bare": ()}.get(look)
        if look == "thick":
            self.fill(g.shape, self.window_tone)
            self.line(c - d * half, c + d * half, self.paint(self.ink, max(t * 0.7, self.thin * 1.5)))
            return
        if look == "blue":
            self.fill(g.shape, (self.rng.uniform(80, 170), self.rng.uniform(150, 210), self.rng.uniform(220, 255)))
            if self.chance(0.6):
                self.outline(g.shape, self.ink, self.thin * 0.7)
            return
        self.fill(g.shape, self.window_tone)
        if lines is not None:
            for s in lines:
                self.line(c - d * half + n * s * t, c + d * half + n * s * t, ink)
            if look != "one" and self.chance(0.5):
                for s in (-1, 1):
                    self.line(c + d * half * s - n * t, c + d * half * s + n * t, ink)
            return
        self.outline(g.shape, self.ink, self.thin)
        if look == "sill":
            pad = quad(c, d, n, -half - 0.05, -t * 1.5, half + 0.05, -t)
            self.fill(pad, self.window_tone)
            self.outline(pad, self.ink, self.thin * 0.8)
        elif look == "mullion":
            k = max(2, round(g.length / 0.7))
            for i in range(1, k):
                p = c + d * half * (2 * i / k - 1)
                self.line(p - n * t, p + n * t, ink)
            self.line(c - d * half, c + d * half, ink)

    def door(self, g):
        look, rng = self.door_look, self.rng
        d, n, half, t, c = g.along, g.into, g.length / 2, g.thickness / 2, g.center
        ink = self.paint(look["ink"], self.thin)
        self.fill(g.shape.buffer(self.px * 0.3), self.floor)
        if g.kind == "passage":
            if self.chance(0.4):
                dash = self.paint(self.ink, self.thin * 0.7, dash=(0.08, 0.06))
                for s in (-1, 1):
                    self.line(c - d * half + n * t * s, c + d * half + n * t * s, dash)
            return
        if look["sill"] in ("lines", "one"):
            for s in (-1, 1) if look["sill"] == "lines" else (rng.choice([-1, 1]),):
                self.line(c - d * half + n * t * s, c + d * half + n * t * s, ink)
        if g.style in ("glass", "bypass"):
            w = min(t * 0.55, 0.05)
            k = 2 if g.length < 2.6 or self.chance(0.5) else 4
            pane = 2 * half / k
            for i in range(k):
                s = 1 if i % 2 else -1
                a = c - d * half + d * pane * i - d * (0.03 if i else 0)
                q = quad(a, d, n, 0, s * w / 2 - w / 2, pane + 0.03, s * w / 2 + w / 2)
                self.fill(q, self.pick([self.floor, look["ink"]]) if self.chance(0.3) else self.floor)
                self.outline(q, look["ink"], self.thin * 0.8)
            if self.chance(0.15):
                p = c + n * (t + 0.15)
                self.line(p - d * half * 0.5, p + d * half * 0.5, ink)
        elif g.style == "pocket":
            q = quad(c, d, n, -half - g.length * 0.6, -0.02, -half + g.length * rng.uniform(0.2, 0.9), 0.02)
            self.fill(q, self.floor)
            self.outline(q, look["ink"], self.thin * 0.8, dash=self.pick([None, (0.06, 0.04)]))
        elif g.style == "bifold":
            leaves = 2 if g.length < 1.1 else 4
            leaf, open_ = g.length / leaves, rng.uniform(0.25, 0.8)
            for side in (-1, 1) if leaves == 4 else (rng.choice([-1, 1]),):
                a = c + d * half * side
                reach = leaf * open_
                rise = math.sqrt(leaf * leaf - reach * reach)
                p = a - d * side * reach + n * (rise + t)
                q = a - d * side * reach * 2 + n * t
                a = a + n * t
                self.line(a, p, ink)
                self.line(p, q, ink)
        elif g.style == "double":
            for side in (-1, 1):
                self.leaf(c + d * half * side, -d * side, n, half, t)
        else:
            side = rng.choice([-1, 1])
            self.leaf(c + d * half * side, -d * side, n, 2 * half, t)

    def leaf(self, hinge, along, into, length, t):
        """A swinging leaf hinged at a wall end, drawn open towards `into`."""
        look = self.door_look
        ink = self.paint(look["ink"], self.thin)
        face = self.pick([0.0, t]) if self.chance(0.4) else t
        o = hinge + into * face
        r = length
        turn = math.radians(look["angle"])
        at = lambda a: o + (along * math.cos(a) + into * math.sin(a)) * r
        arc = [at(a) for a in np.linspace(0, turn, 14)]
        sector = Polygon([o, *(at(a) for a in np.linspace(0, math.pi / 2, 14))])
        shown = look["arc"] != "none" or look["leaf"] != "none"
        if shown:
            floor = Polygon([hinge + into * t, *(p + into * (t - face) for p in sector.exterior.coords[1:-1])])
            self.s.drawPath(to_path(floor), skia.Paint(Color=skia.ColorWHITE, AntiAlias=False))
        if look["arc"] == "sector":
            self.fill(Polygon([o, *arc]), self.color(200, 240, 10), 160)
        if look["arc"] == "straight":
            self.line(arc[0], arc[-1], ink)
        elif look["arc"] != "none":
            path = skia.Path()
            path.addPoly([skia.Point(*map(float, p)) for p in arc], False)
            paint = self.paint(look["ink"], self.thin * 0.8, dash=(0.06, 0.05) if look["arc"] == "dashed" else None)
            self.c.drawPath(path, paint)
        tip = at(turn)
        u = (tip - o) / r
        v = np.array([-u[1], u[0]])
        if v @ along < 0:
            v = -v
        if look["leaf"] == "line":
            self.line(o, tip, ink)
        elif look["leaf"] == "thick":
            self.line(o, tip, self.paint(look["ink"], self.thin * 2.2))
        else:
            q = quad(o, u, v, 0, 0, r, 0.045)
            self.fill(q, self.floor if look["leaf"] == "box" else look["ink"])
            self.outline(q, look["ink"], self.thin * 0.8)

    # Fixtures and furniture

    def fixtures(self):
        rng, lay = self.rng, self.lay
        tone = self.floor if self.chance(0.6) else self.color(190, 250, 14)
        cover = unary_union(lay.counters) if lay.counters else EMPTY
        if not cover.is_empty:
            self.label(cover, "kitchen")
            if self.chance(0.95):
                self.fill(cover, tone)
            self.outline(cover, self.ink, self.thin)
        self.item_tone = self.floor if self.chance(0.6) else self.color(170, 250, 25)
        for it in lay.items:
            shape = quad(it.origin, it.along, it.into, 0, 0, it.width, it.depth)
            if it.name in ITEM_CLASS:
                self.label(shape, ITEM_CLASS[it.name])
            self.c.save()
            m = skia.Matrix()
            m.setAll(it.along[0], it.into[0], it.origin[0], it.along[1], it.into[1], it.origin[1], 0, 0, 1)
            self.c.concat(m)
            self.item(it.name, it.width, it.depth)
            self.c.restore()

    def rect(self, x0, y0, x1, y1, r=0.0, fill=None, line=True):
        q = skia.Rect(min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1))
        if fill is not None:
            self.c.drawRoundRect(q, r, r, self.paint(fill))
        if line:
            self.c.drawRoundRect(q, r, r, self.paint(self.ink, self.thin * 0.8))

    def oval(self, x, y, rx, ry, fill=None):
        q = skia.Rect(x - rx, y - ry, x + rx, y + ry)
        if fill is not None:
            self.c.drawOval(q, self.paint(fill))
        self.c.drawOval(q, self.paint(self.ink, self.thin * 0.8))

    def item(self, name, w, h):
        rng, tone = self.rng, self.item_tone
        ink = self.paint(self.ink, self.thin * 0.8)
        if name == "tub":
            self.rect(0, 0, w, h, 0, tone)
            self.rect(0.07, 0.07, w - 0.07, h - 0.07, rng.uniform(0.05, 0.3), tone)
            self.oval(w - 0.2, h / 2, 0.03, 0.03)
        elif name == "shower":
            self.rect(0, 0, w, h, 0, tone)
            if self.chance(0.6):
                self.line((0, 0), (w, h), ink)
                if self.chance(0.8):
                    self.line((0, h), (w, 0), ink)
            self.oval(w / 2, h / 2, 0.05, 0.05)
        elif name == "toilet":
            self.rect(0, 0, w, h * 0.3, 0.03, tone)
            self.oval(w / 2, h * 0.63, w * 0.42, h * 0.36, tone)
        elif name in ("vanity", "sink"):
            self.rect(0, 0, w, h, 0, tone)
            basins = 2 if w > 1.2 or name == "sink" and self.chance(0.5) else 1
            for i in range(basins):
                x = w * (i + 0.5) / basins
                if name == "vanity" and self.chance(0.7):
                    self.oval(x, h / 2, min(0.22, w / basins * 0.38), h * 0.32, tone)
                else:
                    s = w / basins * 0.4
                    self.rect(x - s, h * 0.18, x + s, h * 0.82, 0.04, tone)
        elif name == "stove":
            self.rect(0, 0, w, h, 0, tone)
            r = w * 0.15
            for x in (0.27, 0.73):
                for y in (0.3, 0.72):
                    self.oval(w * x, h * y, r, r)
        elif name in ("fridge", "dishwasher"):
            self.rect(0, 0, w, h, 0, tone)
            r = rng.random()
            if r < 0.35:
                self.line((0, 0), (w, h), ink)
                self.line((0, h), (w, 0), ink)
            elif r < 0.75:
                self.words("REF" if name == "fridge" else "DW", (w / 2, h / 2), 0.2)
            else:
                self.line((0, h * 0.88), (w, h * 0.88), ink)
        elif name in ("washer", "dryer"):
            self.rect(0, 0, w, h, 0, tone)
            if self.chance(0.6):
                self.oval(w / 2, h / 2, w * 0.36, w * 0.36)
            if self.chance(0.6):
                self.words(name[0].upper(), (w / 2, h / 2), 0.25)
        elif name == "stairs":
            self.rect(0, 0, w, h, 0, tone)
            self.steps(np.zeros(2), np.array([1.0, 0]), np.array([0, 1.0]), w, h)
        elif name == "fireplace":
            self.rect(0, 0, w, h, 0, tone)
            self.c.drawPath(to_path(Polygon([(0.1, h), (0.25, h * 0.3), (w - 0.25, h * 0.3), (w - 0.1, h)])), ink)
        elif name == "bed":
            self.rect(0, 0, w, h, 0.04, tone)
            k = 1 if w < 1.1 else 2
            for i in range(k):
                x = w * (i + 0.5) / k
                self.rect(x - w / k * 0.38, 0.1, x + w / k * 0.38, 0.45, 0.06, self.floor)
            y = rng.uniform(0.5, 0.75)
            self.line((0, y), (w, y), ink)
            if self.chance(0.4):
                self.line((w, y), (w * 0.4, y + 0.5), ink)
        elif name == "sofa":
            self.rect(0, 0, w, h, 0.08, tone)
            a = 0.16
            self.line((a, 0.22), (w - a, 0.22), ink)
            self.line((a, 0), (a, h), ink)
            self.line((w - a, 0), (w - a, h), ink)
            for i in range(1, max(1, round((w - 0.3) / 0.75))):
                x = a + (w - 2 * a) * i / max(1, round((w - 0.3) / 0.75))
                self.line((x, 0.22), (x, h), ink)
        elif name == "dining":
            seats = max(1, int(w / 0.6))
            for i in range(seats):
                x = w * (i + 0.5) / seats
                self.rect(x - 0.2, -0.35, x + 0.2, 0.1, 0.05, tone)
                self.rect(x - 0.2, h - 0.1, x + 0.2, h + 0.35, 0.05, tone)
            if self.chance(0.25):
                self.oval(w / 2, h / 2, w / 2, h / 2, tone)
            else:
                self.rect(0, 0, w, h, 0.03, tone)
        elif name == "plant":
            for a in np.linspace(0, 2 * math.pi, 9)[:-1]:
                self.line((w / 2, h / 2), (w / 2 + w / 2 * math.cos(a), h / 2 + h / 2 * math.sin(a)), ink)
            self.oval(w / 2, h / 2, w * 0.3, h * 0.3)
        else:
            self.rect(0, 0, w, h, rng.uniform(0, 0.08), tone)
            if name in ("dresser", "tv"):
                self.line((0.05, h * 0.8), (w - 0.05, h * 0.8), ink)
            elif name == "chair":
                self.line((0, h * 0.25), (w, h * 0.25), ink)

    def steps(self, o, d, n, w, h):
        ink = self.paint(self.ink, self.thin * 0.8)
        for s in np.arange(0, w, self.rng.uniform(0.22, 0.3)):
            self.line(o + d * s, o + d * s + n * h, ink)
        if self.chance(0.6):
            self.line(o + n * h / 2 + d * 0.1, o + n * h / 2 + d * w * 0.8, ink)

    def fans(self):
        if self.chance(0.94):
            return
        ink = self.paint(self.ink, self.thin * 0.8)
        for room in self.lay.rooms:
            if room.kind in ("living", "bedroom"):
                c = np.array(room.shape.centroid.coords[0])
                for a in (math.pi / 4, 3 * math.pi / 4):
                    v = np.array([math.cos(a), math.sin(a)]) * 0.45
                    w = np.array([-v[1], v[0]]) * 0.12
                    self.c.drawPath(to_path(Polygon([c + v + w, c - v + w, c - v - w, c + v - w])), ink)
                self.oval(*c, 0.1, 0.1, self.floor)

    # Text

    def words(self, text, at, height, color=None, angle=0.0):
        c = self.c
        font = skia.Font(self.face(), 100)
        w = font.measureText(text)
        c.save()
        c.translate(float(at[0]), float(at[1]))
        c.rotate(angle)
        c.scale(height / 100, height / 100)
        c.drawString(text, -w / 2, 35, font, self.paint(color or self.text_color()))
        self.t.setMatrix(c.getTotalMatrix())
        self.t.drawRect(skia.Rect(-w / 2 - 6, -36, w / 2 + 6, 36), skia.Paint(Color=skia.ColorWHITE, AntiAlias=False))
        c.restore()

    def face(self):
        if not hasattr(self, "_face"):
            weight = self.pick([skia.FontStyle.Normal(), skia.FontStyle.Bold(), skia.FontStyle.Italic()], p=[0.6, 0.33, 0.07])
            self._face = skia.FontMgr().matchFamilyStyle(self.pick(fonts()), weight) or skia.Typeface("DejaVu Sans")
        return self._face

    def text_color(self):
        return self.ink if self.floor[0] > 120 else (240, 240, 240)

    def length_text(self, v):
        style = self.units
        if style == "m":
            return f"{v:.{self.digits}f}m"
        if style == "cm":
            return f"{v * 100:.0f}"
        if style == "bare":
            return f"{v:.2f}"
        inches = round(v / 0.0254)
        f, i = divmod(inches, 12)
        return {"tick": f"{f}'{i}\"", "space": f"{f}' {i}\"", "dash": f"{f}'-{i}\"", "feet": f"{round(v / 0.3048)}'", "ft": f"{f} ft {i} in"}[style]

    def room_text(self):
        rng = self.rng
        self.units = self.pick(["tick", "space", "dash", "feet", "ft", "m", "cm", "bare"], p=[0.25, 0.15, 0.25, 0.07, 0.03, 0.15, 0.03, 0.07])
        self.digits = int(rng.integers(1, 3))
        if self.chance(0.1):
            return
        size = math.exp(rng.uniform(math.log(0.13), math.log(0.36)))
        size = max(size, 7 * self.px)
        upper, dims, area = self.chance(0.5), self.chance(0.6), self.chance(0.2)
        cross = self.pick([" x ", " X ", "x", " × "])
        # Text is drawn upright however the plan is turned.
        for room in self.lay.rooms:
            if room.kind not in NAMES or self.chance(0.07):
                continue
            x0, y0, x1, y1 = room.shape.bounds
            name = self.pick(NAMES[room.kind])
            lines = [name.upper() if upper else name]
            if dims and room.kind not in ("closet", "stair"):
                lines.append(self.length_text(x1 - x0) + cross + self.length_text(y1 - y0))
            if area and room.kind not in ("closet", "stair"):
                a = room.shape.area
                lines.append(f"{a:.1f} m²" if self.units in ("m", "cm", "bare") else f"{a * 10.764:.0f} sq ft")
            font = skia.Font(self.face(), 100)
            widest = max(font.measureText(t) for t in lines) * size / 100
            s, angle = size, 0
            if widest > (x1 - x0) * 0.92:
                if (y1 - y0) > (x1 - x0) * 1.3 and self.chance(0.6):
                    angle = self.pick([90, -90])
                    s = size * min(1, 0.92 * (y1 - y0) / widest)
                else:
                    s = size * max(0.45, 0.92 * (x1 - x0) / widest)
            p = np.array(room.shape.representative_point().coords[0])
            c = np.array(room.shape.centroid.coords[0])
            if room.shape.contains(Point(*c)):
                p = c
            p = p + rng.normal(0, 0.12, 2) * min(x1 - x0, y1 - y0)
            step = np.array([0, s * 1.3]) if angle == 0 else np.array([-s * 1.3 * math.sin(math.radians(angle)), 0])
            for i, t in enumerate(lines):
                self.words(t, p + step * (i - (len(lines) - 1) / 2), s if i == 0 else s * 0.9, angle=angle)

    def dimension_lines(self):
        if self.chance(0.6):
            return
        rng = self.rng
        x0, y0, x1, y1 = self.box
        ink = self.paint(self.text_color() if self.paper[0] > 120 else (230, 230, 230), self.thin * 0.7)
        rooms = [r.shape.bounds for r in self.lay.rooms if r.kind != "shaft"]
        ends = self.pick(["tick", "arrow", "bar"])
        for side in range(4):
            if self.chance(0.4):
                continue
            off = rng.uniform(0.35, 0.9)
            axis = side % 2
            lo, hi = (x0, x1) if axis == 0 else (y0, y1)
            stops = [lo, hi]
            if self.chance(0.6):
                stops += [b[axis] for b in rooms if self.chance(0.5)] + [b[axis + 2] for b in rooms if self.chance(0.2)]
            stops = sorted(set(round(s, 1) for s in stops))
            stops = [s for i, s in enumerate(stops) if i == 0 or s - stops[i - 1] > 0.5]
            fixed = {0: y0 - off, 2: y1 + off, 1: x0 - off, 3: x1 + off}[side]
            at = (lambda s, f=fixed: np.array([s, f])) if axis == 0 else (lambda s, f=fixed: np.array([f, s]))
            d = at(1) - at(0)
            n = np.array([-d[1], d[0]])
            for a, b in zip(stops[:-1], stops[1:]):
                p, q = at(a), at(b)
                self.line(p, q, ink)
                for e, s in ((p, 1), (q, -1)):
                    if ends == "tick":
                        self.line(e - (d + n) * 0.08, e + (d + n) * 0.08, ink)
                    elif ends == "bar":
                        self.line(e - n * 0.1, e + n * 0.1, ink)
                    else:
                        self.line(e, e + d * 0.12 * s + n * 0.05, ink)
                        self.line(e, e + d * 0.12 * s - n * 0.05, ink)
                h = max(0.16, 7 * self.px)
                color = (230, 230, 230) if self.paper[0] < 120 else None
                self.words(self.length_text(b - a), (p + q) / 2 - np.array([0, h * 0.7]) * (axis == 0) - np.array([h * 0.7, 0]) * (axis == 1), h, angle=-90 * axis, color=color)

    def outside_spots(self, w, h, tries=20):
        """Pixel boxes that keep clear of the plan."""
        corners = [self.m.mapXY(x, y) for x, y in self.lay.footprint.union(self.lay.rails).convex_hull.exterior.coords]
        hull = Polygon([(p.x(), p.y()) for p in corners]).buffer(6)
        for _ in range(tries):
            x, y = self.rng.uniform(0, max(1, self.size - w)), self.rng.uniform(0, max(1, self.size - h))
            if not hull.intersects(Polygon([(x, y), (x + w, y), (x + w, y + h), (x, y + h)])):
                return x, y
        return None

    def clutter(self):
        """Page furniture drawn beneath the plan."""
        rng, c, size = self.rng, self.c, self.size
        if self.chance(0.06):
            step = rng.uniform(8, 24)
            p = self.paint(tuple(v * 0.88 for v in self.paper), 1)
            for v in np.arange(0, size, step):
                c.drawLine(v, 0, v, size, p)
                c.drawLine(0, v, size, v, p)
        for _ in range(int(rng.integers(0, 4)) if self.chance(0.35) else 0):
            w, h = rng.uniform(20, size * 0.5), rng.uniform(15, size * 0.3)
            spot = self.outside_spots(w, h)
            if not spot:
                continue
            x, y = spot
            r = rng.random()
            box = skia.Rect(x, y, x + w, y + h)
            if r < 0.3:
                a = rng.uniform(0, 255, (int(rng.integers(2, 9)), int(rng.integers(2, 9)), 3)).astype(np.uint8)
                a = cv2.resize(a, (max(2, int(w)), max(2, int(h))), interpolation=cv2.INTER_CUBIC)
                a = np.clip(a + rng.normal(0, 25, a.shape), 0, 255).astype(np.uint8)
                c.drawImage(skia.Image.fromarray(np.dstack([a, np.full(a.shape[:2], 255, np.uint8)]), skia.kRGBA_8888_ColorType), x, y)
            elif r < 0.6:
                c.drawRoundRect(box, 6, 6, self.paint(self.color(30, 240, 60)))
            elif r < 0.8:
                c.drawRoundRect(box, 3, 3, self.paint(self.ink, rng.uniform(1, 4)))
            else:
                for i in range(int(h / 14)):
                    self.words("lorem ipsum dolor sit amet consectetur"[: int(w / 6)], (x + w / 2, y + 7 + 14 * i), 10)
        if self.chance(0.08):
            b = rng.uniform(4, 16)
            c.drawRect(skia.Rect(b, b, size - b, size - b), self.paint(self.ink, rng.uniform(1, 5)))

    def captions(self):
        rng = self.rng
        color = (235, 235, 235) if self.paper[0] < 120 else self.ink
        unit = self.pick(["A1", "B2", "Unit 4", "The Aspen", "Plan C", "FLOOR PLAN", "First Floor", "2 Bed / 1 Bath", "1 BEDROOM", "Type 3"])
        texts = [
            unit, f"{int(rng.integers(400, 1900))} SQ. FT.", "Total area 71 m²", "2 Bedroom | 2 Bath",
            "Dimensions are approximate. Actual may vary.", "Scale 1:100", "N", "Available Now $1,850/mo", "Schedule a tour",
        ]  # fmt: skip
        for _ in range(int(rng.integers(0, 5))):
            t, h = self.pick(texts), math.exp(rng.uniform(math.log(8), math.log(38)))
            w = skia.Font(self.face(), h).measureText(t)
            spot = self.outside_spots(w, h, 12)
            if spot:
                self.words(t, (spot[0] + w / 2, spot[1] + h / 2), h, color=color)
        if self.chance(0.15):
            r = rng.uniform(10, 30)
            spot = self.outside_spots(2 * r, 2 * r)
            if spot:
                x, y = spot[0] + r, spot[1] + r
                p = self.paint(color, rng.uniform(1, 2))
                self.c.drawCircle(x, y, r, p)
                self.c.drawPath(to_path(Polygon([(x, y - r), (x - r / 3, y + r / 2), (x + r / 3, y + r / 2)])), p)
                self.words("N", (x, y), r * 0.7, color=color)


def degrade(img, rng):
    """Screenshots, scans and phone photos."""
    size = img.shape[0]
    r = rng.random
    if r() < 0.08:
        img = np.repeat(cv2.cvtColor(img, cv2.COLOR_RGB2GRAY)[..., None], 3, 2)
    if r() < 0.4:
        k = rng.uniform(0.35, 0.95)
        small = cv2.resize(img, None, fx=k, fy=k, interpolation=int(rng.choice([cv2.INTER_AREA, cv2.INTER_LINEAR])))
        img = cv2.resize(small, (size, size), interpolation=int(rng.choice([cv2.INTER_LINEAR, cv2.INTER_CUBIC, cv2.INTER_NEAREST], p=[0.45, 0.45, 0.1])))
    if r() < 0.2:
        img = cv2.GaussianBlur(img, (0, 0), rng.uniform(0.4, 1.3))
    if r() < 0.12:
        a = cv2.resize(rng.uniform(0.6, 1.1, (3, 3)).astype(np.float32), (size, size), interpolation=cv2.INTER_CUBIC)
        img = np.clip(img * a[..., None] * rng.uniform(0.85, 1.05, 3), 0, 255).astype(np.uint8)
    if r() < 0.15:
        img = np.clip(img + rng.normal(0, rng.uniform(2, 12), img.shape), 0, 255).astype(np.uint8)
    if r() < 0.15:
        lo, hi = rng.uniform(0, 40), rng.uniform(200, 255)
        img = (img * ((hi - lo) / 255) + lo).astype(np.uint8)
    if r() < 0.04:
        g = cv2.cvtColor(img, cv2.COLOR_RGB2GRAY)
        img = np.repeat(np.where(g < rng.uniform(150, 215), 0, 255).astype(np.uint8)[..., None], 3, 2)
    if r() < 0.55:
        ok, buf = cv2.imencode(".jpg", img, [cv2.IMWRITE_JPEG_QUALITY, int(rng.uniform(18, 95))])
        img = cv2.imdecode(buf, cv2.IMREAD_COLOR)
    if r() < 0.02:
        img = 255 - img
    return img


def draw(layout, rng, size):
    """The picture, its classes, and two masks: floor swept by doors, and lines of text."""
    image, labels, masks = Artist(layout, rng, size).run()
    return degrade(image, rng), labels, masks
