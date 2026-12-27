"""Writes trained weights as an ONNX model whose large weights are stored in 8 bits.

python export.py out.pt plan-reader.onnx && rten-convert plan-reader.onnx plan-reader.rten
"""

import sys

import numpy as np
import onnx
import torch
from onnx import helper, numpy_helper

from net import Net


def shrink(model):
    """Weights become int8 with one scale per output channel, unpacked to floats when loaded."""
    graph = model.graph
    names = {i: n for n in graph.node if n.op_type == "Conv" for i in n.input[1:2]}
    for init in list(graph.initializer):
        w = numpy_helper.to_array(init)
        if init.name not in names or w.size < 512:
            continue
        scale = np.maximum(np.abs(w).reshape(len(w), -1).max(1), 1e-8) / 127
        q = np.round(w / scale.reshape(-1, *[1] * (w.ndim - 1))).astype(np.int8)
        graph.initializer.remove(init)
        graph.initializer.extend([
            numpy_helper.from_array(q, init.name + "_q"),
            numpy_helper.from_array(scale.astype(np.float32), init.name + "_scale"),
            numpy_helper.from_array(np.zeros(len(w), np.int8), init.name + "_zero"),
        ])  # fmt: skip
        inputs = [init.name + s for s in ("_q", "_scale", "_zero")]
        graph.node.insert(0, helper.make_node("DequantizeLinear", inputs, [init.name], axis=0))
    return model


def main(weights, target):
    net = Net()
    net.load_state_dict(torch.load(weights, weights_only=True, map_location="cpu"))
    axes = {"image": {2: "height", 3: "width"}, "scores": {2: "height", 3: "width"}}
    torch.onnx.export(
        net.eval(), torch.zeros(1, 3, 256, 320), target, opset_version=17, dynamo=False,
        input_names=["image"], output_names=["scores"], dynamic_axes=axes,
    )  # fmt: skip
    model = shrink(onnx.load(target))
    onnx.checker.check_model(model)
    onnx.save(model, target)


if __name__ == "__main__":
    main(*sys.argv[1:])
