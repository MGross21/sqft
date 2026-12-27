"""Fully convolutional U-Net: image at full size in, class scores, door swings and text at full size out."""

import torch
from torch import nn

from draw import CLASSES

MASKS = 2
OUTPUTS = len(CLASSES) + MASKS


def conv(a, b, k=1, stride=1, groups=1, act=True):
    layers = [nn.Conv2d(a, b, k, stride, k // 2, groups=groups, bias=False), nn.BatchNorm2d(b)]
    return nn.Sequential(*layers, *([nn.ReLU(inplace=True)] if act else []))


class Block(nn.Module):
    def __init__(self, c, k, expand=2):
        super().__init__()
        self.body = nn.Sequential(
            conv(c, c, k, groups=c, act=False), conv(c, c * expand), conv(c * expand, c, act=False)
        )

    def forward(self, x):
        return x + self.body(x)


class Net(nn.Module):
    def __init__(self, widths=(24, 40, 80, 144, 208), depths=(1, 2, 3, 5, 3), kernels=(3, 5, 7, 7, 7)):
        super().__init__()
        self.down, self.stages = nn.ModuleList(), nn.ModuleList()
        before = 3
        for i, (w, d, k) in enumerate(zip(widths, depths, kernels)):
            self.down.append(conv(before, w, 5 if i == 0 else 3, 2))
            self.stages.append(nn.Sequential(*(Block(w, k, 2 if i else 1) for _ in range(d))))
            before = w
        self.lift, self.fuse = nn.ModuleList(), nn.ModuleList()
        for i in range(len(widths) - 1, 0, -1):
            self.lift.append(conv(widths[i], widths[i - 1], act=False))
            self.fuse.append(Block(widths[i - 1], 5 if i > 1 else 3, 2 if i > 1 else 1))
        self.head = nn.Conv2d(widths[0], OUTPUTS * 4, 1)

    def forward(self, x):
        skips = []
        for down, stage in zip(self.down, self.stages):
            x = stage(down(x))
            skips.append(x)
        for i, (lift, fuse) in enumerate(zip(self.lift, self.fuse)):
            skip = skips[-2 - i]
            x = fuse(nn.functional.interpolate(lift(x), scale_factor=2, mode="nearest") + skip)
        return nn.functional.pixel_shuffle(self.head(x), 2)


if __name__ == "__main__":
    net = Net()
    print(sum(p.numel() for p in net.parameters()) / 1e6, "M parameters")
    print(net(torch.zeros(1, 3, 64, 96)).shape)
