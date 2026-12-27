"""Builds a random, labelled apartment from one ResPlan record: rooms, walls, openings, fixtures."""

import math
from dataclasses import dataclass, field

import numpy as np
from shapely import affinity
from shapely.geometry import LineString, Point, Polygon, box
from shapely.ops import unary_union

EMPTY = Polygon()


@dataclass
class Room:
    kind: str
    shape: Polygon


@dataclass
class Gap:
    """An opening in a wall. `into` points towards the side a door swings to."""

    kind: str
    center: np.ndarray
    along: np.ndarray
    into: np.ndarray
    length: float
    thickness: float
    shape: Polygon
    style: str = ""


@dataclass
class Item:
    """A fixture or furniture piece in its own frame: x along the wall, y away from it."""

    name: str
    origin: np.ndarray
    along: np.ndarray
    into: np.ndarray
    width: float
    depth: float


@dataclass
class Layout:
    rooms: list = field(default_factory=list)
    gaps: list = field(default_factory=list)
    items: list = field(default_factory=list)
    counters: list = field(default_factory=list)
    columns: list = field(default_factory=list)
    rails: object = EMPTY
    footprint: object = EMPTY
    walls: object = EMPTY


def parts(g):
    if g is None or g.is_empty:
        return []
    return [p for p in getattr(g, "geoms", [g]) if isinstance(p, Polygon) and p.area > 1e-4]


def biggest(g):
    return max(parts(g), key=lambda p: p.area, default=EMPTY)


def to_polygon(rings):
    p = Polygon(rings[0], rings[1:])
    return p if p.is_valid else biggest(p.buffer(0))


def frame(poly):
    """Centre, unit long axis, length and thickness of an opening's rectangle."""
    r = poly.minimum_rotated_rectangle
    if not isinstance(r, Polygon):
        return None
    c = np.array(r.exterior.coords)
    a, b = c[1] - c[0], c[2] - c[1]
    la, lb = np.hypot(*a), np.hypot(*b)
    if min(la, lb) < 1e-3:
        return None
    if la < lb:
        a, la, lb = b, lb, la
    return np.array(r.centroid.coords[0]), a / la, la, lb


def rect(center, along, half_along, half_across):
    n = np.array([-along[1], along[0]])
    a, b = along * half_along, n * half_across
    return Polygon([center - a - b, center + a - b, center + a + b, center - a + b])


def quad(origin, along, into, x0, y0, x1, y1):
    return Polygon([origin + along * x + into * y for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1))])


def edges(poly):
    """Edges as (start, unit direction, inward unit normal, length)."""
    c = np.array(poly.exterior.coords)
    if not poly.exterior.is_ccw:
        c = c[::-1]
    out = []
    for p, q in zip(c[:-1], c[1:]):
        d = q - p
        n = float(np.hypot(*d))
        if n > 0.05:
            d = d / n
            out.append((p, d, np.array([-d[1], d[0]]), n))
    return out


