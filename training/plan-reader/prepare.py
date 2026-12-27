"""Turns ResPlan.pkl into a compact plans.bin: metres, one marshalled record per plan."""

import marshal
import math
import pickle
import sys

from shapely.geometry import Polygon

ALLOWED = {
    ("numpy", "dtype"),
    ("numpy._core.multiarray", "scalar"),
    ("numpy.core.multiarray", "scalar"),
    ("shapely.io", "from_wkb"),
}
ROOMS = ["living", "bedroom", "bathroom", "kitchen", "storage", "stair", "balcony"]


class Restricted(pickle.Unpickler):
    def find_class(self, module, name):
        if (module, name) not in ALLOWED:
            raise pickle.UnpicklingError(f"refusing {module}.{name}")
        return super().find_class(module, name)


def polygons(g):
    if g is None or g.is_empty:
        return []
    return [p for p in getattr(g, "geoms", [g]) if isinstance(p, Polygon) and p.area > 0]


def convert(plan):
    inner = plan.get("inner")
    area = float(plan.get("area") or 0)
    if inner is None or inner.is_empty or not 20 < area < 400:
        return None
    k = math.sqrt(area / inner.area)
    x0, y0, _, _ = inner.bounds

    def rings(name):
        out = []
        for p in polygons(plan.get(name)):
            p = p.simplify(0.4)
            if p.area * k * k < 0.02:
                continue
            out.append([[((x - x0) * k, (y - y0) * k) for x, y in r.coords] for r in [p.exterior, *p.interiors]])
        return out

    record = {n: rings(n) for n in [*ROOMS, "wall", "door", "front_door", "window"]}
    record["depth"] = float(plan["wall_depth"]) * k
    if not record["living"] or not 0.05 < record["depth"] < 0.6:
        return None
    return record


def main(source, target):
    with open(source, "rb") as f:
        plans = Restricted(f).load()
    records = [r for r in map(convert, plans) if r]
    blobs = [marshal.dumps(r) for r in records]
    with open(target, "wb") as f:
        marshal.dump(blobs, f)
    print(len(plans), "plans,", len(blobs), "kept")


if __name__ == "__main__":
    main(*sys.argv[1:])
