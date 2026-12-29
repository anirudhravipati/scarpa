#!/usr/bin/env python3
"""Generate the committed 10,000-element spine fixture, deterministically.

The fixture is the Phase 6 families example (examples/office-archetype-families
.scarpa.json: 39 types, 479 instances) extended with `meet-partition` wall
instances on a 6 m grid outside the building until the building declares
exactly 10,000 family instances. Only the declared resource budget is raised
in the generated copy; the committed base fixture is never modified.

Every byte is a pure function of the base fixture and the target count: no
clock, no randomness, no environment. Running the script twice writes the same
bytes (`--check` asserts it against the committed files).

    python scripts/spine_fixture.py --out examples/spine
    python scripts/spine_fixture.py --check examples/spine

Writes `spine-10k.scarpa.json` (the generated model text, import form) and
`spine-10k.scarpa` (the authored SCMB binary, produced by the scarpa CLI: pass
`--exe build\\scarpa-spine.exe`).
"""
import argparse
import hashlib
import json
import os
import subprocess
import sys

BASE = os.path.join("examples", "office-archetype-families.scarpa.json")
TARGET = 10000
GRID_UM = 6_000_000
Y_ORIGIN_UM = 100_000_000
SUFFIX = "\n  ]\n}"


def build_json(base_text: str, target: int) -> str:
    if not base_text.endswith(SUFFIX):
        raise SystemExit("unexpected families fixture suffix")
    base_count = base_text.count('"type_id":')
    extra = target - base_count
    if extra < 0:
        raise SystemExit(f"target {target} is smaller than the base fixture ({base_count} instances)")
    prefix = base_text[: -len(SUFFIX)]
    prefix = prefix.replace('"max_entities": 16384', '"max_entities": 1000000')
    prefix = prefix.replace('"max_component_records": 131072', '"max_component_records": 20000000')
    parts = [prefix]
    nl = "\n"
    for i in range(extra):
        x = (i % 100) * GRID_UM
        y = Y_ORIGIN_UM + (i // 100) * GRID_UM
        ident = "scale-part-%06d" % (i + 1)
        parts.append(
            f',{nl}    {{"id":"{ident}","type_id":"meet-partition","level_id":"ground",'
            f'"frame":{{"origin_um":{{"x_um":{x},"y_um":{y},"z_um":0}},"yaw_millidegrees":0}}}}'
        )
    parts.append(SUFFIX)
    return "".join(parts)


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default=os.path.join("examples", "spine"))
    parser.add_argument("--target", type=int, default=TARGET)
    parser.add_argument("--exe", default="")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    with open(BASE, "r", encoding="utf-8", newline="") as handle:
        base_text = handle.read()
    text = build_json(base_text, args.target)
    model = json.loads(text)
    instances = model.get("instances", [])
    if len(instances) != args.target:
        raise SystemExit(f"generated model declares {len(instances)} instances, expected {args.target}")

    json_path = os.path.join(args.out, f"spine-{args.target // 1000}k.scarpa.json")
    scarpa_path = os.path.join(args.out, f"spine-{args.target // 1000}k.scarpa")
    if args.check:
        with open(json_path, "r", encoding="utf-8", newline="") as handle:
            if handle.read() != text:
                print(f"DIFFERS: {json_path}")
                return 1
        print(f"ok {json_path} {sha256_file(json_path)}")
        if os.path.exists(scarpa_path):
            print(f"ok {scarpa_path} {sha256_file(scarpa_path)}")
        return 0

    os.makedirs(args.out, exist_ok=True)
    with open(json_path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text)
    print(f"wrote {json_path} ({os.path.getsize(json_path)} bytes) sha256 {sha256_file(json_path)}")
    if args.exe:
        result = subprocess.run([args.exe, "load", json_path, scarpa_path])
        if result.returncode != 0:
            print(f"scarpa load failed with exit {result.returncode}")
            return result.returncode
        print(f"wrote {scarpa_path} ({os.path.getsize(scarpa_path)} bytes) sha256 {sha256_file(scarpa_path)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
