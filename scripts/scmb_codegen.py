"""Generate src/scmb_types.blood and the generated payload-schema appendix of
docs/scmb-format.md from the declared model records in src/*.blood.

The SCMB payload is schema-fixed: every struct field is written in declared
order with no key or tag; enums carry a u8 variant tag equal to the variant's
row; Option<T> carries a presence tag; Vec<T> a varint count; primitives are
little-endian / minimal LEB128 / string-table indices. The byte-level spec is
docs/scmb-format.md; its section 4a (the payload record schema) is emitted by
this script from the same declared records as the codec, so the document and
the codec cannot drift.

Run from the repository root:
    python scripts/scmb_codegen.py src/scmb_types.blood --doc docs/scmb-format.md
    python scripts/scmb_codegen.py src/scmb_types.blood --doc docs/scmb-format.md --check
"""
import os, re, sys, collections

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "src")
PRIM = {"u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64", "bool", "str"}
SKIP_TYPE = {"scarpa.ecs.StoreIndex"}
SKIP_FIELD = {("scarpa.ecs.Store", "index")}

# ---------------------------------------------------- schema-7 section layout ----
#
# The explicit schema-7 section layout: (section id, Building field or record
# name, kind, record type for kind "records"). Sections are never renumbered:
# 2..20 keep the ids the 19 declared Building fields held in schema 6 (the
# field table is checked against the declared Building fields in order).
#   "field"    a declared Building field, encoded from the field value.
#   "retired"  a Building field whose section is retired in schema 7: the
#              section stays in the table for id stability, the encoder
#              writes an empty vector (count 0) and the decoder still reads
#              the field type (src/scmb.blood refuses a non-empty section).
#   "records"  a schema-7 record section whose record list is derived from
#              the building (section 21 annotations = annotation_records(v),
#              section 22 identity = identity_records(v)).
SECTION_LAYOUT = [
    (2, "schema_version", "field", None),
    (3, "id", "field", None),
    (4, "name", "field", None),
    (5, "materials", "field", None),
    (6, "entities", "field", None),
    (7, "site", "field", None),
    (8, "scenarios", "field", None),
    (9, "solver_runs", "field", None),
    (10, "budget", "field", None),
    (11, "levels", "field", None),
    (12, "grids", "field", None),
    (13, "source_facts", "field", None),
    (14, "dimensions", "retired", None),
    (15, "view_markers", "retired", None),
    (16, "door_swings", "retired", None),
    (17, "leaders", "retired", None),
    (18, "types", "field", None),
    (19, "instances", "field", None),
    (20, "import_source", "field", None),
    (21, "annotations", "records", "Vec<AnnotationRecord>"),
    (22, "identity", "records", "Vec<IdentityRecord>"),
]

# The schema-7 record types reachable from the record sections (section 21
# annotations, section 22 identity) but not from a declared Building field.
# Their producers live in src/scmb.blood (`annotation_records`,
# `identity_records`); the codec emits enc/dec for them and the codegen walks
# them like any reachable type.
EXTRA_ROOTS = ["scarpa.scmb.AnnotationRecord", "scarpa.scmb.IdentityRecord"]

# The record-list producer in src/scmb.blood for each record section
# (the section's record order is the producer's order).
RECORD_PRODUCERS = {"annotations": "annotation_records", "identity": "identity_records"}

def building_field_type(name):
    b = DECLS["scarpa.model.Building"]
    for (fn, ft) in b["fields"]:
        if fn == name:
            return ft
    raise SystemExit("section layout names an undeclared Building field: %r" % name)

def check_section_layout():
    if [sid for (sid, _, _, _) in SECTION_LAYOUT] != list(range(2, 2 + len(SECTION_LAYOUT))):
        raise SystemExit("section layout ids must be contiguous from 2 without gaps")
    b = DECLS["scarpa.model.Building"]
    named = [name for (_, name, kind, _) in SECTION_LAYOUT if kind in ("field", "retired")]
    if named != [fn for (fn, _) in b["fields"]]:
        raise SystemExit("section layout fields must be the declared Building fields in declared order: %r" % named)
    for (sid, name, kind, ttext) in SECTION_LAYOUT:
        if kind == "records" and not ttext:
            raise SystemExit("record section %d (%s) needs a record type" % (sid, name))
        if kind not in ("field", "retired", "records"):
            raise SystemExit("unknown section kind %r for section %d" % (kind, sid))

# ------------------------------------------------------------- parsing ----

def strip_comment(l):
    if l.strip().startswith("///"):
        return ""
    if "//" in l:
        l = l.split("//", 1)[0]
    return l

def split_top(s, sep=","):
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == sep and depth == 0:
            out.append(cur); cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return [x.strip() for x in out if x.strip()]

