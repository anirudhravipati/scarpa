"""Independent shape check of a spike DXF with FreeCAD's DXF importer
(Draft workbench, importDXF.py), run headless through freecadcmd.exe.

Run:
    "%LOCALAPPDATA%/Programs/FreeCAD 26.3/bin/freecadcmd.exe" spikes/dxf/verify_freecad.py <file.dxf>

Prints the FreeCAD version, the imported object count, and the total
edge/vertex totals the importer produced, so a reader that is not ours and
not ezdxf has to accept the file. Exits 1 on an import error.
"""
import sys
import traceback

import FreeCAD  # type: ignore

path = sys.argv[-1]


class Args:
    pass


def insert(path: str):
    import importDXF  # FreeCAD's Draft DXF importer

    doc = FreeCAD.newDocument("dxfcheck")
    importDXF.insert(path, doc.Name)
    return doc


def main() -> int:
    print("FreeCAD", ".".join(str(v) for v in FreeCAD.Version()[:4]))
    try:
        doc = insert(path)
    except Exception:  # noqa: BLE001
        traceback.print_exc()
        print("FREECAD CHECK FAILED")
        sys.stdout.flush()
        return 1
    objs = doc.Objects
    edges = 0
    vertices = 0
    by_type = {}
    for o in objs:
        t = o.TypeId
        by_type[t] = by_type.get(t, 0) + 1
        shape = getattr(o, "Shape", None)
        if shape is not None and not shape.isNull():
            edges += len(shape.Edges)
            vertices += len(shape.Vertexes)
    print("objects", len(objs))
    for t in sorted(by_type):
        print("object_type", t, by_type[t])
    print("edges", edges, "vertices", vertices)
    print("FREECAD CHECK OK")
    sys.stdout.flush()
    return 0


# freecadcmd executes a script with __name__ set to the module name (not
# "__main__"), so run unconditionally. No SystemExit: raising it inside the
# embedded interpreter skips the remaining freecadcmd startup.
main()
