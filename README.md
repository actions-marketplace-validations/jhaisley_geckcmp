# geckcmp

A standalone compiler for Fallout: New Vegas scripts written in native GECK syntax, including the
xNVSE extensions (`let`, arrays, `while` loops, user-defined functions, `call`). It writes the
compiled script records straight into a plugin, so a build needs no GECK and no clicking.

**Status:** the compiler reproduces the GECK byte for byte on 2,570 of the 2,576 scripts in `FalloutNV.esm` (see [docs/known-differences.md](docs/known-differences.md)) and on all 35 scripts of a real xNVSE mod that uses `let`, arrays, loops, user-defined functions and `call`. Writing compiled scripts into a plugin (`geckcmp compile`) is next.

## How it is checked

Every script the GECK has compiled carries its source text (SCTX) next to the GECK's own bytecode.
geckcmp compiles that source and must reproduce the GECK's output byte for byte: the vanilla
master files hold about 2,500 such scripts.

## Game data stays on your machine

geckcmp needs the game's script command tables (names, opcodes, parameter types). They are not
included in this repository. `geckcmp extract` reads them from your own installed `Geck.exe` and
from xNVSE's `DumpDocs` output, and stores them in `local/`, which is gitignored. Tests that use
game files read your installed copies and are skipped by default.

## Usage

```
geckcmp extract                     # vanilla tables from your Geck.exe -> local/tables/vanilla.json
geckcmp extract --live              # also read the full table (xNVSE + plugins) from a running GECK
                                    # -> local/tables/all.json (start the GECK through your mod
                                    # manager first, so xNVSE and its plugins are loaded)
geckcmp verify FalloutNV.esm        # compile every script, compare with the GECK's bytecode
geckcmp compile --plugin My.esp     # compile and write the results into the plugin
```

## License

MIT. See [LICENSE](LICENSE).
