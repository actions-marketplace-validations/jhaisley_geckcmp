"""Check geckcmp's command tables against the xNVSE source.

For every command xNVSE registers (ADD_CMD in CommandTable.cpp), compare its name, short name,
parameter count, parameter types and optional flags with all.json. Check out the xNVSE tag that
matches your installed nvse_1_4.dll. The source is only read, nothing from it is copied.

    uv run tools/nvsecmp.py <xNVSE checkout> [--tables local/tables/all.json]

Exits 1 when anything differs. Expected and not reported as differences: the debug-only
commands (AddDebugCommands) and the con_ commands xNVSE copies from the console table at
runtime, which the source doesn't define.
"""
import argparse, glob, json, os, re, sys
from collections import defaultdict
from safeeval import safe_eval

ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
ap.add_argument("source", help="xNVSE checkout (the repository root)")
ap.add_argument("--tables", default="local/tables/all.json", help="geckcmp's tables (from extract --live)")
ap.add_argument("--show", type=int, default=40, help="how many examples to print per kind")
opts = ap.parse_args()
SRC = os.path.normpath(os.path.join(opts.source, "nvse", "nvse"))
TABLES, SHOW = opts.tables, opts.show

paths = [g for d in (SRC, os.path.join(SRC, "..", "Algohol")) for e in ("*.h", "*.cpp")
         for g in glob.glob(os.path.join(d, e))]
files = {os.path.normpath(f): open(f, encoding="utf-8", errors="replace").read() for f in paths}

