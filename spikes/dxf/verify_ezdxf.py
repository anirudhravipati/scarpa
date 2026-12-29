"""Independent shape check of a spike DXF with ezdxf (the MIT-licensed
reference DXF library, mozman/ezdxf).

Run:
    python spikes/dxf/verify_ezdxf.py <file.dxf>

ezdxf is not a repository dependency. Install it into a scratch folder and
put that folder on PYTHONPATH, e.g. on Windows:

    pip install --target %TEMP%\\dxf-spike-pylib ezdxf
    set PYTHONPATH=%TEMP%\\dxf-spike-pylib

The script reads the whole file with ezdxf's R2000 loader, audits it, and
prints a deterministic summary: header facts, layer table, entity counts,
texts (with DXF unicode escapes decoded) and XDATA counts. It exits 1 on a
load error or an audit error.
"""
import collections
import sys


def main(path: str) -> int:
    try:
        import ezdxf
    except ImportError:
        print("ezdxf is not importable: install it into a scratch folder and set PYTHONPATH (see module docstring)")
        return 2
    from ezdxf.lldxf.encoding import decode_dxf_unicode

    print("ezdxf", ezdxf.__version__)
    doc = ezdxf.readfile(path)
    print("dxfversion", doc.dxfversion, "encoding", doc.encoding)
    hdr = doc.header
    for key in ("$ACADVER", "$DWGCODEPAGE", "$INSUNITS", "$MEASUREMENT", "$EXTMIN", "$EXTMAX"):
        try:
            value = hdr[key]
        except KeyError:
            value = "<absent>"
        print("header", key, value)

    auditor = doc.audit()
    print("audit errors", len(auditor.errors), "fixes", len(auditor.fixes))
    for e in auditor.errors:
        print("  audit error:", e.message)
    for f in auditor.fixes:
        print("  audit fix:", f.message)

    print("layers", len(doc.layers))
    for layer in doc.layers:
        print(
            "layer",
            layer.dxf.name,
            "color", layer.dxf.color,
            "lineweight", layer.dxf.lineweight,
            "linetype", layer.dxf.linetype,
        )

    msp = doc.modelspace()
    counts = collections.Counter(e.dxftype() for e in msp)
    print("entities", sum(counts.values()))
    for kind in sorted(counts):
        print("entity", kind, counts[kind])
    for kind in ("LINE", "LWPOLYLINE", "ARC", "CIRCLE", "TEXT"):
        if kind not in counts:
            print("entity", kind, 0)

    xdata_entities = 0
    xdata_items = 0
    longest = 0
    for e in msp:
        if e.has_xdata:
            for appid in e.xdata.data:
                xdata_entities += 1
                for value in e.get_xdata(appid):
                    xdata_items += 1
                    longest = max(longest, len(str(value.value)))
    print("xdata_entities", xdata_entities, "xdata_items", xdata_items, "longest_item", longest)

    texts = [e for e in msp if e.dxftype() == "TEXT"]
    print("texts", len(texts))
    for t in texts:
        raw = t.dxf.text
        print("text", t.dxf.layer, repr(decode_dxf_unicode(raw)), "has_escape", raw != decode_dxf_unicode(raw))

    polylines = [e for e in msp if e.dxftype() == "LWPOLYLINE"]
    if polylines:
        first = polylines[0]
        pts = list(first.get_points("xy"))
        print("first_lwpolyline", first.dxf.layer, "closed", bool(first.closed), "points", len(pts), "first_xy", pts[0])

    arcs = [e for e in msp if e.dxftype() == "ARC"]
    for a in arcs:
        print("arc", a.dxf.layer, "center", (round(a.dxf.center.x, 3), round(a.dxf.center.y, 3)), "radius", round(a.dxf.radius, 3),
              "start", round(a.dxf.start_angle, 3), "end", round(a.dxf.end_angle, 3))

    circles = [e for e in msp if e.dxftype() == "CIRCLE"]
    for c in circles[:3]:
        print("circle", c.dxf.layer, "center", (round(c.dxf.center.x, 3), round(c.dxf.center.y, 3)), "radius", round(c.dxf.radius, 3))

    ok = len(auditor.errors) == 0
    print("EZdxf CHECK", "OK" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: python verify_ezdxf.py <file.dxf>")
        raise SystemExit(2)
    raise SystemExit(main(sys.argv[1]))
