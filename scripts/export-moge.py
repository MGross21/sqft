# /// script
# requires-python = ">=3.10,<3.14"
# dependencies = ["torch==2.*", "torchvision", "numpy>=2", "scipy", "opencv-python-headless", "huggingface-hub", "utils3d_moge @ git+https://github.com/EasternJournalist/utils3d-moge.git@62f09d58509485564e24d5d9f6aac9ee9ebc0c37", "onnx", "onnxruntime"]
# [[tool.uv.index]]
# url = "https://download.pytorch.org/whl/cpu"
# name = "pytorch-cpu"
# explicit = true
# [tool.uv.sources]
# torch = { index = "pytorch-cpu" }
# torchvision = { index = "pytorch-cpu" }
# ///
"""Trim and quantise MoGe-2 ViT-S for sqft: export-moge.py WORKDIR OUTPUT.onnx

Input `image`: RGB in 0..1, [1, 3, 14 rows, 14 cols]. Outputs `points`: [1, 3, 8 rows, 8 cols] holding x/z, y/z and ln z up to a depth shift, and `scale`: metres per unit.
"""

import hashlib
import io
import os
import sys
import tarfile
import urllib.request
from pathlib import Path

os.environ["XFORMERS_DISABLED"] = "1"

import numpy as np
import onnx
import torch
import torch.nn as nn
import torch.nn.functional as F
from onnx import TensorProto, helper, numpy_helper
from onnxruntime.quantization import QuantType, quantize_dynamic

CODE = "https://codeload.github.com/microsoft/MoGe/tar.gz/7ff472ddecc2f05fa2efc5396337b3e0de5f7247"
WEIGHTS = "https://huggingface.co/microsoft/moge-2-vits-normal/resolve/3e105a1bb4e1b8e432f7533703854b9397fd8905/model.pt"
WEIGHTS_SHA256 = "79a16621928c2bf0ed04659218c55c01075e950507f40bb3332fb4c873d3e1dc"

# Weights of low-resolution neighbours -1, 0, 1 behind each 3-tap position after 2x bilinear upsampling, averaged over both output pixels.
POOL = torch.tensor([[1.0, 0.25, 0.0], [1.0, 1.5, 1.0], [0.0, 0.25, 1.0]]) / 2


def pooled(upsample_then_conv: nn.Sequential) -> nn.Conv2d:
    """Same result as upsampling by 2, convolving and averaging 2x2 blocks."""
    conv = upsample_then_conv[1]
    out = nn.Conv2d(conv.in_channels, conv.out_channels, 3, padding=1, padding_mode="replicate")
    out.weight.data = torch.einsum("ia,ocab,jb->ocij", POOL, conv.weight.data, POOL)
    out.bias.data = conv.bias.data
    return out


class Points(nn.Module):
    def __init__(self, model):
        super().__init__()
        self.encoder, self.neck = model.encoder, model.neck
        self.head, self.scale = model.points_head, model.scale_head
        self.neck.resamplers[3] = pooled(self.neck.resamplers[3])
        self.head.resamplers[3] = pooled(self.head.resamplers[3])

    def forward(self, image):
        rows, cols = image.shape[2] // 14, image.shape[3] // 14
        x = (image - self.encoder.image_mean) / self.encoder.image_std
        layers = self.encoder.backbone.get_intermediate_layers(
            x, n=self.encoder.intermediate_layers, return_class_token=True
        )
        x = sum(
            project(feature.permute(0, 2, 1).reshape(1, -1, rows, cols))
            for project, (feature, _) in zip(self.encoder.output_projections, layers)
        )
        diagonal = (rows * rows + cols * cols) ** 0.5

        def grid(level):
            k = 2**level
            u = ((torch.arange(cols * k) + 0.5) * 2 / k - cols) / diagonal
            v = ((torch.arange(rows * k) + 0.5) * 2 / k - rows) / diagonal
            u = u.reshape(1, 1, 1, -1).expand(1, 1, rows * k, cols * k)
            v = v.reshape(1, 1, -1, 1).expand(1, 1, rows * k, cols * k)
            return torch.cat([u, v], dim=1)

        grids = [grid(level) for level in (0, 1, 2, 3, 3)]
        features = self.neck([torch.cat([x, grids[0]], dim=1), *grids[1:]])
        return self.head(features)[-1], self.scale(layers[-1][1]).exp()


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url) as r:
        return r.read()


def halve(path: str):
    """Stores the remaining large f32 weights as f16."""
    model = onnx.load(path)
    casts = []
    for t in model.graph.initializer:
        if t.data_type == TensorProto.FLOAT and np.prod(t.dims) > 1024:
            name = t.name
            t.CopyFrom(numpy_helper.from_array(numpy_helper.to_array(t).astype(np.float16), name + ".half"))
            casts.append(helper.make_node("Cast", [t.name], [name], to=TensorProto.FLOAT))
    nodes = casts + list(model.graph.node)
    del model.graph.node[:]
    model.graph.node.extend(nodes)
    onnx.save(model, path)


def main(work: Path, output: Path):
    work.mkdir(parents=True, exist_ok=True)
    if not (work / "moge").exists():
        with tarfile.open(fileobj=io.BytesIO(fetch(CODE))) as tar:
            for member in tar.getmembers():
                member.name = member.name.partition("/")[2]
                if member.name.startswith("moge/"):
                    tar.extract(member, work, filter="data")
    weights = work / "moge-2-vits-normal.pt"
    if not weights.exists():
        weights.write_bytes(fetch(WEIGHTS))
    if hashlib.sha256(weights.read_bytes()).hexdigest() != WEIGHTS_SHA256:
        sys.exit(f"{weights} is damaged")

    sys.path.insert(0, str(work))
    from moge.model.v2 import MoGeModel

    model = MoGeModel.from_pretrained(str(weights)).eval()
    model.onnx_compatible_mode = True
    full = str(work / "points.onnx")
    image = torch.rand(1, 3, 14 * 32, 14 * 24)
    with torch.no_grad():
        want = model(image, 768)
        points = want["points"].permute(0, 3, 1, 2)
        net = Points(model).eval()
        got, scale = net(image)
        got = F.interpolate(got[:, 2:].exp(), image.shape[2:], mode="bilinear")
        print("depth differs by", (got / points[:, 2:] - 1).abs().median().item())
        print("scale", scale.item(), "was", want["metric_scale"].item())
        torch.onnx.export(
            net,
            (image,),
            full,
            input_names=["image"],
            output_names=["points", "scale"],
            dynamic_axes={"image": {2: "height", 3: "width"}, "points": {2: "rows", 3: "cols"}},
            opset_version=17,
            dynamo=False,
        )
    # Seven-bit weights: rten's kernel for older x86 chips overflows on full eight-bit ones.
    quantize_dynamic(
        full,
        str(output),
        op_types_to_quantize=["MatMul", "Gemm"],
        per_channel=True,
        reduce_range=True,
        weight_type=QuantType.QInt8,
        extra_options={"MatMulConstBOnly": True},
    )
    halve(str(output))
    print(output, output.stat().st_size, hashlib.sha256(output.read_bytes()).hexdigest())


main(Path(sys.argv[1]), Path(sys.argv[2]))
