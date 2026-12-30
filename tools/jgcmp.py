"""Check geckcmp's command tables against the JohnnyGuitar NVSE source (or another plugin's).

For every command registered in NVSEPlugin_Load, compute its opcode (from each SetOpcodeBase, one
per REG_CMD or REG_TYPED_CMD) and compare the name, short name, parameter count, parameter types
and optional flags with all.json at that opcode. Macro argument positions are read from the
macros' own #define signatures, so other plugins built on the xNVSE headers mostly work too
(pass --main). Check out the commit that matches your installed plugin: the opcodes tell, since
a wrong commit shows commands one slot off. The source is only read, nothing from it is copied.

    uv run tools/jgcmp.py <JohnnyGuitarNVSE checkout> [--tables local/tables/all.json]

Exits 1 when anything differs.
"""
import argparse, glob, json, os, re, sys
from collections import defaultdict
from safeeval import safe_eval

ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
ap.add_argument("source", help="JohnnyGuitarNVSE checkout")
ap.add_argument("--main", default="JG/JohnnyGuitarNVSE.cpp", help="the file with NVSEPlugin_Load, in the checkout")
ap.add_argument("--tables", default="local/tables/all.json", help="geckcmp's tables (from extract --live)")
ap.add_argument("--show", type=int, default=40, help="how many examples to print per kind")
opts = ap.parse_args()
SRC = os.path.normpath(opts.source)
MAIN = os.path.normpath(os.path.join(SRC, opts.main))
TABLES, SHOW = opts.tables, opts.show

files = {os.path.normpath(f): open(f, encoding="utf-8", errors="replace").read()
         for e in ("**/*.h", "**/*.hpp", "**/*.cpp") for f in glob.glob(os.path.join(SRC, e), recursive=True)}