def parse_field_list(inner):
    fields = []
    for part in split_top("\n".join(strip_comment(l) for l in inner.split("\n"))):
        t = part.strip().rstrip(",").strip()
        if not t:
            continue
        while t.startswith("@"):
            m = re.match(r"@[\w.]+(\([^)]*\))?\s*", t)
            if not m:
                break
            t = t[m.end():].strip()
        m = re.match(r"(?:pub\s+|priv\s+)?(r#\w+|\w+)\s*:\s*(.+?)\s*(?:=\s*(.+))?$", t, re.S)
        if m:
            fields.append((m.group(1), re.sub(r"\s+", " ", m.group(2).strip())))
        else:
            raise SystemExit("cannot parse field: %r" % t)
    return fields

def parse_decls():
    decls = {}
    for fn in sorted(os.listdir(SRC)):
        if not fn.endswith(".blood"):
            continue
        text = open(os.path.join(SRC, fn), encoding="utf-8").read()
        ns, lines, i, n = None, text.split("\n"), 0, len(text.split("\n"))
        while i < n:
            line = lines[i]
            m = re.match(r"namespace\s+([\w.]+)", line)
            if m:
                ns = m.group(1)
            m = re.match(r"\s*(?:pub\s+|priv\s+)?(struct|enum)\s+(\w+)(<[^>]*>)?\s*(\{.*)?\s*$", line)
            if m and not line.strip().startswith("//"):
                kind, name, gen = m.group(1), m.group(2), (m.group(3) or "")
                body = [line]
                depth = line.count("{") - line.count("}")
                j = i
                while depth > 0 and j + 1 < n:
                    j += 1
                    body.append(lines[j])
                    depth += lines[j].count("{") - lines[j].count("}")
                full = "%s.%s" % (ns, name)
                bodytext = "\n".join(body)
                inner = bodytext[bodytext.find("{") + 1: bodytext.rfind("}")]
                if kind == "struct":
                    d = dict(kind="struct", full=full, name=name, ns=ns,
                             gen=[g.strip() for g in gen.strip("<>").split(",") if g.strip()],
                             fields=parse_field_list(inner))
                else:
                    variants = []
                    for p in split_top("\n".join(strip_comment(l) for l in inner.split("\n"))):
                        p = re.sub(r"@\w+(\([^)]*\))?\s*", "", p.strip())
                        vm = re.match(r"(\w+)\s*(?:\{(.*)\}|\((.*)\))?$", p, re.S)
                        if not vm:
                            raise SystemExit("cannot parse variant %r in %s" % (p, full))
                        if vm.group(2) is not None:
                            vf = parse_field_list(vm.group(2))
                        elif vm.group(3) is not None:
                            vf = [(str(k), a) for k, a in enumerate(split_top(vm.group(3)))]
                        else:
                            vf = []
                        variants.append((vm.group(1), vf))
                    d = dict(kind="enum", full=full, name=name, ns=ns, variants=variants)
                if full in decls:
                    raise SystemExit("duplicate declaration " + full)
                decls[full] = d
                i = j
            i += 1
    return decls

DECLS = parse_decls()
BY_SHORT = collections.defaultdict(list)
for k in DECLS:
    BY_SHORT[k.split(".")[-1]].append(k)

def resolve(name, ns):
    if name in DECLS:
        return name
    parts = ns.split(".")
    for i in range(len(parts), 0, -1):
        cand = ".".join(parts[:i]) + "." + name
        if cand in DECLS:
            return cand
    if len(BY_SHORT.get(name, [])) == 1:
        return BY_SHORT[name][0]
    raise SystemExit("unresolved type %r from %s" % (name, ns))

def parse_type(tstr, ns, generics=("T",)):
    t = tstr.strip()
    if t.startswith("Vec<") and t.endswith(">"):
        return ("vec", parse_type(t[4:-1], ns, generics))
    if t.startswith("Option<") and t.endswith(">"):
        return ("opt", parse_type(t[7:-1], ns, generics))
    if t.startswith("Map<") and t.endswith(">"):
        inner, depth, pos = t[4:-1], 0, -1
        for i, ch in enumerate(inner):
            if ch in "<([":
                depth += 1
            elif ch in ">)]":
                depth -= 1
            elif ch == "," and depth == 0:
                pos = i
                break
        return ("map", parse_type(inner[:pos], ns, generics), parse_type(inner[pos + 1:], ns, generics))
    m = re.match(r"^([A-Za-z_][\w.]*)<(.+)>$", t)
    if m:
        full = resolve(m.group(1), ns)
        if full == "scarpa.ecs.Entry":
            return ("entry", parse_type(m.group(2), ns, generics))
        raise SystemExit("unsupported generic instantiation %r in %s" % (t, ns))
    if t in PRIM:
        return ("prim", t)
    if t in generics:
        return ("gen", t)
    return ("named", resolve(t, ns))

# ------------------------------------------------- reachable type graph ----

