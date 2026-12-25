#!/usr/bin/env python3
"""Makes the sample's person out of Quaternius' Universal Animation Library (CC0 1.0).

    git lfs pull --include bevyrrowind/assets/animation/quaternius/UAL1_RM.glb
    python3 superfargoth/tools/make_sample_person.py bevyrrowind/assets/animation/quaternius/UAL1_RM.glb \
        superfargoth/crates/sf_sample/base/assets/models/person.glb

Keeps the figure and the clips named below; leaves out what the sample has no use for: texture coordinates, scales, and
every key of a joint that never moves in a clip. Needs only Python's own library.
"""
import json
import struct
import sys

CLIPS = ["Idle_Loop", "Walk_Loop", "Jog_Fwd_Loop", "Sprint_Loop", "Jump_Loop", "Swim_Idle_Loop", "Swim_Fwd_Loop", "Idle_Talking_Loop"]
ATTRIBUTES = ["POSITION", "NORMAL", "JOINTS_0", "WEIGHTS_0"]
SIZE = {5121: 1, 5123: 2, 5125: 4, 5126: 4}
FORMAT = {5121: "B", 5123: "H", 5125: "I", 5126: "f"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
STILL = 1e-4


def main(source, target):
    data = open(source, "rb").read()
    length = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:20 + length])
    binary = data[28 + length:]

    def read(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        width, kind = WIDTH[a["type"]], a["componentType"]
        start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        step = view.get("byteStride", width * SIZE[kind])
        return a, [struct.unpack_from(f"<{width}{FORMAT[kind]}", binary, start + i * step) for i in range(a["count"])]

    out, views, accessors, made = bytearray(), [], [], {}

    def write(rows, like, kind=None):
        kind = kind or like["componentType"]
        while len(out) % 4:
            out.append(0)
        start = len(out)
        for row in rows:
            out.extend(struct.pack(f"<{len(row)}{FORMAT[kind]}", *row))
        views.append({"buffer": 0, "byteOffset": start, "byteLength": len(out) - start})
        entry = {"bufferView": len(views) - 1, "componentType": kind, "count": len(rows), "type": like["type"]}
        if "min" in like:
            entry["min"], entry["max"] = [list(f(c) for c in zip(*rows)) for f in (min, max)]
        accessors.append(entry)
        return len(accessors) - 1

    def keep(index):
        if index not in made:
            a, rows = read(index)
            made[index] = write(rows, a)
        return made[index]

    for mesh in doc["meshes"]:
        for part in mesh["primitives"]:
            part["attributes"] = {name: keep(part["attributes"][name]) for name in ATTRIBUTES}
            a, rows = read(part["indices"])
            part["indices"] = write(rows, a, 5123)
    for skin in doc["skins"]:
        skin["inverseBindMatrices"] = keep(skin["inverseBindMatrices"])

    clips = {a["name"]: a for a in doc["animations"]}
    doc["animations"] = []
    for name in CLIPS:
        channels, samplers = [], []
        for channel in clips[name]["channels"]:
            where = channel["target"]
            if where["path"] == "scale":
                continue
            sampler = clips[name]["samplers"][channel["sampler"]]
            (times, keys), (values, rows) = read(sampler["input"]), read(sampler["output"])
            rest = doc["nodes"][where["node"]].get(where["path"], [0, 0, 0, 1][-len(rows[0]):] if len(rows[0]) == 4 else [0, 0, 0])
            if all(abs(a - b) < STILL for row in rows for a, b in zip(row, rows[0])):
                if where["path"] == "translation" and all(abs(a - b) < STILL for a, b in zip(rows[0], rest)):
                    continue
                keys, rows = [keys[0], keys[-1]], [rows[0], rows[0]]
                times = write(keys, times)
            else:
                times = keep(sampler["input"])
            samplers.append({"input": times, "output": write(rows, values), "interpolation": sampler.get("interpolation", "LINEAR")})
            channels.append({"sampler": len(samplers) - 1, "target": where})
        doc["animations"].append({"name": name, "channels": channels, "samplers": samplers})

    while len(out) % 4:
        out.append(0)
    doc.update(accessors=accessors, bufferViews=views, buffers=[{"byteLength": len(out)}])
    doc["asset"] = {"version": "2.0", "copyright": "Quaternius, CC0 1.0", "generator": "make_sample_person.py"}
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(target, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(out)))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(out), b"BIN\0") + bytes(out))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