# one pass, left to right, so a `/*` inside a `//` comment or a string starts nothing
COMMENT = re.compile(r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|/\*.*?\*/|//[^\n]*', re.S)

def strip_comments(t):
    return COMMENT.sub(lambda m: m.group(0) if m.group(0)[0] in "\"'" else " ", t)

texts = {f: strip_comments(t) for f, t in files.items()}
alltext = "\n".join(texts.values())
CT_H = os.path.join(SRC, "CommandTable.h")
CT_CPP = os.path.join(SRC, "CommandTable.cpp")

# --- parameter type values ----------------------------------------------------------------
def enum_values(text, prefix):
    return {m.group(1): m.group(2).strip()
            for m in re.finditer(r"\b(%s\w+)\s*=\s*([^,\n}]+)" % prefix, text)}

ptype = {}
for k, v in enum_values(texts[CT_H], "kParamType_").items():
    try:
        ptype[k] = int(v, 0)
    except ValueError:
        pass
tok = {}
m = re.search(r"enum\s+Token_Type\s*:?\s*\w*\s*\{(.*?)\}", alltext, re.S)
if m:
    i = 0
    for part in m.group(1).split(","):
        part = part.strip()
        if not part:
            continue
        name, _, val = part.partition("=")
        if val.strip():
            try:
                i = int(safe_eval(val.strip(), tok))
            except Exception:
                pass
        tok[name.strip()] = i
        i += 1
nvse_raw = enum_values(alltext, "kNVSEParamType_")
nvse = {}
for _ in range(5):
    for k, v in nvse_raw.items():
        if k not in nvse:
            try:
                nvse[k] = int(safe_eval(v, {**tok, **nvse}))
            except Exception:
                pass

def type_value(name):
    # a name, a number, or a combination (`kNVSEParamType_ArrayIndex | kNVSEParamType_Slice`)
    expr = re.sub(r"\b\w+::", "", name)
    try:
        return int(safe_eval(expr, {**tok, **ptype, **nvse}))
    except Exception:
        return None

# --- parameter arrays -----------------------------------------------------------------------
# object-like macros that expand to parameter entries (FORMAT_STRING_PARAMS)
objmacros = {}
for t in files.values():
    for m in re.finditer(r"#define[ \t]+(\w+)[ \t]+((?:[^\n]*\\\n)*[^\n]*)", t):
        body = m.group(2).replace("\\\n", " ")
        if "{" in body and '"' in body:
            objmacros[m.group(1)] = strip_comments(body)

def expand(t):
    for _ in range(3):
        t = re.sub(r"\b(\w+)\b", lambda w: objmacros.get(w.group(1), w.group(1)), t)
    return t

ENTRY = re.compile(r'\{\s*(?:\.typeStr\s*=\s*)?"([^"]*)"\s*,\s*(?:\.typeID\s*=\s*)?([\w:|()\s]+?)\s*,'
                   r'\s*(?:\.isOptional\s*=\s*)?(\w+)\s*\}')
arrays = {}
for t in texts.values():
    for m in re.finditer(r"ParamInfo\s+(\w+)\s*\[[^\]]*\]\s*=\s*\{(.*?)\}\s*;", t, re.S):
        entries = ENTRY.findall(expand(m.group(2)))
        arrays[m.group(1)] = [(n, ty, opt not in ("0", "false")) for n, ty, opt in entries]

# --- command definitions --------------------------------------------------------------------
def split_args(s, start):
    """Arguments of a macro call whose '(' is at s[start]."""
    depth, i, cur, args, quote = 0, start, "", [], None
    while i < len(s):
        c = s[i]
        if quote:
            cur += c
            if c == "\\":
                cur += s[i + 1]
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'":
            quote = c
            cur += c
        elif c == "(":
            depth += 1
            if depth > 1:
                cur += c
        elif c == ")":
            depth -= 1
            if depth == 0:
                args.append(cur.strip())
                return args
            cur += c
        elif c == "," and depth == 1:
            args.append(cur.strip())
            cur = ""
        else:
            cur += c
        i += 1
    return None

# argument positions: name, alt name, explicit parameter count, parameter array
BASE = {
    "DEFINE_CMD_FULL": (0, 1, 4, 5), "DEFINE_CMD_FULL_VER": (0, 1, 4, 5),
    "DEFINE_CMD_ALT": (0, 1, 4, 5), "DEFINE_CMD_ALIAS": (0, 1, None, 4),
    "DEFINE_CMD_ALT_EXP": (0, 1, None, 4), "DEFINE_COMMAND": (0, None, 3, 4),
    "DEFINE_CMD": (0, None, None, 3), "DEFINE_COMMAND_EXP": (0, None, None, 3),
    "DEFINE_CMD_VER_EXP": (0, None, None, 3), "DEFINE_COMMAND_PLUGIN": (0, None, None, 3),
    "DEFINE_COMMAND_ALT_PLUGIN": (0, 1, None, 4), "DEFINE_COMMAND_PLUGIN_EXP": (0, None, None, 3),
    "DEFINE_COMMAND_ALT_PLUGIN_EXP": (0, 1, None, 4), "DEFINE_CMD_ALT_COND_ANY": (0, 1, None, 4),
    "DEFINE_CMD_ALT_COND": (0, 1, None, 4), "DEFINE_CMD_ALT_COND_PLUGIN": (0, 1, None, 4),
    "DEFINE_CMD_COND": (0, None, None, 3), "DEFINE_CMD_COND_PLUGIN": (0, None, None, 3),
}
wrappers = {}
for f, t in texts.items():
    if f != CT_H:
        for m in re.finditer(r"#define\s+(DEFINE_\w+)\s*\(([^)]*)\)\s*(DEFINE_\w+\s*\(.*)", t):
            wrappers[m.group(1)] = ([p.strip() for p in m.group(2).split(",")],
                                    m.group(3).strip().rstrip(";"))

defs = defaultdict(list)  # kCommandInfo name -> definition
def define(macro, args, where):
    if macro in wrappers:
        params, body = wrappers[macro]
        sub = dict(zip(params, args))
        body = re.sub(r"\b\w+\b", lambda w: sub.get(w.group(0), w.group(0)), body)
        m = re.match(r"(DEFINE_\w+)\s*", body)
        a = split_args(body, m.end())
        if a is not None:
            define(m.group(1), a, where)
        return
    if macro not in BASE:
        return
    ni, ai, numi, pi = BASE[macro]
    if len(args) <= pi:
        return
    name, pname = args[ni], args[pi]
    params = arrays.get(pname, [] if pname in ("NULL", "0", "nullptr", "") else None)
    if params is not None and numi is not None:
        try:
            params = params[: int(args[numi], 0)]
        except ValueError:
            pass
    info = name
    if macro == "DEFINE_CMD_FULL_VER":
        info = "_".join([name] + args[7:10])
    elif macro == "DEFINE_CMD_VER_EXP":
        info = "_".join([name] + args[4:7])
    defs[info].append(dict(name=name, alt=args[ai] if ai is not None else "", params=params,
                           pname=pname, where=os.path.basename(where)))

for f, t in texts.items():
    if f == CT_H:
        continue
    for m in re.finditer(r"(?<![#\w])(DEFINE_\w+)\s*\(", t):
        if re.search(r"#\s*define\s*$", t[max(0, m.start() - 20):m.start()]):
            continue
        args = split_args(t, m.end() - 1)
        if args:
            define(m.group(1), args, f)

# commands written out as structs: CommandInfo kCommandInfo_Let = { "Let", "", 0, ... };
for f, t in texts.items():
    for m in re.finditer(r"CommandInfo\s+kCommandInfo_(\w+)\s*=\s*\{", t):
        # split_args counts parentheses; reuse it on a copy with this brace as a parenthesis
        s = t[: m.end() - 1] + "(" + t[m.end():]
        end = s.find("};", m.end())
        fields = split_args(s[: end] + ")", m.end() - 1)
        if not fields or len(fields) < 7:
            continue
        name, alt, pname = fields[0].strip('"'), fields[1].strip('"'), fields[6]
        params = arrays.get(pname, [] if pname in ("NULL", "0", "nullptr", "") else None)
        if params is not None:
            try:
                params = params[: int(fields[5], 0)]
            except ValueError:
                pass
        defs[m.group(1)].append(dict(name=name, alt=alt, params=params, pname=pname,
                                     where=os.path.basename(f)))

# registered commands, in registration order
registered = []
for m in re.finditer(r"(?m)^(?!\s*#).*?\bADD_CMD(?:_VER)?(?:_RET)?\(([^;]*)\)\s*;", texts[CT_CPP]):
    a = [x.strip() for x in m.group(1).split(",")]
    if "_VER" in m.group(0):
        a = [a[0]] + a[-3:]
        registered.append("_".join(a))
    else:
        registered.append(a[0])
# commands only debug builds register
dbg = re.search(r"CommandTable::AddDebugCommands\s*\(\s*\)\s*\{(.*?)\n\}", texts[CT_CPP], re.S)
debug = set(re.findall(r"\bADD_CMD(?:_RET)?\(\s*(\w+)", dbg.group(1))) if dbg else set()
registered = [r for r in registered if r not in debug]

# --- compare --------------------------------------------------------------------------------
tables = json.load(open(TABLES, encoding="utf-8"))
ours = defaultdict(list)
for c in tables["script"]:
    if c.get("name"):
        ours[c["name"].lower()].append(c)

out = defaultdict(list)
compared = set()
for info in registered:
    if info not in defs:
        out["registered but definition not found"].append(info)
        continue
    d = defs[info][-1]
    key = d["name"].lower()
    cands = ours.get(key, [])
    if not cands:
        out["in the source, not in the tables"].append(f"{d['name']} ({d['where']})")
        continue
    if d["params"] is None:
        out["parameter array not parsed"].append(f"{d['name']}: {d['pname']}")
        continue
    src = [(type_value(t), opt) for _, t, opt in d["params"]]
    # an xNVSE command is in xNVSE's opcode block; prefer that copy when a plugin reuses the name
    c = min(cands, key=lambda c: (not 0x1400 <= c["opcode"] < 0x2000, c["opcode"]))
    compared.add(c["opcode"])
    tab = [(p["type_id"], p["optional"]) for p in c["params"]]
    if len(src) != len(tab):
        out["parameter count"].append(f"{d['name']} {c['opcode']:#06x}: source {len(src)}, tables {len(tab)}")
        continue
    for i, ((st, so), (tt, to), (_, tname, _)) in enumerate(zip(src, tab, d["params"])):
        if st is None:
            out["type name not resolved"].append(f"{d['name']} #{i + 1}: {tname}")
        elif st != tt:
            out["parameter type"].append(f"{d['name']} #{i + 1}: source {tname} ({st:#x}), tables {tt:#x}")
        if so != to:
            out["optional flag"].append(f"{d['name']} #{i + 1}: source {'optional' if so else 'required'}, tables {'optional' if to else 'required'}")
    if d["alt"] and d["alt"].lower() != (c.get("short_name") or "").lower():
        out["short name"].append(f"{d['name']}: source {d['alt']}, tables {c.get('short_name') or '(none)'}")

# what the tables hold in xNVSE's opcode block that the source doesn't register; con_ commands
# are console commands xNVSE imports at runtime (ImportConsoleCommand)
console = 0
for c in tables["script"]:
    if 0x1400 <= c["opcode"] < 0x2000 and c["opcode"] not in compared and c.get("name"):
        if c["name"].startswith("con_"):
            console += 1
        else:
            out["in the tables' xNVSE block, not in the source"].append(f"{c['name']} {c['opcode']:#06x}")

print(f"xNVSE: {len(registered)} commands registered, {len(compared)} compared "
      f"({len(debug)} debug-only and {console} console imports skipped)")
for k, v in out.items():
    print(f"\n== {k} ({len(v)})")
    for line in v[:SHOW]:
        print("  ", line)
    if len(v) > SHOW:
        print(f"   ... {len(v) - SHOW} more")
print("\nno differences" if not out else f"\n{sum(map(len, out.values()))} difference(s)")
sys.exit(1 if out else 0)