def field_type_ast(full, ftype):
    d = DECLS[full]
    return parse_type(ftype, d["ns"])

def walk(ast, out):
    k = ast[0]
    if k in ("vec", "opt", "entry"):
        walk(ast[1], out)
    elif k == "map":
        walk(ast[1], out); walk(ast[2], out)
    elif k == "named":
        out.add(ast[1])

def all_field_asts(full):
    d = DECLS[full]
    asts = []
    if d["kind"] == "struct":
        for (fn, ft) in d["fields"]:
            if (full, fn) in SKIP_FIELD:
                continue
            asts.append(field_type_ast(full, ft))
    else:
        for (vn, vf) in d["variants"]:
            for (fn, ft) in vf:
                asts.append(field_type_ast(full, ft))
    return asts

def reachable():
    seen = {}
    entry_args = {}
    todo = []

    def add_type(full):
        if full in SKIP_TYPE or full in seen:
            return
        seen[full] = True
        todo.append(full)

    def on_ast(ast):
        refs = set()
        walk(ast, refs)
        for r in refs:
            add_type(r)
        if scan_entry(ast, entry_args, add_type):
            # a new Entry<T> arg was registered: walk it as a type
            pass

    b = DECLS["scarpa.model.Building"]
    for (fn, ft) in b["fields"]:
        on_ast(field_type_ast("scarpa.model.Building", ft))
    for root in EXTRA_ROOTS:
        add_type(root)
    done_entry = set()
    while todo or any(k not in done_entry for k in entry_args):
        while todo:
            full = todo.pop(0)
            for ast in all_field_asts(full):
                on_ast(ast)
        for key in sorted(entry_args):
            if key not in done_entry:
                done_entry.add(key)
                on_ast(entry_args[key])
    return seen, entry_args

def can_fail_analysis(seen, entry_args):
    """Named types and Entry<T> instantiations whose declared fields reach an
    f64 leaf: the only encoder failure is a non-finite float, so the encoder
    fails row is declared exactly where a float can occur."""
    floats = {}

    def ast_fails(ast):
        k = ast[0]
        if k == "prim":
            return ast[1] == "f64"
        if k in ("vec", "opt", "entry"):
            return ast_fails(ast[1])
        if k == "gen":
            return False
        if k == "named":
            return bool(floats.get(ast[1], False))
        raise SystemExit("bad ast " + repr(ast))

    for key in entry_args:
        floats["entry:" + key] = False
    for full in seen:
        floats[full] = False
    changed = True
    while changed:
        changed = False
        for full in seen:
            d = DECLS[full]
            if d.get("gen"):
                continue
            hit = False
            if d["kind"] == "struct":
                for (fn, ft) in d["fields"]:
                    if (full, fn) in SKIP_FIELD:
                        continue
                    if ast_fails(field_type_ast(full, ft)):
                        hit = True
            else:
                for (vn, vf) in d["variants"]:
                    for (fn, ft) in vf:
                        if ast_fails(field_type_ast(full, ft)):
                            hit = True
            if hit and not floats[full]:
                floats[full] = True
                changed = True
        for key in entry_args:
            if not floats["entry:" + key] and ast_fails(entry_args[key]):
                floats["entry:" + key] = True
                changed = True
    return floats

def scan_entry(ast, entry_args, add_type):
    """Collect Entry<T> instantiations (keyed by mangled arg name); walk T."""
    added = False
    k = ast[0]
    if k == "entry":
        arg = ast[1]
        key = mangle(arg)
        if key not in entry_args:
            entry_args[key] = arg
            added = True
            refs = set()
            walk(arg, refs)
            for r in refs:
                add_type(r)
        scan_entry(arg, entry_args, add_type)
    elif k in ("vec", "opt"):
        if scan_entry(ast[1], entry_args, add_type):
            added = True
    elif k == "map":
        if scan_entry(ast[1], entry_args, add_type):
            added = True
        if scan_entry(ast[2], entry_args, add_type):
            added = True
    return added

def mangle(ast):
    k = ast[0]
    if k == "prim":
        return ast[1]
    if k == "named":
        return ast[1].split(".")[-1]
    if k == "vec":
        return "vec_" + mangle(ast[1])
    if k == "opt":
        return "opt_" + mangle(ast[1])
    if k == "entry":
        return "entry_" + mangle(ast[1])
    raise SystemExit("cannot mangle " + repr(ast))

def type_text(ast):
    k = ast[0]
    if k == "prim":
        return ast[1]
    if k == "named":
        return ast[1]
    if k == "gen":
        return ast[1]
    if k == "vec":
        return "Vec<%s>" % type_text(ast[1])
    if k == "opt":
        return "Option<%s>" % type_text(ast[1])
    if k == "entry":
        return "scarpa.ecs.Entry<%s>" % type_text(ast[1])
    raise SystemExit("cannot spell " + repr(ast))

