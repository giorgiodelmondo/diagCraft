"""Reference outputs of the original lDiagrams Lua symbol generators and helpers.

Runs lDiagrams' symhelpers.lua + libs/<lib>/generators.lua in an embedded Lua 5.4 (lupa) over the
parameters used by the symbols in diagCraft's libs/*/*.json plus edge values, and over a set of
helper calls (helpers.lua next to this script), and writes generators.json / helpers.json next to
this script. The Rust test tests/it/generators.rs compares the Rhai ports against them.

    pip install lupa
    python crates/symgen/tests/data/gen_refs.py [path/to/lDiagrams]
"""

import glob
import json
import os
import sys

from lupa import LuaError, lua54

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))  # diagCraft
LD = sys.argv[1] if len(sys.argv) > 1 else os.path.normpath(os.path.join(ROOT, "..", "lDiagrams"))
LIBS = ["electrical", "electronics", "instruments", "network", "rf"]

# Lua table -> JSON text with the rules of lDiagrams' LuaGenerator::toJson (sequences become arrays,
# other tables objects, functions are skipped; numbers with full precision).
TO_JSON = r"""
local function enc(v, depth)
    depth = depth or 0
    if depth > 64 then return "null" end
    local t = type(v)
    if t == "nil" then return "null" end
    if t == "boolean" then return v and "true" or "false" end
    if t == "number" then
        if math.type(v) == "integer" then return string.format("%d", v) end
        if v ~= v or v == math.huge or v == -math.huge then return "null" end
        return string.format("%.17g", v)
    end
    if t == "string" then
        return '"' .. v:gsub('[%c"\\]', function(c)
            local m = { ['"'] = '\\"', ['\\'] = '\\\\', ['\n'] = '\\n', ['\r'] = '\\r', ['\t'] = '\\t' }
            return m[c] or string.format("\\u%04x", c:byte())
        end) .. '"'
    end
    if t ~= "table" then return "null" end
    local n, count, onlyInts = #v, 0, true
    for k in pairs(v) do
        count = count + 1
        if math.type(k) ~= "integer" then onlyInts = false end
    end
    local out = {}
    if onlyInts and count == n then
        for i = 1, n do out[#out + 1] = enc(v[i], depth + 1) end
        return "[" .. table.concat(out, ",") .. "]"
    end
    local keys = {}
    for k, x in pairs(v) do
        if (type(k) == "string" or math.type(k) == "integer") and type(x) ~= "function" then keys[#keys + 1] = k end
    end
    table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
    for _, k in ipairs(keys) do out[#out + 1] = enc(tostring(k)) .. ":" .. enc(v[k], depth + 1) end
    return "{" .. table.concat(out, ",") .. "}"
end
return enc
"""

