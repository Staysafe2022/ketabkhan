"""The pronunciation model's decoder with a memory (g2p-model/g2p_decoder_memory.onnx, made from g2p_decoder.onnx).

The decoder as it was exported works through every letter it has written once more for each new one. Here one step takes only the
newest letter, and the keys and values of the earlier ones (self-attention) and of the text (cross-attention) as they came out of
the step before. The weights are the same file (g2p_decoder.onnx.data), and so are the numbers it computes. The text is given to
the first step alone: the later ones get a text of no letters and the remembered keys and values.
Needs nothing but Python:  python3 tools/build_g2p_memory.py g2p_decoder.onnx g2p_decoder_memory.onnx
"""
import hashlib
import sys

SOURCE = "fa80894dbe8fbc353356af8c589bb0a12181a56404540eadbcd2a462917a0e69"


def read_varint(b, i):
    shift = value = 0
    while True:
        c = b[i]
        i += 1
        value |= (c & 127) << shift
        shift += 7
        if c < 128:
            return value, i


def varint(n):
    out = bytearray()
    while True:
        c = n & 127
        n >>= 7
        out.append(c | (128 if n else 0))
        if not n:
            return bytes(out)


def parse(b):
    """A protobuf message as a list of (field, kind, value)"""
    i, out = 0, []
    while i < len(b):
        key, i = read_varint(b, i)
        field, kind = key >> 3, key & 7
        if kind == 0:
            value, i = read_varint(b, i)
        else:
            size = {1: 8, 5: 4}.get(kind)
            if size is None:
                size, i = read_varint(b, i)
            value = bytes(b[i:i + size])
            i += size
        out.append((field, kind, value))
    return out


def build(message):
    out = bytearray()
    for field, kind, value in message:
        out += varint(field << 3 | kind)
        out += varint(value) if kind == 0 else (varint(len(value)) if kind == 2 else b"") + value
    return bytes(out)


def of(message, field):
    return [v for f, _, v in message if f == field]


def node(op, inputs, outputs, **ints):
    attrs = [(5, 2, build([(1, 2, k.encode()), (3, 0, v), (20, 0, 2)])) for k, v in ints.items()]
    return build([(1, 2, n.encode()) for n in inputs] + [(2, 2, n.encode()) for n in outputs] + [(4, 2, op.encode())] + attrs)


def value_info(name, kind, shape):
    dims = [(1, 2, build([(1, 0, d)] if isinstance(d, int) else [(2, 2, d.encode())])) for d in shape]
    return build([(1, 2, name.encode()), (2, 2, build([(1, 2, build([(1, 0, kind), (2, 2, build(dims))]))]))])


def main(source, dest):
    data = open(source, "rb").read()
    if hashlib.sha256(data).hexdigest() != SOURCE:
        raise SystemExit("this is another decoder than the one these changes were made for")
    model = parse(data)
    graph = parse(of(model, 7)[0])
    nodes = [parse(n) for n in of(graph, 1)]
    # what is remembered: (name, the node output that makes it), as [1, 6 heads, letters, 64]
    kept = [("k0", "transpose_1"), ("v0", "transpose_2"), ("k1", "transpose_9"), ("v1", "transpose_10"),
            ("ck0", "transpose_5"), ("cv0", "transpose_6"), ("ck1", "transpose_13"), ("cv1", "transpose_14")]
    rename = {made: "new_" + name for name, made in kept}
    # the newest letter sees every earlier one, and every letter of the text: no mask is left (it added 0)
    unmasked = {"where_1": "unsqueeze_26", "val_199": "val_198", "val_312": "val_311"}
    skip = {"val_0", "sym_size_int_14", "unsqueeze_24", "where_1", "val_199", "val_312"}
    out = []
    for n in nodes:
        if of(n, 2)[0].decode() in skip:
            continue
        op, made = of(n, 4)[0].decode(), of(n, 2)[0].decode()
        inputs = [unmasked.get(x.decode(), x.decode()) for x in of(n, 1)]
        out.append([made, inputs, [(f, k, v) for f, k, v in n if f in (4, 5)]])
        out[-1][0] = rename.get(made, made)
    done = []
    for made, inputs, rest in out:
        done.append((made, build([(1, 2, i.encode()) for i in inputs] + [(2, 2, made.encode())] + rest)))
    by_new = {rename[made]: (name, made) for name, made in kept}
    ordered = []
    for made, n in done:
        ordered.append((made, n))
        if made in by_new:
            name, old = by_new[made]
            ordered.append((old, node("Concat", ["past_" + name, made], [old], axis=2)))
    # the number of letters up to the newest one, and its own place, the last
    ordered = [("length_1", node("Shape", ["transpose_1"], ["length_1"], start=2, end=3)),
               ("sym_size_int_14", node("Squeeze", ["length_1"], ["sym_size_int_14"])),
               ("place", node("Sub", ["length_1", "val_10"], ["place"])),
               ("unsqueeze_24", node("Unsqueeze", ["place", "val_10"], ["unsqueeze_24"]))] + ordered
    # nothing that no longer leads to an answer, and every node after what it reads
    results = ["logits"] + [made for _, made in kept]
    makes = {}
    for _, n in ordered:
        for o in of(parse(n), 2):
            makes[o.decode()] = n
    order, seen = [], set()

    def need(name):
        n = makes.get(name)
        if n is None or n in seen:
            return
        seen.add(n)
        for i in of(parse(n), 1):
            need(i.decode())
        order.append(n)

    for r in results:
        need(r)
    used = {i for n in order for i in of(parse(n), 1)}
    past = lambda name, letters: value_info(name, 1, [1, 6, letters, 64])
    new_graph = [(1, 2, n) for n in order] + [(2, 2, b"g2p decoder with a memory")]
    new_graph += [(5, 2, t) for t in of(graph, 5) if of(parse(t), 8)[0] in used]
    new_graph += [(11, 2, value_info("decoder_input_ids", 7, [1, 1])), (11, 2, value_info("encoder_hidden", 1, [1, "text", 512]))]
    new_graph += [(11, 2, past("past_" + name, "told" if name[0] == "c" else "said")) for name, _ in kept]
    new_graph += [(12, 2, value_info("logits", 1, [1, 1, 384]))]
    new_graph += [(12, 2, past(made, "all_told" if name[0] == "c" else "all_said")) for name, made in kept]
    keep = [(f, k, v) for f, k, v in model if f in (1, 8)]
    open(dest, "wb").write(build(keep + [(7, 2, build(new_graph))]))


main(*sys.argv[1:])