def snake(name):
    out = ""
    for i, ch in enumerate(name):
        if ch.isupper() and i > 0 and name[i - 1].islower():
            out += "_"
        out += ch.lower()
    return out

def subst(ast, gen, arg):
    k = ast[0]
    if k == "gen":
        if ast[1] == gen:
            return arg
        raise SystemExit("unbound generic " + ast[1])
    if k in ("vec", "opt", "entry"):
        return (k, subst(ast[1], gen, arg))
    if k == "map":
        return (k, subst(ast[1], gen, arg), subst(ast[2], gen, arg))
    return ast


# --------------------------------------------------------------- emitting ----

HEADER = """/// SCMB v1 typed payload encoder and decoder — GENERATED from the declared
/// model records in src/*.blood by scripts/scmb_codegen.py. Do not edit by
/// hand: change the model records (or the generator) and regenerate.
///
/// Every struct field is written in declared order with no key and no tag;
/// enums carry a one-byte variant tag; Option<T> a one-byte presence tag
/// (0 | 1); Vec<T> a minimal-LEB128 count then its items; u8/bool one byte;
/// u64 minimal LEB128; i64 zigzag minimal LEB128; f64 IEEE-754 little-endian
/// finite only (-0.0 normalised to +0.0, -0.0 refused on read); str a
/// minimal-LEB128 index into the string table. The derived `Store.index`
/// tables are not written (the decoder rebuilds them with `reindex`, exactly
/// as the JSON reader does; see docs/scmb-format.md, whose section 4a is the
/// generated payload record schema emitted by the same script).
///
/// Regenerate codec and appendix together:
///   python scripts/scmb_codegen.py src/scmb_types.blood --doc docs/scmb-format.md
namespace scarpa.scmb

"""

GEN_NOTE = "// ---------------------------------------------------------------- generated helper layout\n\n"

class Emitter:
    def __init__(self, floats=None):
        self.next_id = 0
        self.floats = floats or {}

    def nid(self):
        self.next_id += 1
        return self.next_id

    def fail_call(self, ast):
        """True when encoding `ast` can fail (it contains an f64 leaf)."""
        k = ast[0]
        if k == "prim":
            return ast[1] == "f64"
        if k in ("vec", "opt", "entry"):
            return self.fail_call(ast[1])
        if k == "named":
            return bool(self.floats.get(ast[1], False))
        raise SystemExit("bad ast in fail_call " + repr(ast))

    def enc(self, ast, expr, out, indent, top_gen=None, top_arg=None):
        pad = indent
        k = ast[0]
        if k == "gen":
            if top_gen is not None and ast[1] == top_gen:
                ast = top_arg
                k = ast[0]
            else:
                raise SystemExit("unbound generic in encode")
        if k == "prim":
            p = ast[1]
            if p == "u8":
                out.append(pad + "e.put_u8(%s)" % expr)
            elif p == "bool":
                out.append(pad + "e.put_flag(%s)" % expr)
            elif p == "u64":
                out.append(pad + "e.put_u64(%s)" % expr)
            elif p == "i64":
                out.append(pad + "e.put_i64(%s)" % expr)
            elif p == "f64":
                out.append(pad + "e.put_f64(%s)?" % expr)
            elif p == "str":
                out.append(pad + "e.put_str(%s)" % expr)
            else:
                raise SystemExit("unsupported primitive " + p)
        elif k == "vec":
            i = self.nid()
            out.append(pad + "e.put_u64(%s.len())" % expr)
            out.append(pad + "for item_%d in %s {" % (i, expr))
            self.enc(ast[1], "item_%d" % i, out, pad + "    ", top_gen, top_arg)
            out.append(pad + "}")
        elif k == "opt":
            i = self.nid()
            out.append(pad + "match %s {" % expr)
            out.append(pad + "    .Some(x_%d) => {" % i)
            out.append(pad + "        e.put_u8(1u8)")
            self.enc(ast[1], "x_%d" % i, out, pad + "        ", top_gen, top_arg)
            out.append(pad + "    },")
            out.append(pad + "    .None => { e.put_u8(0u8) },")
            out.append(pad + "}")
        elif k == "named":
            q = "?" if self.fail_call(ast) else ""
            out.append(pad + "enc_%s(mut e, %s)%s" % (snake(ast[1].split(".")[-1]), expr, q))
        elif k == "entry":
            q = "?" if self.fail_call(ast) else ""
            out.append(pad + "enc_entry_%s(mut e, %s)%s" % (snake(mangle(ast[1])), expr, q))
        elif k == "map":
            raise SystemExit("Map is not encodable (StoreIndex.index is derived and skipped)")
        else:
            raise SystemExit("bad ast in enc: %r" % (ast,))

    def dec(self, ast, var, ctx, out, indent):
        pad = indent
        k = ast[0]
        if k == "prim":
            p = ast[1]
            if p == "u8":
                out.append(pad + "let %s = d.get_u8()?" % var)
            elif p == "bool":
                out.append(pad + "let %s = d.get_flag()?" % var)
            elif p == "u64":
                out.append(pad + 'let %s = d.get_u64("%s")?' % (var, ctx))
            elif p == "i64":
                out.append(pad + 'let %s = d.get_i64("%s")?' % (var, ctx))
            elif p == "f64":
                out.append(pad + 'let %s = d.get_f64("%s")?' % (var, ctx))
            elif p == "str":
                out.append(pad + "let %s = d.get_str()?" % var)
            else:
                raise SystemExit("unsupported primitive " + p)
        elif k == "vec":
            i = self.nid()
            out.append(pad + 'let n_%d = d.get_count("%s")?' % (i, ctx))
            out.append(pad + "let %s: Vec<%s> = []" % (var, type_text(ast[1])))
            out.append(pad + "for _ in 0..n_%d {" % i)
            item = "item_%d" % i
            self.dec(ast[1], item, ctx, out, pad + "    ")
            out.append(pad + "    %s.push(%s)" % (var, item))
            out.append(pad + "}")
        elif k == "opt":
            i = self.nid()
            out.append(pad + 'let p_%d = d.get_presence("%s")?' % (i, ctx))
            out.append(pad + "let %s: Option<%s> = if p_%d == 1u8 {" % (var, type_text(ast[1]), i))
            inner = "inner_%d" % i
            self.dec(ast[1], inner, ctx, out, pad + "    ")
            out.append(pad + "    Option.Some(%s)" % inner)
            out.append(pad + "} else {")
            out.append(pad + "    Option.None")
            out.append(pad + "}")
        elif k == "named":
            out.append(pad + "let %s = dec_%s(mut d)?" % (var, snake(ast[1].split(".")[-1])))
        elif k == "entry":
            out.append(pad + "let %s = dec_entry_%s(mut d)?" % (var, snake(mangle(ast[1]))))
        elif k == "map":
            raise SystemExit("Map is not decodable (StoreIndex.index is derived and skipped)")
        else:
            raise SystemExit("bad ast in dec: %r" % (ast,))

