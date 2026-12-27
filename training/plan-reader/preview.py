"""Writes a contact sheet of generated samples: image above, labels below."""

import marshal
import sys
import time

import cv2
import numpy as np

from draw import CLASSES, draw
from layout import build

COLORS = np.array(
    [[255, 255, 255], [225, 225, 225], [20, 20, 20], [0, 0, 255], [255, 0, 255], [255, 120, 0], [0, 200, 0],
     [0, 150, 255], [255, 200, 90], [130, 80, 160], [150, 220, 150], [200, 160, 220], [120, 200, 230]], np.uint8)  # fmt: skip


def main(plans, target, seed, count=12, size=640):
    blobs = marshal.load(open(plans, "rb"))
    rows, spent = [], 0.0
    for i in range(int(count)):
        rng = np.random.default_rng([int(seed), i])
        t = time.time()
        img, lab, (swing, text) = draw(build(marshal.loads(blobs[rng.integers(len(blobs))]), rng), rng, size)
        spent += time.time() - t
        assert lab.max() < len(CLASSES)
        shown = COLORS[lab]
        shown[text > 0] = shown[text > 0] // 2 + np.array([0, 60, 110], np.uint8)
        shown[swing > 0] = shown[swing > 0] // 2 + np.array([60, 110, 0], np.uint8)
        rows.append(np.vstack([img[..., ::-1], shown]))
    print(f"{1000 * spent / int(count):.0f} ms each")
    cv2.imwrite(target, np.vstack([np.hstack(rows[i : i + 6]) for i in range(0, len(rows), 6)]))


if __name__ == "__main__":
    main(*sys.argv[1:])
