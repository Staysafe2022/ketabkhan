"""Remove redundant KV-cache copies from the shipped Parsigo ONNX graphs.

Usage: python tools/optimize_parsigo_cache.py {decoder,flow,flow-split} SOURCE OPTIMIZED
The decoder's external weights must retain their original filename.
"""

import argparse
import hashlib
from pathlib import Path

import onnx
from onnx import helper

ORIGINAL_HASH = {
    "decoder": "1058f97ddc1eaf97a410d38160ab4d20519ccec916c262f1c3cac63ba355bbac",
    "flow": "cc486d25ee80ad0f710204a5e1cdbbdfd301ddac4831f95fbc7b5b372aad7a47",
    "flow-split": "f226994debdc895f4d6fd15013a125be78f073a1a99dc3f8602f1e198abe5a43",
}


def producers(graph):
    return {output: node for node in graph.node for output in node.output}


def decoder_prefixes(graph):
    nodes = producers(graph)
    for full, past, newest, suffix, update, used in (
        ("cat", "slice_11", "stack_2", "slice_12", "kv0", "slice_14"),
        ("cat_1", "slice_15", "stack_5", "slice_16", "kv1", "slice_18"),
    ):
        # Attention reads only the written prefix. The host writes back just
        # the new entries, so neither consumer needs the unused suffix.
        concat = nodes[full]
        del concat.input[:]
        concat.input.extend([past, newest])
        concat.output[0] = used
        nodes[update].CopyFrom(helper.make_node("Identity", [newest], [update], name="return_" + update))
        graph.node.remove(nodes[used])
        graph.node.remove(nodes[suffix])
    for value in list(graph.value_info):
        if value.name in {"cat", "cat_1", "slice_12", "slice_16"}:
            graph.value_info.remove(value)


def flow_prefixes(graph):
    nodes = producers(graph)
    for name in ("select_16", "select_28", "select_40", "select_52", "select_64"):
        # A layer's old cache comes from the input. The preceding layers'
        # updates affect only their own slots.
        nodes[name].input[0] = "cache"
    for name in (
        "slice_7", "slice_8", "slice_15", "slice_16", "slice_23", "slice_24",
        "slice_31", "slice_32", "slice_39", "slice_40", "slice_47", "slice_48",
    ):
        prefix = nodes[name]
        concat = nodes[prefix.input[0]]
        prefix.CopyFrom(helper.make_node(
            "Concat", list(concat.input[:2]), [name], axis=0, name="prefix_" + name,
        ))

    # Remove full-cache intermediates made unreachable by the rewrites.
    live = {output.name for output in graph.output}
    for node in reversed(list(graph.node)):
        if live.intersection(node.output):
            live.update(node.input)
        else:
            graph.node.remove(node)
    for entries in (graph.initializer, graph.value_info):
        for value in list(entries):
            if value.name not in live:
                entries.remove(value)


def split_flow_cache(graph):
    # Rust already supports one cache tensor per layer. Feed these directly
    # to avoid gathering six full cache tensors on each generated frame.
    cache = next(value for value in graph.input if value.name == "cache")
    layers = ("select_4", "select_16", "select_28", "select_40", "select_52", "select_64")
    nodes = producers(graph)
    graph.input.remove(cache)
    for layer, output in enumerate(layers):
        name = f"c{layer}"
        graph.input.append(helper.make_tensor_value_info(name, onnx.TensorProto.FLOAT, [2, 384, 16, 64]))
        graph.node.remove(nodes[output])
        for node in graph.node:
            for index, value in enumerate(node.input):
                if value == output:
                    node.input[index] = name
        for value in list(graph.value_info):
            if value.name == output:
                graph.value_info.remove(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("graph", choices=ORIGINAL_HASH)
    parser.add_argument("original", type=Path)
    parser.add_argument("optimized", type=Path)
    args = parser.parse_args()
    if hashlib.sha256(args.original.read_bytes()).hexdigest() != ORIGINAL_HASH[args.graph]:
        parser.error("unexpected source graph checksum")
    model = onnx.load(args.original, load_external_data=False)
    transform = {"decoder": decoder_prefixes, "flow": flow_prefixes, "flow-split": split_flow_cache}[args.graph]
    transform(model.graph)
    onnx.save(model, args.optimized)
    onnx.checker.check_model(args.optimized)


if __name__ == "__main__":
    main()