def ident(field):
    return field.replace("#", "")

def field_access(field, base):
    return "%s.%s" % (base, field)

def emit_struct_enc(full, d, out, floats):
    short = d["name"]
    fails = " -> () fails { scarpa.model.ModelError }" if floats[full] else " -> ()"
    out.append("priv fn enc_%s(mut e: Enc, v: %s)%s {" % (snake(short), full, fails))
    em = Emitter(floats)
    for (fn, ft) in d["fields"]:
        if (full, fn) in SKIP_FIELD:
            continue
        ast = field_type_ast(full, ft)
        em.enc(ast, field_access(fn, "v"), out, "    ")
    out.append("}")
    out.append("")

def emit_struct_dec(full, d, out):
    short = d["name"]
    out.append("priv fn dec_%s(mut d: Dec) -> %s fails { scarpa.model.ModelError } {" % (snake(short), full))
    em = Emitter()
    assigns = []
    for (fn, ft) in d["fields"]:
        if (full, fn) in SKIP_FIELD:
            continue
        ast = field_type_ast(full, ft)
        var = "f_" + ident(fn)
        em.dec(ast, var, "%s.%s" % (snake(short), ident(fn)), out, "    ")
        assigns.append("%s: %s" % (fn, var))
    out.append("    %s { %s }" % (full, ", ".join(assigns)))
    out.append("}")
    out.append("")

def emit_enum_enc(full, d, out, floats):
    short = d["name"]
    fails = " -> () fails { scarpa.model.ModelError }" if floats[full] else " -> ()"
    out.append("priv fn enc_%s(mut e: Enc, v: %s)%s {" % (snake(short), full, fails))
    out.append("    match v {")
    em = Emitter(floats)
    for tag, (vn, vf) in enumerate(d["variants"]):
        if not vf:
            out.append("        .%s => e.put_u8(%du8)," % (vn, tag))
            continue
        binds = []
        for (fn, ft) in vf:
            binds.append("%s: g_%s" % (fn, ident(fn)))
        out.append("        .%s { %s } => {" % (vn, ", ".join(binds)))
        out.append("            e.put_u8(%du8)" % tag)
        for (fn, ft) in vf:
            ast = field_type_ast(full, ft)
            em.enc(ast, "g_" + ident(fn), out, "            ")
        out.append("        },")
    out.append("    }")
    out.append("}")
    out.append("")