# one pass, left to right, so a `/*` inside a `//` comment or a string starts nothing
COMMENT = re.compile(r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|/\*.*?\*/|//[^\n]*', re.S)

def strip_comments(t):
    return COMMENT.sub(lambda m: m.group(0) if m.group(0)[0] in "\"'" else " ", t)

texts = {f: strip_comments(t) for f, t in files.items()}
alltext = "\n".join(texts.values())

# --- type values --------------------------------------------------------------------------
vals = {}
for m in re.finditer(r"enum\s+(?:class\s+)?\w*\s*(?::\s*\w+\s*)?\{(.*?)\}", alltext, re.S):
    body = m.group(1)
    if "kTokenType_" not in body and "kParamType_" not in body and "kNVSEParamType_" not in body:
        continue
    i = 0
    for part in body.split(","):
        part = part.strip()
        if not part:
            continue
        k, _, v = part.partition("=")
        k = k.strip()
        if v.strip():
            try:
                i = int(safe_eval(re.sub(r"\b\w+::", "", v.strip()), vals))
            except Exception:
                continue
        if re.fullmatch(r"\w+", k):
            vals.setdefault(k, i)
        i += 1

def type_value(expr):
    try:
        return int(safe_eval(re.sub(r"\b\w+::", "", expr), vals))
    except Exception:
        return None

# --- parameter arrays -----------------------------------------------------------------------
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

ENTRY = re.compile(r'\{\s*(?:(?:\.typeStr\s*=\s*)?"([^"]*)"\s*,\s*)?(?:\.typeID\s*=\s*)?([\w:|()\s]+?)\s*'
                   r'(?:,\s*(?:\.isOptional\s*=\s*)?(\w+)\s*)?\}')
arrays = {}
for t in texts.values():
    for m in re.finditer(r"ParamInfo\s+(\w+)\s*\[[^\]]*\]\s*=\s*\{(.*?)\}\s*;", t, re.S):
        arrays[m.group(1)] = [(n, ty, o not in ("", "0", "false"))
                              for n, ty, o in ENTRY.findall(expand(m.group(2)))]

# --- macros: positions of name / altName / numParams / paramInfo, from the signatures ----
def split_args(s, start):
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

macros = {}   # name -> ("info", positions) or ("wrap", params, body)
for t in files.values():
    for m in re.finditer(r"#define[ \t]+(DEFINE_\w+)\(([^)]*)\)[ \t]*((?:[^\n]*\\\n)*[^\n]*)", t):
        params = [p.strip() for p in m.group(2).split(",")]
        body = m.group(3).replace("\\\n", " ")
        if "CommandInfo" in body:
            pos = {p: params.index(p) for p in ("name", "altName", "numParams", "paramInfo") if p in params}
            macros[m.group(1)] = ("info", pos)
        elif re.match(r"\s*DEFINE_\w+\s*\(", body):
            macros[m.group(1)] = ("wrap", params, body.strip().rstrip(";"))

defs = defaultdict(list)
def define(macro, args, where):
    kind = macros.get(macro)
    if not kind:
        return
    if kind[0] == "wrap":
        sub = dict(zip(kind[1], args))
        body = re.sub(r"\b\w+\b", lambda w: sub.get(w.group(0), w.group(0)), kind[2])
        m = re.match(r"\s*(DEFINE_\w+)\s*", body)
        a = split_args(body, m.end())
        if a is not None:
            define(m.group(1), a, where)
        return
    pos = kind[1]
    if "name" not in pos or "paramInfo" not in pos or len(args) <= pos["paramInfo"]:
        return
    name, pname = args[pos["name"]], args[pos["paramInfo"]]
    params = [] if pname in ("nullptr", "NULL", "0", "") else arrays.get(pname)
    if params is not None and "numParams" in pos:
        try:
            params = params[: int(args[pos["numParams"]], 0)]
        except ValueError:
            pass
    alt = args[pos["altName"]] if "altName" in pos else ""
    defs[name].append(dict(name=name, alt=alt, params=params, pname=pname, where=os.path.relpath(where, SRC)))

for f, t in texts.items():
    for m in re.finditer(r"(?<![#\w])(DEFINE_\w+)\s*\(", t):
        if re.search(r"#\s*define\s*$", t[max(0, m.start() - 20):m.start()]):
            continue
        args = split_args(t, m.end() - 1)
        if args:
            define(m.group(1), args, f)

# commands written as a literal CommandInfo: { longName, shortName, opcode, helpText, needsParent,
# numParams, params, ... }
for f, t in texts.items():
    for m in re.finditer(r"\bCommandInfo\s+kCommandInfo_(\w+)\s*=\s*\{", t):
        inner = t[m.end():]
        depth, end = 1, None
        for i, c in enumerate(inner):
            depth += c == "{"
            depth -= c == "}"
            if depth == 0:
                end = i
                break
        args = split_args("(" + inner[:end] + ")", 0) if end is not None else None
        if not args or len(args) < 7:
            continue
        name = m.group(1)
        pname = args[6]
        params = [] if pname in ("nullptr", "NULL", "0", "") else arrays.get(pname)
        if params is not None:
            try:
                params = params[: int(args[5], 0)]
            except ValueError:
                pass
        alt = args[1].strip('"')
        defs[name].append(dict(name=name, alt=alt, params=params, pname=pname, where=os.path.relpath(f, SRC)))

# --- registration -------------------------------------------------------------------------
# Walk NVSEPlugin_Load in order: SetOpcodeBase, the REG_* macros and nvse->RegisterCommand /
# RegisterTypedCommand(&kCommandInfo_X) calls each take the next opcode. A call to a function
# defined in the source (`RegisterAllCommands(nvse)`, `Ns::RegisterCommands(nvse)`) is followed
# into its body, in call order, when that body registers commands itself or through others.
# macros that are only true in a debug build (`#define EnableSafeExtractArgsTests true && _DEBUG`)
DEBUG_ONLY = {"0", "_DEBUG"} | {m.group(1) for m in re.finditer(
    r"#define[ \t]+(\w+)[ \t]+[^\n]*&&[ \t]*_DEBUG\b", alltext)}
DEBUG_IF = re.compile(r"#\s*(?:ifdef\s+_DEBUG|if\s+(?:" + "|".join(map(re.escape, DEBUG_ONLY))
                      + r"))\b(.*?)#\s*endif", re.S)

def no_debug(t):
    # release builds leave out what is under #ifdef _DEBUG, #if _DEBUG, #if 0 and the like, and
    # keep an #else branch
    def keep(m):
        _, sep, release = m.group(1).partition("#else")
        return release if sep else " "
    return DEBUG_IF.sub(keep, t)

def body_at(t, brace):
    depth = 0
    for i in range(brace, len(t)):
        if t[i] == "{":
            depth += 1
        elif t[i] == "}":
            depth -= 1
            if depth == 0:
                return t[brace + 1:i]
    return ""

funcs = defaultdict(list)   # function name -> [(namespace or class, body)]
FUNC = re.compile(r"\b(?:void|bool|int|static\s+void)\s+(?:(\w+)::)?(\w+)\s*\([^;{)]*\)\s*\{")
for t in texts.values():
    t = no_debug(t)
    spaces = [(m.start(), m.group(1), m.end() - 1) for m in re.finditer(r"\bnamespace\s+(\w+)\s*\{", t)]
    for m in FUNC.finditer(t):
        owner = m.group(1)
        if owner is None:
            # the innermost namespace whose braces enclose the definition
            for start, name, brace in spaces:
                if start < m.start() and m.start() < brace + 1 + len(body_at(t, brace)):
                    owner = name
        funcs[m.group(2)].append((owner, body_at(t, m.end() - 1)))

STEP = re.compile(r"SetOpcodeBase\(\s*(0x[0-9A-Fa-f]+|\w+)\s*\)|\bREG_(?:TYPED_)?CMD(?:_[A-Z]+)?\(\s*(\w+)|\bREG_EMPTY\b"
                  r"|\bRegister(?:Typed)?Command\(\s*&\s*kCommandInfo_(\w+)"
                  r"|(?<![\w.>])(?:(\w+)::)?(\w+)\s*\(")

def resolve(owner, name):
    cands = funcs.get(name, [])
    if owner is not None:
        cands = [c for c in cands if c[0] == owner]
    return cands[0][1] if len(cands) == 1 else None

def opcode_value(arg):
    # a literal, or a variable set to one (`UInt32 CurrentOpcode = 0x3C93;` in ShowOff)
    if arg.lower().startswith("0x"):
        return int(arg, 16)
    m = re.search(rf"\b{re.escape(arg)}\s*=\s*(0x[0-9A-Fa-f]+)", alltext)
    return int(m.group(1), 16) if m else None

registered, op = [], None
def walk(text, stack):
    global op
    for m in STEP.finditer(text):
        if m.group(1):
            op = opcode_value(m.group(1))
        elif m.group(2) or m.group(3) or m.group(0).startswith("REG_EMPTY"):
            if op is not None:
                if m.group(2) or m.group(3):
                    registered.append((m.group(2) or m.group(3), op))
                op += 1
        elif m.group(5) and m.group(5) not in ("SetOpcodeBase", "RegisterCommand", "RegisterTypedCommand"):
            key = (m.group(4), m.group(5))
            body = resolve(*key)
            if body is not None and key not in stack and registers(body, stack | {key}):
                walk(body, stack | {key})

def registers(text, stack):
    if re.search(r"SetOpcodeBase|\bREG_(?:TYPED_)?CMD(?:_[A-Z]+)?\(|\bREG_EMPTY\b|Register(?:Typed)?Command\(", text):
        return True
    for m in re.finditer(r"(?<![\w.>])(?:(\w+)::)?(\w+)\s*\(", text):
        key = (m.group(1), m.group(2))
        body = resolve(*key)
        if body is not None and key not in stack and registers(body, stack | {key}):
            return True
    return False

main = no_debug(texts[MAIN])
load = main.index("NVSEPlugin_Load")
walk(body_at(main, main.index("{", load)), frozenset())

# --- compare ------------------------------------------------------------------------------
tables = json.load(open(TABLES, encoding="utf-8"))
by_op = {c["opcode"]: c for c in tables["script"]}
by_name = defaultdict(list)
for c in tables["script"]:
    by_name[c["name"].lower()].append(c)

out = defaultdict(list)
seen = set()
nparams = 0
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
    nparams += len(src)
    for i, ((st, so), (tt, to), (_, tname, _)) in enumerate(zip(src, tab, d["params"])):
        if st is None:
            out["type name not resolved"].append(f"{name} #{i + 1}: {tname}")
        elif st != tt:
            out["parameter type"].append(f"{name} #{i + 1}: source {tname} ({st:#x}), tables {tt:#x}")
        if so != to:
            out["optional flag"].append(f"{name} #{i + 1}: source {'optional' if so else 'required'}, tables {'optional' if to else 'required'}")
    if d["alt"] and d["alt"].lower() != (c.get("short_name") or "").lower():
        out["short name"].append(f"{name}: source {d['alt']}, tables {c.get('short_name') or '(none)'}")

lo, hi = min(o for _, o in registered), max(o for _, o in registered)
for c in tables["script"]:
    if lo <= c["opcode"] <= hi and c["opcode"] not in seen and c.get("name") not in ("", "NONE"):
        out["in the tables' range, not registered by the source"].append(f"{c['name']} {c['opcode']:#06x}")
for c in tables["script"]:
    if hi < c["opcode"] <= (hi | 0xFF) and c.get("name") not in ("", "NONE"):
        out["in the tables just past the source's last opcode"].append(f"{c['name']} {c['opcode']:#06x}")

print(f"{len(registered)} commands registered ({lo:#06x}..{hi:#06x}), {len(seen)} matched by opcode "
      f"and name, {nparams} parameters compared")
for k, v in out.items():
    print(f"\n== {k} ({len(v)})")
    for line in v[:SHOW]:
        print("  ", line)
    if len(v) > SHOW:
        print(f"   ... {len(v) - SHOW} more")
print("\nno differences" if not out else f"\n{sum(map(len, out.values()))} difference(s)")
sys.exit(1 if out else 0)