class Builder:
    def __init__(self, record, rng):
        self.rng = rng
        self.out = Layout()
        self.keep_clear = []
        self.record = record

    def chance(self, p):
        return self.rng.random() < p

    def pick(self, options, p=None):
        return options[int(self.rng.choice(len(options), p=p))]

    def build(self):
        rng, rec = self.rng, self.record
        k = rng.uniform(0.75, 1.05)
        sx, sy = k * rng.choice([-1, 1]) * rng.uniform(0.92, 1.08), k * rng.uniform(0.92, 1.08)
        turn = 90 * int(rng.integers(4))

        def place(rings):
            return affinity.rotate(affinity.scale(to_polygon(rings), sx, sy, origin=(0, 0)), turn, origin=(0, 0))

        w = rec["depth"] * k
        raw = {n: [place(r) for r in rec[n]] for n in rec if n != "depth"}
        inside = math.exp(rng.uniform(math.log(0.07), math.log(0.26)))
        outside = inside + (rng.uniform(0, 0.25) if self.chance(0.6) else 0)
        grow, shell = (w - inside) / 2, outside - w + (w - inside) / 2
        self.inside = inside

        solid = [p for n in raw if n not in ("balcony", "stair") for p in raw[n]] + raw["stair"]
        footprint = unary_union([p.buffer(0.03, join_style=2) for p in solid]).buffer(-0.03, join_style=2)
        footprint = unary_union([Polygon(p.exterior) for p in parts(footprint)])
        self.out.footprint = footprint.buffer(shell, join_style=2)

        for kind in ("living", "kitchen", "bedroom", "bathroom", "storage", "stair"):
            for p in raw[kind]:
                p = biggest(p.buffer(grow, join_style=2))
                if p.area > 0.4:
                    self.out.rooms.append(Room(kind, p))

        self.gaps(raw, w, max(shell, 0))
        self.closets()
        self.walls()
        self.balconies(raw["balcony"])
        self.fixtures()
        if self.chance(0.5):
            self.furniture()
        return self.out

    def gaps(self, raw, w, shell):
        rng = self.rng
        floor = unary_union([r.shape for r in self.out.rooms])
        balcony = unary_union(raw["balcony"]) if raw["balcony"] else EMPTY
        drop_doors = self.pick([0.0, 0.05, 0.3], p=[0.4, 0.5, 0.1])
        sources = [(n, p) for n in ("door", "front_door", "window") for p in raw[n]]
        for source, p in sources:
            f = frame(p)
            if f is None:
                continue
            c, along, length, thick = f
            if thick > 1.7 * w and length < 1.7 * w or length < 0.4:
                continue
            into = np.array([-along[1], along[0]]) * rng.choice([-1, 1])
            shape = biggest(rect(c, along, length / 2, w / 2 + shell + 0.04).intersection(self.out.footprint).difference(floor))
            if shape.area < 0.3 * length * self.inside:
                continue
            f = frame(shape)
            if f is None:
                continue
            across = float(np.ptp(np.array(shape.exterior.coords) @ into))
            if across > 0.7:
                continue
            kind, style = "window", "window"
            if source != "window":
                kind = "door"
                leads_out = balcony.distance(p) < 0.1 if not balcony.is_empty else False
                if leads_out and self.chance(0.7) or length > 1.5 and self.chance(0.7):
                    kind, style = "sliding", "glass"
                elif length > 1.2:
                    style = "double"
                else:
                    style = "hinged"
                    r = rng.random()
                    if source == "door" and r < drop_doors:
                        kind, style = "passage", "cased"
                    elif source == "door" and r < drop_doors + 0.05:
                        kind, style = "sliding", self.pick(["pocket", "bifold", "bypass"])
                side = c + into * (across / 2 + 0.35)
                other = c - into * (across / 2 + 0.35)
                room, back = self.room_at(side), self.room_at(other)
                if room is None or (back is not None and back.shape.area < room.shape.area and self.chance(0.4)) or (
                    back is not None and room.kind == "living" and self.chance(0.7)
                ):
                    if back is not None or room is None:
                        into = -into
            mid = np.array(shape.centroid.coords[0])
            gap = Gap(kind, mid, along, into, length, across, shape, style)
            self.add_gap(gap)

    def add_gap(self, gap):
        self.out.gaps.append(gap)
        if gap.kind == "window":
            reach = 0.02
        elif gap.style == "hinged":
            reach = gap.length * 0.95
        else:
            reach = 0.55
        self.keep_clear.append(rect(gap.center, gap.along, gap.length / 2 + 0.03, gap.thickness / 2 + reach))

    def room_at(self, p):
        q = Point(*p)
        return next((r for r in self.out.rooms if r.shape.contains(q)), None)

    def carve(self, room, depth, width, kinds, name):
        """Cuts a small room out of a larger one along one of its edges."""
        rng = self.rng
        options = [e for e in edges(room.shape) if e[3] > 0.7]
        rng.shuffle(options)
        t = self.inside
        for p, d, n, length in options[:4]:
            want = width if width else length
            if want + t > length:
                if length < 0.9:
                    continue
                want = length
            full = want >= length - t - 0.25
            want = length if full else want
            start = 0 if full or self.chance(0.5) else length - want
            spots = [start] if full or self.chance(0.75) else [rng.uniform(t, max(t, length - want - t))]
            for s in spots:
                inner = quad(p, d, n, s, 0, s + want, depth)
                outer = quad(p, d, n, s - t, -0.01, s + want + t, depth + t)
                near = outer.buffer(0.3)
                if inner.difference(room.shape).area > 0.02 or any(c.intersects(outer) for c in self.keep_clear):
                    continue
                rest = room.shape.difference(outer)
                if len(parts(rest)) != 1 or rest.area < 0.6 * room.shape.area or biggest(rest).buffer(-0.45).is_empty:
                    continue
                kind, style = self.pick(kinds)
                size = min(want - 0.1, rng.uniform(0.6, 0.85)) if style == "hinged" else want * rng.uniform(0.65, 0.95)
                if size < 0.5:
                    continue
                at = s + want / 2 if style != "hinged" else s + rng.uniform(size / 2 + 0.04, want - size / 2 - 0.04)
                center = p + d * at + n * (depth + t / 2)
                shape = rect(center, d, size / 2, t / 2)
                if shape.difference(room.shape).area > 0.01 or near.is_empty:
                    continue
                room.shape = biggest(rest)
                self.out.rooms.append(Room(name, inner.intersection(room.shape.union(inner))))
                self.add_gap(Gap(kind, center, d, n, size, t, shape, style))
                return True
        return False

    def closets(self):
        rng = self.rng
        folding = [("sliding", "bifold"), ("sliding", "bifold"), ("sliding", "bypass"), ("door", "double"), ("passage", "cased")]
        for room in list(self.out.rooms):
            if room.kind == "bedroom" and self.chance(0.65):
                if self.chance(0.75):
                    width = None if self.chance(0.4) else rng.uniform(1.1, 2.4)
                    self.carve(room, rng.uniform(0.55, 0.8), width, folding, "closet")
                elif room.shape.area > 10:
                    self.carve(room, rng.uniform(1.2, 1.7), rng.uniform(1.3, 2.2), [("door", "hinged")], "closet")
            elif room.kind == "living" and room.shape.area > 12:
                for _ in range(int(rng.integers(0, 3))):
                    if self.chance(0.6):
                        self.carve(room, rng.uniform(0.55, 0.9), rng.uniform(0.65, 1.5), [("door", "hinged"), *folding], "closet")
            elif room.kind == "bathroom" and room.shape.area > 4 and self.chance(0.2):
                self.carve(room, rng.uniform(0.5, 0.8), rng.uniform(0.6, 1.0), [("door", "hinged")], "closet")

    def walls(self):
        out = self.out
        floor = unary_union([r.shape for r in out.rooms])
        for g in out.gaps:
            g.shape = biggest(g.shape.difference(floor))
        out.gaps = [g for g in out.gaps if g.shape.area > 0.005]
        gaps = unary_union([g.shape for g in out.gaps])
        solid = out.footprint.difference(floor).difference(gaps)
        # Pockets much wider than a wall are shafts, not masonry.
        shafts = solid.buffer(-0.3, join_style=2).buffer(0.2, join_style=2)
        for s in parts(shafts):
            if self.chance(0.8):
                out.rooms.append(Room("shaft", s))
                solid = solid.difference(s)
        out.walls = solid.buffer(-0.01, join_style=2).buffer(0.01, join_style=2)
        if self.chance(0.12):
            for room in out.rooms:
                if room.kind in ("living", "bedroom") and self.chance(0.5):
                    p, d, n, length = self.pick(edges(room.shape))
                    s = self.rng.uniform(0.25, 0.6)
                    at = self.pick([0, max(0, length - s)])
                    c = quad(p, d, n, at - 0.02, -0.02, at + s, self.rng.uniform(0.25, 0.6))
                    if not any(k.intersects(c) for k in self.keep_clear):
                        out.columns.append(c.intersection(room.shape))
            if out.columns:
                blob = unary_union(out.columns)
                out.walls = out.walls.union(blob)
                for room in out.rooms:
                    room.shape = biggest(room.shape.difference(blob))

    def balconies(self, shapes):
        if self.chance(0.25):
            return
        t = self.rng.uniform(0.03, 0.12)
        rails = []
        for p in shapes:
            p = biggest(p.buffer(0.15, join_style=2).difference(self.out.footprint))
            if p.area < 1:
                continue
            inner = p.buffer(-t, join_style=2).union(p.intersection(self.out.footprint.buffer(t * 1.1, join_style=2)))
            inner = biggest(inner)
            rails.append(p.difference(inner))
            self.out.rooms.append(Room("balcony", inner))
        if rails:
            self.out.rails = unary_union(rails).difference(self.out.footprint)

    def place(self, room, name, width, depth, taken, tries=12, gap=0.0, clear=0.0):
        options = [e for e in edges(room.shape) if e[3] >= width - 0.02]
        if not options:
            return None
        space = room.shape.buffer(0.02)
        for _ in range(tries):
            p, d, n, length = self.pick(options)
            slack = length - width
            s = self.pick([0.0, slack, self.rng.uniform(0, max(slack, 0))])
            origin = p + d * s + n * gap
            foot = quad(origin, d, n, 0.01, 0.01, width - 0.01, depth - 0.01)
            zone = quad(origin, d, n, 0.01, 0.01, width - 0.01, depth + clear)
            if not space.contains(foot) or any(zone.intersects(t) for t in taken):
                continue
            item = Item(name, origin, d, n, width, depth)
            taken.append(foot)
            self.out.items.append(item)
            return item
        return None

    def fixtures(self):
        rng = self.rng
        self.taken = {}
        with_fixtures = self.chance(0.85)
        for i, room in enumerate(self.out.rooms):
            taken = self.taken[i] = [k for k in self.keep_clear if k.intersects(room.shape)]
            if not with_fixtures:
                continue
            if room.kind == "bathroom":
                if self.chance(0.7):
                    self.place(room, "tub", rng.uniform(1.4, 1.75), rng.uniform(0.7, 0.85), taken)
                if self.chance(0.45):
                    s = rng.uniform(0.75, 1.0)
                    self.place(room, "shower", s * rng.uniform(1, 1.4), s, taken)
                self.place(room, "toilet", rng.uniform(0.38, 0.5), rng.uniform(0.62, 0.78), taken)
                self.place(room, "vanity", rng.uniform(0.5, 1.6), rng.uniform(0.42, 0.58), taken)
            elif room.kind == "kitchen":
                self.kitchen(room, taken)
            elif room.kind == "closet" and 0.5 < room.shape.area < 2.5 and self.chance(0.2):
                for name in ("washer", "dryer")[: int(rng.integers(1, 3))]:
                    self.place(room, name, rng.uniform(0.55, 0.7), rng.uniform(0.55, 0.7), [])
            elif room.kind == "storage" and self.chance(0.4):
                self.place(room, "washer", 0.65, 0.65, taken)
            elif room.kind == "living" and self.chance(0.08):
                self.place(room, "stairs", rng.uniform(2.2, 3.6), rng.uniform(0.8, 1.1), taken)
            elif room.kind == "living" and self.chance(0.06):
                self.place(room, "fireplace", rng.uniform(1.0, 1.6), rng.uniform(0.35, 0.6), taken)

    def kitchen(self, room, taken):
        rng = self.rng
        depth = rng.uniform(0.55, 0.68)
        options = sorted(edges(room.shape), key=lambda e: -e[3])
        walls = self.out.walls
        runs = []
        for p, d, n, length in options:
            if len(runs) >= rng.integers(1, 4) or length < 1.2:
                break
            behind = LineString([p - n * 0.05 + d * 0.1, p - n * 0.05 + d * (length - 0.1)])
            window = unary_union([g.shape for g in self.out.gaps if g.kind == "window"])
            if behind.intersection(walls.union(window)).length < 0.8 * behind.length and self.chance(0.9):
                continue
            strip = quad(p, d, n, 0, 0, length, depth).intersection(room.shape)
            for t in taken:
                strip = strip.difference(t.buffer(0.05))
            strip = biggest(strip)
            if strip.area < 0.5 * depth:
                continue
            runs.append((p, d, n, length))
            self.out.counters.append(strip)
        if not runs:
            return
        cover = unary_union(self.out.counters)
        used = []
        for name, w in [("fridge", rng.uniform(0.7, 0.9)), ("stove", rng.uniform(0.6, 0.76)), ("sink", rng.uniform(0.6, 0.85)), ("dishwasher", 0.6)]:
            if not self.chance(0.9 if name != "dishwasher" else 0.5):
                continue
            for _ in range(12):
                p, d, n, length = self.pick(runs)
                if length < w:
                    continue
                origin = p + d * rng.uniform(0, length - w)
                foot = quad(origin, d, n, 0.02, 0.02, w - 0.02, depth - 0.02)
                if cover.buffer(0.02).contains(foot) and not any(foot.intersects(u) for u in used):
                    used.append(foot)
                    self.out.items.append(Item(name, origin, d, n, w, depth))
                    break
        taken.extend(parts(cover))
        x0, y0, x1, y1 = room.shape.bounds
        if min(x1 - x0, y1 - y0) > 2.6 and self.chance(0.35):
            w, h = rng.uniform(1.2, 2.2), rng.uniform(0.6, 1.0)
            if x1 - x0 < y1 - y0:
                w, h = h, w
            c = np.array(room.shape.centroid.coords[0])
            island = box(c[0] - w / 2, c[1] - h / 2, c[0] + w / 2, c[1] + h / 2)
            if room.shape.contains(island) and not island.buffer(0.6).intersects(cover):
                self.out.counters.append(island)
                taken.append(island)

    def furniture(self):
        rng = self.rng
        for i, room in enumerate(self.out.rooms):
            taken = self.taken.setdefault(i, [])
            if room.kind == "bedroom":
                self.place(room, "bed", self.pick([0.95, 1.4, 1.55, 1.95]), rng.uniform(1.95, 2.15), taken)
                for _ in range(int(rng.integers(0, 3))):
                    self.place(room, self.pick(["nightstand", "dresser", "desk", "plant", "chair"]), rng.uniform(0.4, 1.2), rng.uniform(0.35, 0.6), taken)
            elif room.kind == "living":
                self.place(room, "sofa", rng.uniform(1.4, 2.4), rng.uniform(0.75, 1.0), taken)
                self.place(room, "tv", rng.uniform(1.0, 2.0), rng.uniform(0.3, 0.5), taken)
                self.place(room, "sofa", rng.uniform(0.7, 1.0), rng.uniform(0.7, 0.95), taken)
                self.place(room, "coffee", rng.uniform(0.8, 1.3), rng.uniform(0.5, 0.7), taken, gap=rng.uniform(1.2, 1.6))
                self.place(room, "dining", rng.uniform(1.0, 2.0), rng.uniform(0.8, 1.1), taken, tries=20, gap=rng.uniform(0.6, 1.0), clear=0.5)
                self.place(room, "plant", 0.45, 0.45, taken)
            elif room.kind == "kitchen" and self.chance(0.3):
                self.place(room, "dining", rng.uniform(0.8, 1.4), 0.8, taken, gap=0.7, clear=0.4)
            elif room.kind == "balcony" and self.chance(0.4):
                self.place(room, self.pick(["chair", "plant", "dining"]), 0.7, 0.7, taken, gap=0.1)


def build(record, rng):
    return Builder(record, rng).build()
