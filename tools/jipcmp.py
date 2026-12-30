"""Check geckcmp's command tables against the JIP LN NVSE source.

For every command JIP registers in jip_nvse.cpp, compute its opcode (from each SetOpcodeBase,
one per REG_CMD* or REG_EMPTY) and compare the name, short name, parameter count, parameter
types and optional flags with all.json at that opcode. Check out the commit that matches your
installed jip_nvse.dll. The source is only read, nothing from it is copied.

    uv run tools/jipcmp.py <JIP-LN-NVSE checkout> [--tables local/tables/all.json]

Exits 1 when anything differs.
"""
import argparse, glob, json, os, re, sys
from collections import defaultdict
from safeeval import safe_eval

ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
ap.add_argument("source", help="JIP-LN-NVSE checkout")
ap.add_argument("--tables", default="local/tables/all.json", help="geckcmp's tables (from extract --live)")
ap.add_argument("--show", type=int, default=40, help="how many examples to print per kind")
opts = ap.parse_args()
SRC = os.path.normpath(opts.source)
TABLES, SHOW = opts.tables, opts.show

files = {os.path.normpath(f): open(f, encoding="utf-8", errors="replace").read()
         for e in ("**/*.h", "**/*.cpp") for f in glob.glob(os.path.join(SRC, e), recursive=True)}