# Edge values per generator (clamping, odd counts, strings from the UI, missing parameters).
EDGES = {
    ("electrical", "busbar"): [{}, {"n": 0}, {"n": 1}, {"n": 5}, {"n": 32}, {"n": 33}, {"n": "3"}, {"n": "x"}, {"n": 2.7}],
    ("electrical", "ansi_relay"): [{}, {"code": 21}, {"code": "ABCDEFGH"}, {"code": "1"}],
    ("electrical", "terminal_block"): [{}, {"n": 0}, {"n": 1}, {"n": 64}, {"n": 65}],
    ("electrical", "plc_io"): [{}, {"kind": "di", "n": 9}, {"kind": "AO", "n": 1}, {"kind": "XX", "n": 3}, {"kind": "DO", "n": 64},
                               {"kind": "AI", "n": 65}, {"kind": "DI", "n": 0}],
    ("electronics", "ic_box"): [{}, {"pins": 2}, {"pins": 3}, {"pins": 7}, {"pins": 1}, {"pins": 200}, {"pins": 201},
                                {"table": "1;2;3"}, {"table": " 1 : A ; 2:B:input\n3::output;4:LONGNAME:bidirectional;5"},
                                {"table": "1:VCC:power_in;2:IN:input;3:EN:input;4:OUT:output;5:FB:input"}, {"table": ""}],
    ("electronics", "header"): [{}, {"rows": 2, "pins": 1}, {"rows": 2, "pins": 7}, {"rows": 3, "pins": 4}, {"rows": 0, "pins": 101},
                                {"rows": 2, "pins": 100}],
    ("electronics", "terminal"): [{}, {"pins": 1}, {"pins": 48}, {"pins": 49}],
    ("electronics", "spnt"): [{}, {"n": 1}, {"n": 2}, {"n": 3}, {"n": 16}, {"n": 17}],
    ("electronics", "dipswitch"): [{}, {"n": 1}, {"n": 16}, {"n": 17}],
    ("electronics", "resnet"): [{}, {"n": 1}, {"n": 2}, {"n": 16}, {"n": 17}],
    ("instruments", "scope"): [{}, {"ch": 1, "digital": 0}, {"ch": 3, "digital": 1}, {"ch": 5, "digital": 32}, {"ch": 9, "digital": 33},
                               {"ch": 0, "digital": -1}, {"ch": 6, "digital": 8}],
    ("instruments", "vna"): [{}, {"ports": 1}, {"ports": 3}, {"ports": 8}, {"ports": 9}, {"ports": 0}],
    ("instruments", "psu"): [{}, {"ch": 0}, {"ch": 4}, {"ch": 5}],
    ("network", "switch"): [{}, {"n": 0, "sfp": 0, "qsfp": 0}, {"n": 1, "sfp": 1, "qsfp": 1, "poe": "yes", "layer": 3},
                            {"n": 96, "sfp": 64, "qsfp": 36, "layer": 1, "poe": True}, {"n": 97, "sfp": 65, "qsfp": 37, "layer": 4},
                            {"n": 3, "sfp": 0, "qsfp": 2, "poe": "true"}, {"n": 0, "sfp": 3, "qsfp": 0, "layer": 0}],
    ("network", "rack"): [{}, {"u": 3}, {"u": 4}, {"u": 7}, {"u": 60}, {"u": 61}],
    ("network", "patch_panel"): [{}, {"n": 1}, {"n": 2}, {"n": 3}, {"n": 13}, {"n": 96}, {"n": 97}],
    ("network", "fiber_panel"): [{}, {"n": 2}, {"n": 7}, {"n": 36}],
    ("network", "pdu"): [{}, {"n": 0}, {"n": 1}, {"n": 48}, {"n": 49}],
    ("network", "din_switch"): [{}, {"n": 1, "sfp": 4}, {"n": 2, "sfp": 1}, {"n": 3, "sfp": 0}, {"n": 24, "sfp": 4}, {"n": 25, "sfp": 5},
                                {"n": 0, "sfp": -1}, {"n": 7, "sfp": 3}],
    ("rf", "spnt"): [{}, {"n": 1}, {"n": 5}, {"n": 16}, {"n": 17}],
    ("rf", "splitter"): [{}, {"n": 1}, {"n": 2}, {"n": 5}, {"n": 32}, {"n": 33}],
}


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def new_state():
    lua = lua54.LuaRuntime(unpack_returned_tuples=True)
    S = lua.execute(read(os.path.join(LD, "src", "library", "lua", "symhelpers.lua")))
    lua.globals().S = S
    return lua, lua.execute(TO_JSON)


def to_lua(lua, v):
    if isinstance(v, dict):
        return lua.table_from({k: to_lua(lua, x) for k, x in v.items()})
    if isinstance(v, list):
        return lua.table_from([to_lua(lua, x) for x in v])
    return v


def used_params():
    out = {}
    for lib in LIBS:
        for f in sorted(glob.glob(os.path.join(ROOT, "libs", lib, "*.json"))):
            for s in json.loads(read(f)).get("symbols", []):
                if "generator" in s:
                    key = (lib, s["generator"])
                    p = s.get("params", {})
                    lst = out.setdefault(key, [])
                    if p not in lst:
                        lst.append(p)
    return out


def generators():
    cases = []
    used = used_params()
    for lib in LIBS:
        lua, enc = new_state()
        gens = lua.execute(read(os.path.join(LD, "libs", lib, "generators.lua")))
        names = sorted(k for k in gens.keys())
        for name in names:
            params = used.get((lib, name), []) + EDGES.get((lib, name), [])
            if not params:
                raise SystemExit(f"no parameters for {lib}:{name}")
            for p in params:
                case = {"lib": lib, "generator": name, "params": p}
                try:
                    case["result"] = json.loads(enc(gens[name](to_lua(lua, p))))
                except LuaError as e:  # the port must fail as well
                    case["error"] = str(e)
                cases.append(case)
    return cases


def helpers():
    lua, enc = new_state()
    cases = lua.execute(read(os.path.join(HERE, "helpers.lua")))
    out = []
    for i in range(1, len(cases) + 1):
        out.append(json.loads(enc(cases[i])))
    return out


def main():
    gen = generators()
    with open(os.path.join(HERE, "generators.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(gen, f, indent=1, sort_keys=True, ensure_ascii=False)
        f.write("\n")
    hel = helpers()
    with open(os.path.join(HERE, "helpers.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(hel, f, indent=1, sort_keys=True, ensure_ascii=False)
        f.write("\n")
    print(f"{len(gen)} generator cases, {len(hel)} helper cases")


if __name__ == "__main__":
    main()
