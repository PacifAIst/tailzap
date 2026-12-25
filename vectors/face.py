# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only

"""Runs the three networks with Google's own engine and writes what it answers to face.json.

tz-face has an engine of its own and must give the same answers. This only needs to run again if the
networks change: pip install ai-edge-litert numpy && python vectors/face.py
"""

import json
from pathlib import Path

import flatbuffers
import numpy as np
from ai_edge_litert import schema_py_generated as schema
from ai_edge_litert.interpreter import Interpreter

HERE = Path(__file__).parent


def pattern(side):
    """A picture that keeps every part of a network busy. The Rust test makes the same one."""
    y, x, color = np.meshgrid(np.arange(side), np.arange(side), np.arange(3), indexing="ij")
    return (x * 3 + y * 5 + color * 60 + (x * y) % 97) % 256


def run(name, side, scale, black):
    network = Interpreter(str(HERE.parent / f"crates/tz-face/models/{name}.tflite"))
    network.allocate_tensors()
    picture = (pattern(side) / 255 * scale + black).astype(np.float32)
    network.set_tensor(network.get_input_details()[0]["index"], picture[None])
    network.invoke()
    answers = [network.get_tensor(output["index"]) for output in network.get_output_details()]
    return sorted((answer.reshape(-1) for answer in answers), key=len)


def person():
    """The last two steps are a special one of Google's, which this engine does not know, and one that
    only turns every answer into a share. So stop before them, and do the special one here."""
    file = (HERE.parent / "crates/tz-face/models/person.tflite").read_bytes()
    model = schema.ModelT.InitFromObj(schema.Model.GetRootAsModel(file, 0))
    graph = model.subgraphs[0]
    special = graph.operators[-2]
    before, weights, start = (graph.tensors[at] for at in special.inputs)
    graph.operators, graph.outputs = graph.operators[:-2], [special.inputs[0]]
    # These two are stored with 16 bits, and an earlier step makes them larger.
    packed = {step.outputs[0]: step.inputs[0] for step in graph.operators if len(step.inputs) == 1}
    fixed = [
        np.frombuffer(bytes(model.buffers[graph.tensors[packed[at]].buffer].data), np.float16)
        for at in special.inputs[1:]
    ]
    builder = flatbuffers.Builder(1 << 20)
    builder.Finish(model.Pack(builder), b"TFL3")
    network = Interpreter(model_content=bytes(builder.Output()))
    network.allocate_tensors()
    picture = (pattern(256) / 255).astype(np.float32)
    network.set_tensor(network.get_input_details()[0]["index"], picture[None])
    network.invoke()
    small = network.get_tensor(network.get_output_details()[0]["index"])[0]
    weights = fixed[0].reshape(2, 2, 16).astype(np.float32)
    # Every point becomes four.
    large = np.einsum("yxc,abc->yaxb", small, weights).reshape(256, 256) + fixed[1][0]
    return large.reshape(-1)


def numbers(values):
    return [round(float(value), 4) for value in values]


sure, boxes = run("detect", 128, 2, -1)
present, points = run("landmark", 192, 1, 0)
mask = person()
(HERE / "face.json").write_text(
    json.dumps(
        {
            "detect": {
                "sure": numbers(sure),
                # Sixteen numbers for each guess. One guess of forty is enough.
                "boxes": {str(n): numbers(boxes[n * 16 : n * 16 + 16]) for n in range(0, 896, 40)},
            },
            "landmark": {"present": numbers(present), "points": numbers(points)},
            # Before they become shares. One of 397 is enough.
            "person": {str(at): round(float(mask[at]), 4) for at in range(0, len(mask), 397)},
        }
    )
    + "\n"
)