def emit_enum_dec(full, d, out):
    short = d["name"]
    out.append("priv fn dec_%s(mut d: Dec) -> %s fails { scarpa.model.ModelError } {" % (snake(short), full))
    out.append("    let tag = d.get_u8()?")
    out.append("    match tag {")
    em = Emitter()
    for tag, (vn, vf) in enumerate(d["variants"]):
        if not vf:
            out.append("        %du8 => %s.%s," % (tag, full, vn))
            continue
        out.append("        %du8 => {" % tag)
        assigns = []
        for (fn, ft) in vf:
            ast = field_type_ast(full, ft)
            var = "f_" + ident(fn)
            em.dec(ast, var, "%s.%s.%s" % (snake(short), vn, ident(fn)), out, "            ")
            assigns.append("%s: %s" % (fn, var))
        out.append("            %s.%s { %s }" % (full, vn, ", ".join(assigns)))
        out.append("        },")
    out.append('        _ => fail d.err("unknown %s variant tag $tag"),' % short)
    out.append("    }")
    out.append("}")
    out.append("")

def emit_entry(short_arg, arg, out, floats):
    full = "scarpa.ecs.Entry<%s>" % type_text(arg)
    can_fail = floats["entry:" + short_arg]
    name = "enc_entry_%s" % snake(short_arg)
    fails = " -> () fails { scarpa.model.ModelError }" if can_fail else " -> ()"
    out.append("priv fn %s(mut e: Enc, v: %s)%s {" % (name, full, fails))
    em = Emitter(floats)
    out.append("    e.put_str(v.entity_id)")
    em.enc(arg, "v.value", out, "    ")
    out.append("}")
    out.append("")
    out.append("priv fn dec_entry_%s(mut d: Dec) -> %s fails { scarpa.model.ModelError } {" % (snake(short_arg), full))
    out.append("    let f_entity_id = d.get_str()?")
    Emitter().dec(arg, "f_value", "Entry.value", out, "    ")
    out.append("    scarpa.ecs.Entry { entity_id: f_entity_id, value: f_value }")
    out.append("}")
    out.append("")

def emit_field_helper(section_id, name, kind, ftype, out, floats):
    """One section helper pair. `field`: the declared Building field type.
    `retired`: the same declared type, but the encoder writes an empty vector
    (count 0) — section retired in schema 7, kept for id stability. `records`:
    the record list type resolved in namespace scarpa.scmb (the producers
    annotation_records / identity_records live in src/scmb.blood)."""
    if kind == "records":
        ast = parse_type(ftype, "scarpa.scmb")
    else:
        ast = field_type_ast("scarpa.model.Building", ftype)
    em = Emitter(floats)
    if kind == "retired":
        fails = " -> ()"
    else:
        fails = " -> () fails { scarpa.model.ModelError }" if em.fail_call(ast) else " -> ()"
    out.append("priv fn enc_f_%s(mut e: Enc, v: %s)%s {" % (name, type_text(ast), fails))
    if kind == "retired":
        out.append("    // Retired in schema 7: section %d stays in the section table for id" % section_id)
        out.append("    // stability and is always empty (annotations are section 21).")
        out.append("    let _ = v")
        out.append("    e.put_u64(0u64)")
    else:
        em.enc(ast, "v", out, "    ")
    out.append("}")
    out.append("")
    em = Emitter()
    out.append("priv fn dec_f_%s(mut d: Dec) -> %s fails { scarpa.model.ModelError } {" % (name, type_text(ast)))
    em.dec(ast, "v", "Building.%s" % name, out, "    ")
    out.append("    v")
    out.append("}")
    out.append("")

def emit_building_body(out, floats):
    """The encoder body: every section in the explicit schema-7 layout order,
    its section begun (id 2..22) and its byte end recorded for the section
    table. The record lists are derived from the building up front (before the
    field sections are written); retired sections call their helper, which
    writes an empty vector (count 0)."""
    out.append("priv fn enc_building_body(mut e: Enc, v: scarpa.model.Building, mut ends: Vec<u64>) -> () fails { scarpa.model.ModelError } {")
    em = Emitter(floats)
    for (sid, name, kind, ttext) in SECTION_LAYOUT:
        if kind == "records":
            producer = RECORD_PRODUCERS[name]
            out.append("    let record_list_%s = %s(v)" % (name, producer))
    for (sid, name, kind, ttext) in SECTION_LAYOUT:
        out.append("    e.begin(%du16)" % sid)
        if kind == "records":
            ast = parse_type(ttext, "scarpa.scmb")
            q = "?" if em.fail_call(ast) else ""
            out.append("    enc_f_%s(mut e, record_list_%s)%s" % (name, name, q))
        elif kind == "retired":
            out.append("    enc_f_%s(mut e, v.%s)" % (name, name))
        else:
            ast = field_type_ast("scarpa.model.Building", building_field_type(name))
            q = "?" if em.fail_call(ast) else ""
            out.append("    enc_f_%s(mut e, v.%s)%s" % (name, name, q))
        out.append("    ends.push(e.len())")
    out.append("}")
    out.append("")