# one pass, left to right, so a `/*` inside a `//` comment or a string starts nothing
COMMENT = re.compile(r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|/\*.*?\*/|//[^\n]*', re.S)

def strip_comments(t):
    return COMMENT.sub(lambda m: m.group(0) if m.group(0)[0] in "\"'" else " ", t)

texts = {f: strip_comments(t) for f, t in files.items()}
CT_H = os.path.join(SRC, "nvse", "CommandTable.h")
MAIN = os.path.join(SRC, "jip_nvse.cpp")

# --- type values (JIP's own copy of the NVSE headers) ----------------------------------------
def enum_block(text, name):
    m = re.search(r"enum\s+%s\s*\{(.*?)\}" % name, text, re.S)
    out, i = {}, 0
    for part in (m.group(1).split(",") if m else []):
        part = part.strip()
        if not part:
            continue
        k, _, v = part.partition("=")
        if v.strip():
            try:
                i = int(safe_eval(v.strip(), out))
            except Exception:
                pass
        out[k.strip()] = i
        i += 1
    return out

ct = texts[CT_H]
tok = enum_block(ct, "TokenTypes")
vals = dict(tok)
for m in re.finditer(r"\b(k(?:NVSE)?ParamType_\w+)\s*=\s*([^,\n}]+)", ct):
    try:
        vals[m.group(1)] = int(safe_eval(m.group(2).strip(), vals))
    except Exception:
        pass

def type_value(expr):
    try:
        return int(safe_eval(re.sub(r"\b\w+::", "", expr), vals))
    except Exception:
        return None

# --- parameter arrays -------------------------------------------------------------------------
ENTRY = re.compile(r'\{\s*(?:"([^"]*)"\s*,\s*)?([\w:|()\s]+?)\s*(?:,\s*(\w+)\s*)?\}')
# object-like macros that expand to parameter entries (format-string parameters)
objmacros = {}
for t in files.values():
    for m in re.finditer(r"#define[ \t]+(\w+)[ \t]+((?:[^\n]*\\\n)*[^\n]*)", t):
        body = m.group(2).replace("\\\n", " ")
        if "{" in body and "ParamType" in body:
            objmacros[m.group(1)] = strip_comments(body)

def expand(t):
    for _ in range(3):
        t = re.sub(r"\b(\w+)\b", lambda w: objmacros.get(w.group(1), w.group(1)), t)
    return t

arrays = {}
for t in texts.values():
    for m in re.finditer(r"ParamInfo\s+(\w+)\s*\[[^\]]*\]\s*=\s*\{(.*?)\}\s*;", t, re.S):
        arrays[m.group(1)] = [(n, ty, o not in ("", "0", "false")) for n, ty, o in ENTRY.findall(expand(m.group(2)))]

# --- definitions: name, alt name, parameter array positions --------------------------------
BASE = {
    "DEFINE_COMMAND_PLUGIN": (0, None, 2), "DEFINE_COMMAND_ALT_PLUGIN": (0, 1, 3),
    "DEFINE_COMMAND_PLUGIN_EXP": (0, None, 2), "DEFINE_COMMAND_ALT_PLUGIN_EXP": (0, 1, 3),
    "DEFINE_CMD_COND_PLUGIN": (0, None, 2), "DEFINE_CMD_ALT_COND_PLUGIN": (0, 1, 3),
    "DEFINE_CMD_COND_ONLY": (0, None, 1),
}
defs = defaultdict(list)
for f, t in texts.items():
    if f == CT_H:
        continue
    for m in re.finditer(r"(?<![#\w])(DEFINE_\w+)\s*\(([^()]*)\)", t):
        if m.group(1) not in BASE:
            continue
        args = [a.strip() for a in m.group(2).split(",")]
        ni, ai, pi = BASE[m.group(1)]
        if len(args) <= pi:
            continue
        pname = args[pi]
        params = [] if pname in ("nullptr", "NULL", "0") else arrays.get(pname)
        defs[args[ni]].append(dict(name=args[ni], alt=args[ai] if ai is not None else "",
                                   params=params, pname=pname, where=os.path.relpath(f, SRC)))

# --- registration: opcodes follow SetOpcodeBase, one per REG_CMD* or REG_EMPTY -----------------
main = files[MAIN]
load = main[main.index("NVSEPlugin_Load"):]
registered, op, skip = [], None, 0
comment_mismatch = []
for line in load.splitlines():
    s = line.strip()
    if s.startswith("#if"):
        skip += 1 if "JIP_DEBUG" in s else 0
        continue
    if s.startswith("#endif") and skip:
        skip -= 1
        continue
    if skip:
        continue
    m = re.search(r"SetOpcodeBase\((0x[0-9A-Fa-f]+)\)", s)
    if m:
        op = int(m.group(1), 16)
        continue
    code = strip_comments(s)
    for m in re.finditer(r"\bREG_(?:CMD(?:_\w+)?\((\w+)\)|EMPTY)", code):
        c = re.match(r"\s*/\*([0-9A-Fa-f]{4})\*/", line)
        if c and int(c.group(1), 16) != op:
            comment_mismatch.append(f"{m.group(1) or 'REG_EMPTY'}: comment {c.group(1)}, counted {op:04X}")
        if m.group(1):
            registered.append((m.group(1), op))
        op += 1

# --- compare -----------------------------------------------------------------------------------
tables = json.load(open(TABLES, encoding="utf-8"))
by_op = {c["opcode"]: c for c in tables["script"]}
by_name = defaultdict(list)
for c in tables["script"]:
    by_name[c["name"].lower()].append(c)

out = defaultdict(list)
seen = set()
for name, opc in registered:
    d = defs.get(name, [None])[-1]
    c = by_op.get(opc)
    if c is None or c["name"].lower() != name.lower():
        others = [f"{x['opcode']:#06x}" for x in by_name.get(name.lower(), [])]
        out["name at its opcode"].append(
            f"{name} {opc:#06x}: tables have {c['name'] if c else 'nothing'} there"
            + (f"; {name} is at {', '.join(others)}" if others else ""))
        continue
    seen.add(opc)
    if d is None:
        out["definition not found"].append(name)
        continue
    if d["params"] is None:
        out["parameter array not parsed"].append(f"{name}: {d['pname']}")
        continue
    src = [(type_value(t), o) for _, t, o in d["params"]]
    tab = [(p["type_id"], p["optional"]) for p in c["params"]]
    if len(src) != len(tab):
        out["parameter count"].append(f"{name} {opc:#06x}: source {len(src)}, tables {len(tab)}")
        continue
    for i, ((st, so), (tt, to), (_, tname, _)) in enumerate(zip(src, tab, d["params"])):
        if st is None:
            out["type name not resolved"].append(f"{name} #{i + 1}: {tname}")
        elif st != tt:
            out["parameter type"].append(f"{name} #{i + 1}: source {tname} ({st:#x}), tables {tt:#x}")
        if so != to:
            out["optional flag"].append(f"{name} #{i + 1}: source {'optional' if so else 'required'}, tables {'optional' if to else 'required'}")
    if d["alt"] and d["alt"].lower() != (c.get("short_name") or "").lower():
        out["short name"].append(f"{name}: source {d['alt']}, tables {c.get('short_name') or '(none)'}")

blocks = sorted({o & 0xFF00 for _, o in registered})
lo, hi = min(o for _, o in registered), max(o for _, o in registered)
for c in tables["script"]:
    if lo <= c["opcode"] <= hi and c["opcode"] not in seen and c.get("name") not in ("", "NONE"):
        out["in the tables' JIP range, not registered by the source"].append(f"{c['name']} {c['opcode']:#06x}")
if comment_mismatch:
    out["opcode comments that disagree with the count"] = comment_mismatch

print(f"JIP LN: {len(registered)} commands registered ({lo:#06x}..{hi:#06x}), {len(seen)} matched by opcode and name")
for k, v in out.items():
    print(f"\n== {k} ({len(v)})")
    for line in v[:SHOW]:
        print("  ", line)
    if len(v) > SHOW:
        print(f"   ... {len(v) - SHOW} more")
print("\nno differences" if not out else f"\n{sum(map(len, out.values()))} difference(s)")
sys.exit(1 if out else 0)
