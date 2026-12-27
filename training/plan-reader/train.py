"""Trains the plan reader on freshly drawn ResPlan layouts mixed with real CubiCasa5k plans.

python train.py plans.bin long.pt --real train.pack --check val.pack --minutes 90
"""

import argparse
import copy
import marshal
import math
import time

import cv2
import numpy as np
import torch
from torch.utils.data import DataLoader, IterableDataset, get_worker_info

from draw import CLASSES, ID, degrade, draw
from layout import build
from net import MASKS, Net

WEIGHTS = [1, 1, 2.5, 4, 4, 3, 4, 1.5, 1.5, 2, 1, 1, 1.0]
HELD_OUT = 500
UNKNOWN = 2


class Pack:
    """Pictures and labels written by cubicasa.py."""

    def __init__(self, path):
        self.index = np.load(path + ".npy")
        self.file = open(path, "rb")

    def __len__(self):
        return len(self.index)

    def get(self, i):
        at, a, b = self.index[i]
        self.file.seek(at)
        raw = np.frombuffer(self.file.read(a + b), np.uint8)
        image = cv2.imdecode(raw[:a], cv2.IMREAD_COLOR)[..., ::-1]
        return image, cv2.imdecode(raw[a:], cv2.IMREAD_GRAYSCALE)


def fit(image, labels, size, scale, x, y):
    """Scales a pair and moves it onto a square canvas. Uncovered canvas takes the border colour."""
    m = np.array([[scale, 0, x], [0, scale, y]], np.float32)
    edge = np.median(np.concatenate([image[0], image[-1], image[:, 0], image[:, -1]]), 0)
    how = cv2.INTER_AREA if scale < 0.6 else cv2.INTER_LINEAR
    h, w = image.shape[:2]
    if how == cv2.INTER_AREA:
        image = cv2.resize(image, (round(w * scale), round(h * scale)), interpolation=how)
        moved = cv2.warpAffine(image, np.array([[1, 0, x], [0, 1, y]], np.float32), (size, size), borderValue=edge.tolist())
    else:
        moved = cv2.warpAffine(image, m, (size, size), borderValue=edge.tolist())
    return moved, cv2.warpAffine(labels, m, (size, size), flags=cv2.INTER_NEAREST)


def real_sample(pack, rng, size):
    image, labels = pack.get(int(rng.integers(len(pack))))
    turns = int(rng.integers(4))
    image, labels = np.rot90(image, turns), np.rot90(labels, turns)
    if rng.random() < 0.5:
        image, labels = image[:, ::-1], labels[:, ::-1]
    image, labels = np.ascontiguousarray(image), np.ascontiguousarray(labels)
    h, w = image.shape[:2]
    fill = rng.uniform(0.6, 1.05) if rng.random() < 0.75 else rng.uniform(1.05, 1.7)
    scale = size * fill / max(h, w)
    x, y = (rng.uniform(0.0, 1.0) * (size - s * scale) for s in (w, h))
    image, labels = fit(image, labels, size, scale, x, y)
    if rng.random() < 0.25:
        tint = rng.uniform(0.75, 1.0, 3)
        image = (image * tint).astype(np.uint8)
    if rng.random() < 0.5:
        image = degrade(image, rng)
    return image, labels & 127, masks_of(labels)


def masks_of(labels):
    """CubiCasa5k marks door swings but not text."""
    return np.stack([labels >> 7, np.full_like(labels, UNKNOWN)])


class Plans(IterableDataset):
    def __init__(self, drawn, real, size, seed, share):
        self.drawn, self.real, self.size, self.seed, self.share = drawn, real, size, seed, share

    def __iter__(self):
        cv2.setNumThreads(1)
        info = get_worker_info()
        i, of = (info.id, info.num_workers) if info else (0, 1)
        with open(self.drawn, "rb") as f:
            blobs = marshal.load(f)[HELD_OUT:]
        pack = Pack(self.real) if self.real else None
        while True:
            rng = np.random.default_rng([self.seed, i])
            i += of
            try:
                if pack and rng.random() < self.share:
                    image, labels, masks = real_sample(pack, rng, self.size)
                else:
                    layout = build(marshal.loads(blobs[rng.integers(len(blobs))]), rng)
                    image, labels, masks = draw(layout, rng, self.size)
            except Exception as e:
                print("skipped a plan:", repr(e)[:100], flush=True)
                continue
            yield image.transpose(2, 0, 1).copy(), labels.copy(), masks.copy()


def held_out(drawn, check, size, count):
    """Fixed samples never trained on: drawn plans and real ones, as two lists."""
    with open(drawn, "rb") as f:
        blobs = marshal.load(f)[:HELD_OUT]
    drawn_set, real_set = [], []
    for i in range(count):
        rng = np.random.default_rng([0, i])
        image, labels, masks = draw(build(marshal.loads(blobs[i]), rng), rng, size)
        drawn_set.append((image, labels, masks))
    if check:
        pack = Pack(check)
        for i in np.linspace(0, len(pack) - 1, min(count, len(pack))).astype(int):
            image, labels = pack.get(i)
            h, w = image.shape[:2]
            image, labels = fit(np.ascontiguousarray(image), labels, size, size / max(h, w), 0, 0)
            real_set.append((image, labels & 127, masks_of(labels)))
    return drawn_set, real_set