# ------------------------------------------------------------- doc appendix ----

DOC_BEGIN = "<!-- BEGIN GENERATED: scmb-payload-schema -->"
DOC_END = "<!-- END GENERATED: scmb-payload-schema -->"
REGEN_CMD = "python scripts/scmb_codegen.py src/scmb_types.blood --doc docs/scmb-format.md"


def render_doc_appendix(seen, entry_args):
    """The generated §4a payload record schema for docs/scmb-format.md: the
    Building section table (section id = field position + 2), every reachable
    struct with its ordered fields and kinds, every reachable enum with its
    ordered variant list (tag = variant row) and fields, the Entry<T> rule
    and instances, and the omitted Store.index."""
    b = DECLS["scarpa.model.Building"]
    out = []
    out.append("Generated by `scripts/scmb_codegen.py` from the same declared model "
               "records in `src/*.blood` as the codec (`src/scmb_types.blood`) — do not "
               "edit by hand; regenerate codec and appendix together:")
    out.append("")
    out.append("```powershell")
    out.append(REGEN_CMD)
    out.append("```")
    out.append("")
    out.append("**Composition rules.** A **struct** is its fields in the declared order "
               "shown, each encoded by §5; no field name and no field tag is written. An "
               "**enum** starts with one `u8` tag equal to the variant's row number below "
               "(0-based), then the variant's fields in the declared order shown; a unit "
               "variant writes nothing after the tag, and a tag with no row is a typed "
               "refusal (§7). `Option<T>` writes one presence byte (`0` | `1`) then `T` "
               "when present; `Vec<T>` writes its minimal-LEB128 count then the items in "
               "order; `Entry<T>` writes `entity_id: str` then `value: T`; `str` is a "
               "string-table index (§4). The primitive kinds (`u8`, `bool`, `u64`, `i64`, "
               "`f64`, `str`) and the bytes of each kind are §5.")
    out.append("")
    out.append("**Not encoded.** `scarpa.ecs.Store` declares `index: StoreIndex` (the "
               "derived tables built by `StoreIndex.build`); the field is omitted from "
               "the payload — the remaining fields stay in the declared order — and the "
               "decoder rebuilds it with `reindex`. `Building` is the root record: the "
               "schema-7 section layout below keeps section ids 1..%d (section 1 is "
               "the string table); sections are never renumbered. Sections 14..17 "
               "(`dimensions`, `view_markers`, `door_swings`, `leaders`) are retired in "
               "schema 7: they stay in the section table for id stability, the encoder "
               "writes an empty vector (count 0) and the reader refuses a non-empty "
               "section; the annotations live in section 21 `annotations` and the "
               "identity ledger in section 22 `identity`." % SECTION_LAYOUT[-1][0])
    out.append("")
    out.append("**`Entry<T>` instances used by the payload** (each encoded as "
               "`entity_id: str`, then `value: T`): " +
               ", ".join("`scarpa.ecs.Entry<%s>`" % type_text(entry_args[k]) for k in sorted(entry_args)) + ".")
    out.append("")
    out.append("### `scarpa.model.Building` — the root record (sections 2..%d)" % SECTION_LAYOUT[-1][0])
    out.append("")
    out.append("| section | field | kind |")
    out.append("| ---: | --- | --- |")
    bfields = dict(b["fields"])
    for (sid, name, kind, ttext) in SECTION_LAYOUT:
        if kind == "records":
            ast = parse_type(ttext, "scarpa.scmb")
            out.append("| %d | `%s` | `%s` |" % (sid, name, type_text(ast)))
        else:
            ast = parse_type(bfields[name], b["ns"])
            if kind == "retired":
                out.append("| %d | `%s` (retired) | `%s` — retired in schema 7: kept for id stability, encoder writes an empty vector (count 0), reader refuses a non-empty section (annotations are section 21) |" % (sid, name, type_text(ast)))
            else:
                out.append("| %d | `%s` | `%s` |" % (sid, name, type_text(ast)))
    out.append("")
    namespaces = {}
    for full in sorted(seen):
        namespaces.setdefault(DECLS[full]["ns"], []).append(full)
    for ns in sorted(namespaces):
        out.append("### namespace `%s`" % ns)
        out.append("")
        for full in namespaces[ns]:
            d = DECLS[full]
            if d["kind"] == "struct":
                out.append("#### `%s` — struct, %d field%s" % (full, len(d["fields"]), "" if len(d["fields"]) == 1 else "s"))
                out.append("")
                out.append("| # | field | kind |")
                out.append("| ---: | --- | --- |")
                for i, (fn, ft) in enumerate(d["fields"]):
                    if (full, fn) in SKIP_FIELD:
                        out.append("| %d | `%s` | *(not encoded — derived `StoreIndex`, rebuilt on decode)* |" % (i, fn))
                    else:
                        ast = parse_type(ft, d["ns"])
                        out.append("| %d | `%s` | `%s` |" % (i, fn, type_text(ast)))
                out.append("")
            else:
                out.append("#### `%s` — enum, %d variant%s" % (full, len(d["variants"]), "" if len(d["variants"]) == 1 else "s"))
                out.append("")
                out.append("| tag | variant | fields (declared order) |")
                out.append("| ---: | --- | --- |")
                for tag, (vn, vf) in enumerate(d["variants"]):
                    if not vf:
                        cells = "*(unit)*"
                    else:
                        cells = ", ".join("`%s: %s`" % (fn, type_text(parse_type(ft, d["ns"]))) for (fn, ft) in vf)
                    out.append("| %d | `%s` | %s |" % (tag, vn, cells))
                out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def doc_block(doc_text):
    if DOC_BEGIN not in doc_text or DOC_END not in doc_text:
        raise SystemExit("doc markers %s ... %s not found in the document" % (DOC_BEGIN, DOC_END))
    start = doc_text.index(DOC_BEGIN) + len(DOC_BEGIN)
    end = doc_text.index(DOC_END)
    if end < start:
        raise SystemExit("doc markers out of order")
    return start, end


