# geckcmp

A standalone compiler for Fallout: New Vegas scripts written in native GECK syntax, including the
xNVSE extensions (`let`, arrays, `while` loops, user-defined functions, `call`). It writes the
compiled script records straight into a plugin, so a build needs no GECK and no clicking.

**Status:** the compiler reproduces the GECK byte for byte on 3,703 of the 3,710 scripts in `FalloutNV.esm` and the DLC masters (the 7 left are stale records whose bytecode no longer matches their source; see [docs/known-differences.md](docs/known-differences.md)) and on all 35 scripts of a real xNVSE mod that uses `let`, arrays, loops, user-defined functions and `call`. Across 35 mod plugins with scripts it matches 5,671 of 5,713 scripts; the rest are stale records or use commands from xNVSE plugins not installed here (see [docs/mod-tests.md](docs/mod-tests.md)). `geckcmp compile` writes compiled scripts straight into a plugin.

## How it is checked

Every script the GECK has compiled carries its source text (SCTX) next to the GECK's own bytecode.
geckcmp compiles that source and must reproduce the GECK's output byte for byte: the vanilla
master files hold about 2,500 such scripts.

## Game data stays on your machine

geckcmp needs the game's script command tables (names, opcodes, parameter types). They are not
included in this repository. `geckcmp extract` reads them from your own installed `Geck.exe`,
and `geckcmp extract --live` adds the xNVSE and plugin commands from a running GECK. They are
stored in `local/` under the current folder, which is gitignored. Tests that use game files read
your installed copies and are skipped by default.

## Usage

```
geckcmp extract                     # vanilla tables from your Geck.exe -> local/tables/vanilla.json
geckcmp extract --live              # also read the full table (xNVSE + plugins) from a running GECK
                                    # -> local/tables/all.json (start the GECK through your mod
                                    # manager first, so xNVSE and its plugins are loaded)
geckcmp verify FalloutNV.esm        # compile every script, compare with the GECK's bytecode
geckcmp compile My.esp --scripts src/   # compile every script (from src/<EditorID>.gek, else the
                                        # stored source) and write the results into the plugin
geckcmp compile My.esp --dry-run        # report what would change, write nothing
geckcmp index FalloutNV.esm DeadMoney.esm ...   # small copies of masters for compiling elsewhere
```

## Compiling without the game

A runner doesn't need the full masters. `geckcmp index` writes a copy of each master, under the
same file name, that holds only what compiling against it uses: every record's signature,
FormID and EditorID, which script a quest or object runs, a placed reference's base object, and
each script's variables (their declarations, not their code). Models, text, dialogue and script
code are left out. The Steam masters and pre-order packs come to about 18 MB, 4 MB compressed,
against 235 MB for `FalloutNV.esm` alone.

Pass the index folder as `--data` in place of the Data folder. Compiling against it gives the
same bytecode as against the real masters: all of the mod tests and the DLC masters come out
the same either way. The index is still made from your game files, so it is for your own
machines and runners, not for publishing.

## GitHub Action

geckcmp can run in a mod's own CI, on Linux or Windows. It needs your game's masters
(`FalloutNV.esm` and the DLC masters) and the tables `geckcmp extract` makes, and neither may be
put in a public repository, so they have to be on the runner already: a
[self-hosted runner](https://docs.github.com/actions/hosting-your-own-runners), such as a small
Linux VM you copied them to once. The [index](#compiling-without-the-game) can stand in for the
masters. Master names are matched whatever their case, so a copy made on Windows works as it is. `extract` reads your `Geck.exe`, so make the tables on Windows once
and copy them over. Keep them in a folder of their own, outside the checkout:
`actions/checkout` cleans ignored files, `local/` included.

Check that every script in the plugin still compiles to the bytecode it holds:

```yaml
name: Scripts
on: [push, pull_request]
jobs:
  verify:
    runs-on: [self-hosted, linux]
    steps:
      - uses: actions/checkout@v4
      - uses: jhaisley/geckcmp@main
        with:
          plugin: MyMod.esp
          data: /srv/fnv/Data
          tables: /srv/fnv/tables/all.json
```

Compile `.gek` sources into the plugin and keep the result:

```yaml
      - uses: jhaisley/geckcmp@main
        with:
          command: compile
          plugin: build/MyMod.esp
          scripts: src/scripts
          data: /srv/fnv/Data
          tables: /srv/fnv/tables/all.json
      - uses: actions/upload-artifact@v4
        with:
          name: MyMod
          path: build/MyMod.esp
```

Inputs:

| Input | Default | |
|---|---|---|
| `command` | `verify` | `verify` or `compile` |
| `plugin` | (required) | the plugin to check or compile into |
| `data` | Windows: the Steam Data folder | folders to find masters in, one per line (the plugin's own folder is always searched) |
| `tables` | `local/tables/all.json`, else `vanilla.json` | the command tables |
| `scripts` | | `compile`: a folder of `<EditorID>.gek` sources |
| `args` | | more arguments, one per line (`--dry-run`, `--load`, `--no-packs`...) |
| `fail-on-mismatch` | `true` | `verify`: fail unless every script matches |
| `version` | `latest` | which geckcmp release to use |

`verify` sets the outputs `matched` and `total` and writes its result to the job summary. The
action needs PowerShell 7 (`pwsh`) on the runner; GitHub's hosted runners have it. It uses the
release's binary for x86-64 Linux (static, so any distribution) or Windows, and elsewhere builds
geckcmp with `cargo`.

## How `compile` numbers things

Like the GECK, geckcmp keeps a script's existing variable indices and reference list (save games
depend on variable indices) and only numbers new ones. Scripts that read other scripts'
variables (`Quest.var`) are compiled in passes until nothing changes, so declaration order does
not matter. A script whose output is unchanged is left byte-for-byte alone.

## AI policy

See [AI_POLICY.md](AI_POLICY.md) for how this project approaches AI tools, and what that means for
contributions.

## License

MIT. See [LICENSE](LICENSE).
