"""Generate Kinetra's deterministic fixed-shape ONNX motion-policy fixture."""

from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper


def build_model() -> onnx.ModelProto:
    """Build a linear delta controller: output = target_pose - current_pose."""
    weights = np.array(
        [
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        dtype=np.float32,
    )
    graph = helper.make_graph(
        [helper.make_node("MatMul", ["motion_input", "weights"], ["motion_output"])],
        "kinetra_motion_delta_policy",
        [helper.make_tensor_value_info("motion_input", TensorProto.FLOAT, [1, 6])],
        [helper.make_tensor_value_info("motion_output", TensorProto.FLOAT, [1, 3])],
        [numpy_helper.from_array(weights, name="weights")],
    )
    model = helper.make_model(
        graph,
        producer_name="kinetra",
        producer_version="0.3.0",
        opset_imports=[helper.make_opsetid("", 13)],
    )
    model.ir_version = 10
    onnx.checker.check_model(model)
    return model


def main() -> None:
    destination = Path(__file__).resolve().parents[1] / "resources" / "motion_delta_v1.onnx"
    destination.write_bytes(build_model().SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
