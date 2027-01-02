"""Extend the shipped eight-frame Mimi graph to sixteen frames."""
import hashlib
import sys
from pathlib import Path
import numpy as np
import onnx
from onnx import numpy_helper

source, dest = map(Path, sys.argv[1:])
if hashlib.sha256(source.read_bytes()).hexdigest() != "cd90d74221c6c797757eb25d6a592538ff4ac6d57018be833eb1ae4c4d6b3b7a":
    raise ValueError("unexpected source decoder")
model = onnx.load(source, load_external_data=False)
for tensor in model.graph.initializer:
    if tensor.name in {"val_96", "val_127", "val_153", "val_245", "val_10", "val_13_k"}:
        old = numpy_helper.to_array(tensor)
        value = np.where(old == 128, 256, old)
    elif tensor.name in {"arange_1", "view_11", "val_29_k"}:
        old = numpy_helper.to_array(tensor)
        value = np.arange(256, dtype=old.dtype).reshape(tuple(256 if n == 128 else n for n in old.shape))
    elif tensor.name in {"val_519", "val_640", "val_760"}:
        old = numpy_helper.to_array(tensor)
        value = old + old.flat[0]
    else:
        continue
    tensor.CopyFrom(numpy_helper.from_array(value, tensor.name))
model.graph.input[0].type.tensor_type.shape.dim[1].dim_value = 16
model.graph.output[0].type.tensor_type.shape.dim[2].dim_value = 30720
onnx.save(model, dest)
