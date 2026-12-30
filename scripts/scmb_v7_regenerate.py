#!/usr/bin/env python3
"""Re-encode the committed SCMB binaries from schema 6 to schema 7, deterministically.

Every authored `.scarpa` binary under `examples/` (the set is the
`examples/` paths from `git ls-files "*.scarpa"`) is decoded and re-encoded through the
Scarpa CLI built from the schema-7 source. The pinned schema-6 fixture
`tests/fixtures/insulated-wall.v6.scarpa` is deliberately NOT re-encoded: it
must stay schema 6 so the frozen v6 decoder and the migration stay tested
(`tests/scmb_tests.blood` pins its bytes).

    scarpa load OLD.scarpa NEW.scarpa

`load` sniffs the SCMB magic, decodes the old bytes through the frozen
schema-6 reader (`scarpa.scmb_v6.decode_building_v6`), migrates the model with
`scarpa.model.migrate_v6_to_v7`, validates it, and writes the canonical
schema-7 bytes through `encode_checked` and the atomic save path. Nothing is
inferred from JSON and no clock, randomness or environment enters any byte.

Before a file is replaced the script checks, for that file:

  * `scarpa export-json OLD.scarpa old.json` and
    `scarpa export-json NEW.scarpa new.json` produce byte-identical JSON —
    the old bytes decoded through the pinned schema-6 path and the new bytes
    decoded through the schema-7 reader are the same building (the JSON debug
    export carries every declared field, so equal text is equal building, and
    `export-json` itself re-reads the text to the same design digest);
  * `scarpa open OLD.scarpa` and `scarpa open NEW.scarpa` print the same line,
    including the same design hash.

Usage (from the repository root, with the schema-7 executable built):

    blood build -o build/scarpa.exe
    python scripts/scmb_v7_regenerate.py --exe build/scarpa.exe

`--check` writes nothing: it regenerates each committed binary to a temporary
file through the CLI and requires the committed bytes to match (so after the
regeneration the committed v7 set is proven to be the code's output).

Every byte is deterministic: running the script twice writes the same bytes;
`--check` asserts the committed set against the code.
"""
import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def committed_binaries() -> list:
    """The authored binaries under examples/; the pinned `.v6.scarpa` fixture
    under tests/fixtures/ is deliberately excluded, because write mode would
    replace its schema-6 bytes with a schema-7 re-encoding."""
    result = subprocess.run(
        ["git", "ls-files", "*.scarpa"],
        check=True,
        capture_output=True,
        text=True,
    )
    return [
        line.strip()
        for line in result.stdout.splitlines()
        if line.strip() and line.strip().startswith("examples/") and not line.strip().endswith(".v6.scarpa")
    ]


def run_cli(exe: str, args: list, what: str) -> str:
    result = subprocess.run([exe] + args, capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(
            f"{what} failed with exit {result.returncode}: {exe} {' '.join(args)}\n"
            f"{result.stdout}{result.stderr}"
        )
    return result.stdout


def open_line(exe: str, path: str) -> str:
    """The `scarpa open` register line, which names the design hash."""
    for line in run_cli(exe, ["open", path], "scarpa open").splitlines():
        if line.startswith("Opened "):
            return line.strip()
    raise SystemExit(f"scarpa open {path} printed no Opened line")


def regenerate_one(exe: str, path: str, workdir: str, check: bool) -> tuple:
    old_bytes = open(path, "rb").read()
    old_sha = sha256_bytes(old_bytes)
    staged_old = os.path.join(workdir, "old.scarpa")
    new_path = os.path.join(workdir, "new.scarpa")
    with open(staged_old, "wb") as handle:
        handle.write(old_bytes)

    # old bytes -> frozen v6 decoder -> migrate_v6_to_v7 -> canonical v7 bytes
    run_cli(exe, ["load", staged_old, new_path], "scarpa load")
    new_bytes = open(new_path, "rb").read()
    new_sha = sha256_bytes(new_bytes)

    # Verify: the same building through the pinned v6 path and the v7 reader.
    old_json = os.path.join(workdir, "old.json")
    new_json = os.path.join(workdir, "new.json")
    run_cli(exe, ["export-json", staged_old, old_json], "scarpa export-json (old)")
    run_cli(exe, ["export-json", new_path, new_json], "scarpa export-json (new)")
    with open(old_json, "rb") as handle:
        old_json_bytes = handle.read()
    with open(new_json, "rb") as handle:
        new_json_bytes = handle.read()
    if old_json_bytes != new_json_bytes:
        raise SystemExit(
            f"{path}: the model decoded through the pinned v6 reader and the v7 "
            f"model decoded from the new bytes export different JSON"
        )
    old_open = open_line(exe, staged_old)
    new_open = open_line(exe, new_path)
    if old_open != new_open:
        raise SystemExit(
            f"{path}: design/open lines differ:\n  old: {old_open}\n  new: {new_open}"
        )
    design = old_open.split("design ")[-1]
    if len(design) < 12:
        raise SystemExit(f"{path}: scarpa open printed no design hash: {old_open}")

    if check:
        if new_bytes != old_bytes:
            raise SystemExit(
                f"DIFFERS: {path}: committed {old_sha} ({len(old_bytes)} B) != "
                f"regenerated {new_sha} ({len(new_bytes)} B)"
            )
        return old_sha, new_sha, old_bytes, new_bytes, design

    if new_bytes != old_bytes:
        tmp_target = path + ".regen.tmp"
        with open(tmp_target, "wb") as handle:
            handle.write(new_bytes)
        os.replace(tmp_target, path)
    return old_sha, new_sha, old_bytes, new_bytes, design


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", default=os.path.join("build", "scarpa.exe"))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    exe = os.path.abspath(args.exe)
    if not os.path.exists(exe):
        raise SystemExit(f"executable not found: {exe} (build it first: blood build -o {args.exe})")

    paths = committed_binaries()
    if not paths:
        raise SystemExit("git ls-files '*.scarpa' found no committed binaries")

    failures = 0
    print(f"{'path':<58} {'old sha256':<12} -> {'new sha256':<12} {'old B':>7} -> {'new B':>7}  design")
    for path in paths:
        workdir = tempfile.mkdtemp(prefix="scmb-v7-")
        try:
            old_sha, new_sha, old_bytes, new_bytes, design = regenerate_one(
                exe, path, workdir, args.check
            )
        except SystemExit as exc:
            failures += 1
            print(f"FAIL {path}: {exc}")
            continue
        finally:
            shutil.rmtree(workdir, ignore_errors=True)
        verb = "ok" if args.check else ("same" if old_sha == new_sha else "wrote")
        print(
            f"{path:<58} {old_sha[:12]:<12} -> {new_sha[:12]:<12} "
            f"{len(old_bytes):>7} -> {len(new_bytes):>7}  {design}  {verb}"
        )

    if failures:
        print(f"{failures} file(s) failed")
        return 1
    mode = "checked" if args.check else "regenerated"
    print(f"{len(paths)} committed binaries {mode}; equal buildings, equal design hashes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