def update_doc(path, appendix):
    text = open(path, encoding="utf-8", newline="").read()
    if "\r\n" in text:
        text = text.replace("\r\n", "\n")
    start, end = doc_block(text)
    new = text[:start] + "\n\n" + appendix.rstrip("\n") + "\n\n" + text[end:]
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(new)


def main():
    args = sys.argv[1:]
    code_path = None
    doc_path = None
    check = False
    i = 0
    while i < len(args):
        a = args[i]
        if a == "--doc":
            if i + 1 >= len(args):
                raise SystemExit("--doc needs a path")
            doc_path = args[i + 1]
            i += 2
        elif a == "--check":
            check = True
            i += 1
        elif a.startswith("-"):
            raise SystemExit("unknown option " + a)
        else:
            code_path = a
            i += 1
    seen, entry_args = reachable()
    check_section_layout()
    floats = can_fail_analysis(seen, entry_args)
    shorts = {}
    for full in sorted(seen):
        sname = DECLS[full]["name"]
        if sname in shorts or snake(sname) in [snake(x) for x in shorts]:
            raise SystemExit("short-name collision: %s and %s" % (shorts.get(sname, "?"), full))
        shorts[sname] = full
    out = [HEADER]
    out.append("// ---------------------------------------------------- Entry<T> instantiations\n")
    for key in sorted(entry_args):
        emit_entry(key, entry_args[key], out, floats)
    out.append("// ---------------------------------------------------- declared model records\n")
    for full in sorted(seen):
        d = DECLS[full]
        if d["kind"] == "struct":
            if d.get("gen"):
                raise SystemExit("unexpected uninstantiated generic struct " + full)
            emit_struct_enc(full, d, out, floats)
            emit_struct_dec(full, d, out)
        else:
            emit_enum_enc(full, d, out, floats)
            emit_enum_dec(full, d, out)
    out.append("// ---------------------------------------------------- Building field sections\n")
    for (sid, name, kind, ttext) in SECTION_LAYOUT:
        ftype = ttext if kind == "records" else building_field_type(name)
        emit_field_helper(sid, name, kind, ftype, out, floats)
    out.append("// ---------------------------------------------------- Building encoder body\n")
    emit_building_body(out, floats)
    text = "\n".join(out) + "\n"
    appendix = render_doc_appendix(seen, entry_args)
    if check:
        stale = []
        if code_path is not None:
            existing = open(code_path, encoding="utf-8", newline="").read().replace("\r\n", "\n")
            if existing != text:
                stale.append(code_path)
        if doc_path is not None:
            doc = open(doc_path, encoding="utf-8", newline="").read().replace("\r\n", "\n")
            start, end = doc_block(doc)
            if doc[start:end].strip("\n") != appendix.strip("\n"):
                stale.append(doc_path + " (generated appendix)")
        if stale:
            raise SystemExit("stale: %s — run: %s" % (", ".join(stale), REGEN_CMD))
        sys.stderr.write("scmb codegen: up to date (%d reachable types, %d Entry<T> instantiations)\n" % (len(seen), len(entry_args)))
        return
    if code_path is None:
        sys.stdout.write(text)
    else:
        with open(code_path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text)
        sys.stderr.write("wrote %s (%d lines, %d reachable types, %d Entry<T> instantiations)\n" % (code_path, text.count("\n"), len(seen), len(entry_args)))
    if doc_path is not None:
        update_doc(doc_path, appendix)
        sys.stderr.write("refreshed the payload-schema appendix in %s (%d types + Building)\n" % (doc_path, len(seen)))
    if code_path is None and doc_path is None:
        return


if __name__ == "__main__":
    main()
