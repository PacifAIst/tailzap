"""Runs the two face networks with Google's own engine and writes what it answers to face.json.

tz-face has an engine of its own and must give the same answers. This only needs to run again if the
networks change: pip install ai-edge-litert numpy && python vectors/face.py
"""

import json
from pathlib import Path

import numpy as np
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


def numbers(values):
    return [round(float(value), 4) for value in values]


sure, boxes = run("detect", 128, 2, -1)
present, points = run("landmark", 192, 1, 0)
(HERE / "face.json").write_text(
    json.dumps(
        {
            "detect": {
                "sure": numbers(sure),
                # Sixteen numbers for each guess. One guess of forty is enough.
                "boxes": {str(n): numbers(boxes[n * 16 : n * 16 + 16]) for n in range(0, 896, 40)},
            },
            "landmark": {"present": numbers(present), "points": numbers(points)},
        }
    )
    + "\n"
)