def loss_of(out, labels, masks, weights):
    scores = out[:, :-MASKS]
    ce = torch.nn.functional.cross_entropy(scores, labels, weights)
    p = scores.softmax(1)
    hot = torch.nn.functional.one_hot(labels, p.shape[1]).permute(0, 3, 1, 2).float()
    both, sums = (p * hot).sum((0, 2, 3)), (p + hot).sum((0, 2, 3))
    dice = 1 - ((2 * both + 50) / (sums + 50)).mean()
    known = (masks != UNKNOWN).float()
    want, flat = masks.float() * known, out[:, -MASKS:]
    bce = torch.nn.functional.binary_cross_entropy_with_logits(flat, want, known, reduction="sum") / known.sum()
    s = flat.sigmoid() * known
    both, sums = (s * want).sum((0, 2, 3)), (s + want).sum((0, 2, 3))
    mask_dice = 1 - ((2 * both + 50) / (sums + 50)).mean()
    return ce + 0.7 * dice + 2 * bce + 0.5 * mask_dice


@torch.no_grad()
def overlap(net, samples, batch=8):
    """Intersection over union for each class and mask."""
    net.eval()
    n = len(CLASSES)
    seen = torch.zeros(n + MASKS, 3, device="cuda")
    for k in range(0, len(samples), batch):
        image, labels, masks = (np.stack(v) for v in zip(*samples[k : k + batch]))
        x = torch.from_numpy(image).cuda().permute(0, 3, 1, 2).float() / 255
        out = net(x)
        got, want = out[:, :-MASKS].argmax(1), torch.from_numpy(labels).cuda()
        pairs = [(got == c, want == c) for c in range(n)]
        masks = torch.from_numpy(masks).cuda()
        pairs += [(out[:, n + m] > 0, masks[:, m] == 1) for m in range(MASKS)]
        for c, (a, b) in enumerate(pairs):
            seen[c] += torch.stack([(a & b).sum(), a.sum(), b.sum()])
    iou = seen[:, 0] / (seen[:, 1] + seen[:, 2] - seen[:, 0]).clamp(min=1)
    return dict(zip([*CLASSES, "swing", "text"], iou.tolist()))


def report(net, sets, brief):
    for name, samples in zip(("drawn", "real"), sets):
        if samples:
            iou = overlap(net, samples)
            keys = ["wall", "door", "window"] if brief else iou
            print(f"  held-out {name}: " + " ".join(f"{k} {iou[k]:.3f}" for k in keys), flush=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("drawn")
    p.add_argument("out")
    p.add_argument("--real")
    p.add_argument("--check")
    p.add_argument("--share", type=float, default=0.4)
    p.add_argument("--minutes", type=float, default=60)
    p.add_argument("--start")
    p.add_argument("--batch", type=int, default=8)
    p.add_argument("--size", type=int, default=640)
    p.add_argument("--rate", type=float, default=4e-3)
    p.add_argument("--workers", type=int, default=6)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--half", action="store_true", help="fp16; broken on GTX 16xx cards")
    a = p.parse_args()

    torch.backends.cudnn.benchmark = True
    net = Net().cuda()
    if a.start:
        net.load_state_dict(torch.load(a.start, weights_only=True))
    smooth = copy.deepcopy(net).eval()
    print(f"{sum(q.numel() for q in net.parameters()) / 1e6:.2f} M parameters", flush=True)
    opt = torch.optim.AdamW(net.parameters(), a.rate, weight_decay=0.02)
    scaler = torch.amp.GradScaler("cuda", enabled=a.half)
    weights = torch.tensor(WEIGHTS).cuda()
    assert len(WEIGHTS) == len(ID)
    data = DataLoader(
        Plans(a.drawn, a.real, a.size, a.seed, a.share), a.batch,
        num_workers=a.workers, prefetch_factor=3, pin_memory=True,
    )  # fmt: skip
    sets = held_out(a.drawn, a.check, a.size, 96)

    began = saved = mark = time.time()
    step, total, waited = 0, 0.0, 0.0
    for image, labels, masks in data:
        waited += time.time() - mark
        spent = (time.time() - began) / 60
        done = spent / a.minutes
        if done >= 1:
            break
        warm = min(1, (step + 1) / 300)
        for g in opt.param_groups:
            g["lr"] = a.rate * warm * (0.5 + 0.5 * math.cos(math.pi * done)) + 1e-6
        x = image.cuda(non_blocking=True).float().div_(255)
        with torch.autocast("cuda", enabled=a.half):
            out = net(x)
        loss = loss_of(out.float(), labels.cuda().long(), masks.cuda(), weights)
        opt.zero_grad()
        scaler.scale(loss).backward()
        scaler.unscale_(opt)
        torch.nn.utils.clip_grad_norm_(net.parameters(), 2.0)
        scaler.step(opt)
        scaler.update()
        with torch.no_grad():
            keep = min(0.998, step / (step + 20))
            for s, q in zip(smooth.state_dict().values(), net.state_dict().values()):
                if s.dtype.is_floating_point:
                    s.lerp_(q, 1 - keep)
                else:
                    s.copy_(q)
        step += 1
        total += loss.detach()
        if step % 100 == 0:
            wait = waited / (time.time() - began)
            print(f"step {step}, {spent:.1f} min done, {a.minutes - spent:.1f} min left, loss {total.item() / 100:.3f}, {wait:.0%} waiting for data", flush=True)
            total = 0.0
        if time.time() - saved > 300:
            torch.save(smooth.state_dict(), a.out)
            report(smooth, sets, brief=True)
            saved = time.time()
        mark = time.time()
    torch.save(smooth.state_dict(), a.out)
    report(smooth, sets, brief=False)
    print("finished", flush=True)


if __name__ == "__main__":
    main()
