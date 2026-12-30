# geckcmp

[![Built with geckcmp](https://img.shields.io/badge/built_with-geckcmp-darkorange?style=for-the-badge)](https://github.com/jhaisley/geckcmp)
[![CI](https://img.shields.io/github/actions/workflow/status/jhaisley/geckcmp/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/jhaisley/geckcmp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jhaisley/geckcmp?style=for-the-badge)](https://github.com/jhaisley/geckcmp/releases/latest)
[![GitHub Marketplace](https://img.shields.io/badge/Marketplace-geckcmp-blue?style=for-the-badge&logo=github)](https://github.com/marketplace/actions/geckcmp)
[![License: MIT](https://img.shields.io/github/license/jhaisley/geckcmp?style=for-the-badge)](LICENSE)

A standalone compiler for Fallout: New Vegas scripts written in native GECK syntax, including the
xNVSE extensions (`let`, arrays, `while`/`foreach`/`ForEachAlt` loops, user-defined functions,
`call`). It writes the compiled script records straight into a plugin, so a build needs no GECK
and no clicking.

**Status:** the compiler reproduces the GECK byte for byte on 3,703 of the 3,710 scripts in `FalloutNV.esm` and the DLC masters (the 7 left are stale records whose bytecode no longer matches their source; see [docs/known-differences.md](docs/known-differences.md)) and on all 41 scripts of a real xNVSE mod that uses `let`, arrays, loops, user-defined functions and `call`. Across 35 mod plugins with scripts it matches 5,677 of 5,719 scripts; the rest are stale records, or call commands their plugins have since retired (see [docs/mod-tests.md](docs/mod-tests.md)). `geckcmp compile` writes compiled scripts straight into a plugin.

## How it is checked

Every script the GECK has compiled carries its source text (SCTX) next to the GECK's own bytecode.
geckcmp compiles that source and must reproduce the GECK's output byte for byte: the vanilla
master files hold about 2,500 such scripts.

## Game data stays on your machine

geckcmp needs the game's script command tables (names, opcodes, parameter types). They are not
included in this repository. `geckcmp extract` reads them from your own installed `Geck.exe`,
and `geckcmp extract --live` adds the xNVSE and plugin commands from a running GECK. They are
stored in `local/` under the current folder. When geckcmp creates `local/` it also writes a
`local/.gitignore` containing `*`, so nothing in it can be committed by accident (it leaves an
existing `.gitignore` alone; this repository's own `.gitignore` covers `/local` too). Tests that
use game files read your installed copies and are skipped by default.

## Usage

```
geckcmp extract                     # vanilla tables from your Geck.exe -> local/tables/vanilla.json
geckcmp extract --live              # also read the full table (xNVSE + plugins) from a running GECK
                                    # -> local/tables/all.json (start the GECK through your mod
                                    # manager first, so xNVSE and its plugins are loaded)
                                    # fails, writing nothing, if the running GECK disagrees with
                                    # Geck.exe on disk about the vanilla commands
                                    # (--allow-mismatch writes all.json anyway)
geckcmp verify FalloutNV.esm        # compile every script, compare with the GECK's bytecode
geckcmp compile My.esp --scripts src/   # compile every script (from src/<EditorID>.gek, else the
                                        # stored source) and write the results into the plugin
                                        # a src/<EditorID>.gek with no record in the plugin gets a
                                        # new script record (see "New scripts" below)
geckcmp compile My.esp --dry-run        # report what would change, write nothing
geckcmp compile My.esp --embedded       # also the scripts inside other records (terminal menu
                                        # items, dialogue and quest-stage results), from their text
geckcmp verify FalloutNV.esm --embedded # check those embedded scripts against the GECK's
geckcmp compile My.esp --scripts src/   # src/<Record>.<n>.gek: the source of that record's
                                        # embedded script n (numbered as verify shows them,
                                        # <Record> its EditorID, or its FormID in hex)
geckcmp index FalloutNV.esm DeadMoney.esm ...   # small copies of masters for compiling elsewhere
```

### Exit codes

| Code | Meaning |
|---|---|
| 0 | success (`verify`: at least one script, and every script compiled to its stored bytecode) |
| 1 | an error (a missing file or master, a script that fails to compile in `compile`...) |
| 2 | bad command line (from the argument parser) |
| 3 | `verify` only: some scripts failed to compile or differ from the stored bytecode |
| 4 | `verify` only: no scripts found to check (the plugin has none, or `--only` matched none) |

Text taken from a plugin (EditorIDs, names) is printed with control characters, newlines
included, escaped as `\xNN`, so a hostile plugin cannot forge lines in a CI log.
`geckcmp index` refuses to write an index over the master it reads from.

### New scripts

A `src/<EditorID>.gek` whose EditorID no record of the plugin has gets a new SCPT record, so a
mod's scripts can live entirely in files. `compile` prints `created <EditorID> <FormID>` for each
(with `--dry-run` too, which writes nothing). The record takes the next free FormID from the
plugin's header (and bumps it), and goes in the plugin's SCPT group, which is created where the
GECK keeps it if the plugin has none. Other scripts in the same run can refer to the new one by
EditorID (`call NewFn`).

The script type is `effect` when the source has a `ScriptEffectStart`, `ScriptEffectUpdate` or
`ScriptEffectFinish` block, otherwise `object`. A line comment forces it:

```
; geckcmp: quest
```

(`object` and `effect` work too.) If a master already defines a script with that EditorID,
or the EditorID belongs to a record that is not a script, compile stops with an error: override
the script in the plugin first, as the GECK or xEdit would. Files named like `Name.0.gek` are
sources for embedded scripts, not script records.

Source that the GECK would refuse (a Begin block with no `End`, a command outside any block, a
missing required argument, a command called on a quest...) is an error. What the GECK accepts
but is almost certainly a mistake (an operand with no operator before it, a `*` that ends a
command's arguments...) compiles as the GECK compiles it, with a `warning:` line for each.
See [docs/known-differences.md](docs/known-differences.md#checks-for-new-scripts).

An `info:` line notes something worth knowing that is neither an error nor a likely mistake. For
now that is `ForEachAlt`: geckcmp compiles it in GECK syntax, but the GECK and xNVSE's own
GECK-syntax compiler (Hot Reload, `CompileScript`) refuse it, because xNVSE's loop check before
compiling doesn't know it. The game runs it, and it is several times faster than `foreach` over
an array; only xNVSE's newer `name X;` script compiler writes it otherwise.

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

## Checking the tables against plugin sources

`extract --live` reads the xNVSE and plugin commands from a running GECK, so the tables are what
your installed plugins define. Three scripts in `tools/` check that against the plugins'
published source: for every command a plugin registers, its name, short name, parameter count,
parameter types and optional flags must match `local/tables/all.json`. The JIP and JohnnyGuitar
checks also compute each command's opcode from the source's registration order and compare at
that opcode (`jgcmp.py` checks ITR NVSE and ShowOff too). Each exits 1 when anything differs.
Rerun them after updating xNVSE or a plugin (and rerunning `extract --live`).

Check out the source version that matches what you have installed:

```
git clone --depth 1 --branch 6.4.9 https://github.com/xNVSE/NVSE xnvse
uv run tools/nvsecmp.py xnvse

git clone https://github.com/jazzisparis/JIP-LN-NVSE jip
git -C jip checkout $(git -C jip log -1 --format=%h --grep "Update 57.30")
uv run tools/jipcmp.py jip

git clone https://github.com/carxt/JohnnyGuitarNVSE jg
git -C jg checkout 0eaeb5f          # 5.28 as released; not every release is tagged
uv run tools/jgcmp.py jg

git clone https://github.com/Demorome/ShowOff-NVSE showoff
git -C showoff checkout 3df48c8     # 1.84 as released
uv run tools/jgcmp.py showoff --main SHOWOFF-NVSE/ShowOffNVSE.cpp

git clone https://github.com/Into-The-Rough/itr-nvse itr
git -C itr checkout c178f65         # 2.3.1 as released
uv run tools/jgcmp.py itr --main itr-nvse/main.cpp
```

With xNVSE 6.4.9, JohnnyGuitar 5.28 and ITR NVSE 2.3.1 installed, their checks give no
differences. A JohnnyGuitar commit that doesn't match the release shows commands one opcode off.
ShowOff 1.84 matches every command's opcode and name; 22 of its commands give their parameters as
`reinterpret_cast` of xNVSE's arrays or are defined in a way the script doesn't read yet, and one
short name differs because Windows' headers turn `CreateDirectory` into `CreateDirectoryA` when
the plugin is built.

The JIP check finds differences that aren't JIP's: other plugins change JIP's commands when they
load. JohnnyGuitar 5.28 adds optional parameters to `Search`, `GetCursorPos`, `SetCursorPos` and
`ClearDeadActors` and makes a third parameter optional on nine more, and xNVSE 6.4.6 renames
JIP's `ar_Cat` to `JIP_ar_Cat`. The tables are right to have them: they are what the GECK
compiles with. With JohnnyGuitar 5.20 and xNVSE 6.4.5, JIP LN 57.30 gives no differences.

The xNVSE check skips its debug-only commands and the `con_` commands it copies from the console
table at runtime. `jgcmp.py` reads macro signatures rather than assuming them, reads commands
written as literal `CommandInfo` structs too, follows the calls from `NVSEPlugin_Load` into the
functions that register commands, and leaves out what only a debug build registers, so with
`--main` it works for other plugins built on the xNVSE headers. The scripts only read the
source; nothing from it is copied into this repository.

## GitHub Action

geckcmp can run in a mod's CI on Linux or Windows, as the
[geckcmp action](https://github.com/marketplace/actions/geckcmp) on the GitHub Marketplace. The
runner needs two things made from your own copy of the game:

- the command tables, from `geckcmp extract` (`extract --live`, for xNVSE and plugin commands,
  needs Windows and a running GECK);
- the masters, or their [index](#compiling-without-the-game).

Both come from Bethesda's files, so keep them out of public repositories and give the runner its
own copy, for example on a
[self-hosted runner](https://docs.github.com/actions/hosting-your-own-runners). Store them
outside the checkout: `actions/checkout` deletes ignored files such as `local/`.

> **Warning: self-hosted runners and pull requests.** In a public repository, a workflow that
> runs on `pull_request` runs a fork's code, which can be anything, on your runner with your game
> files and network access. That is why the example below triggers on `push` only. Don't use a
> self-hosted runner for pull requests from forks of a public repository; see GitHub's
> [security hardening for self-hosted runners](https://docs.github.com/actions/security-for-github-actions/security-guides/security-hardening-for-github-actions#hardening-for-self-hosted-runners).
> For fork pull requests, use a GitHub-hosted runner with the small [index](#compiling-without-the-game)
> of the masters instead, or run the check after a maintainer has reviewed the change.

Check that every script in the plugin still compiles to the bytecode it holds:

```yaml
name: Scripts
on: [push]
jobs:
  verify:
    runs-on: [self-hosted, linux]
    steps:
      - uses: actions/checkout@v4
      - uses: jhaisley/geckcmp@v0.3.0
        with:
          plugin: MyMod.esp
          data: /srv/fnv/Data
          tables: /srv/fnv/tables/all.json
```

Compile `.gek` sources into the plugin and keep the result:

```yaml
      - uses: jhaisley/geckcmp@v0.3.0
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
| `fail-on-mismatch` | `true` | `verify`: fail unless every script matches. With `false`, scripts that differ don't fail the step, but a real error (a missing master, no scripts found) still does |
| `version` | the release matching the action's own ref | which geckcmp release to use: a tag like `v0.3.0`, or `latest` |

Pin the action to a release tag (`jhaisley/geckcmp@v0.3.0`) and it runs that release's binary;
at a branch or a commit SHA it falls back to the latest release (and says so in the log).
The action checks the downloaded archive against the release's `SHA256SUMS` and fails if it
doesn't match; v0.2.1 and earlier have no `SHA256SUMS`, which only draws a warning.

`verify` sets the outputs `matched` and `total` and writes its result to the job summary. The
action needs PowerShell 7 (`pwsh`) on the runner; GitHub's hosted runners have it. It uses the
release's binary for x86-64 Linux (static, so any distribution) or Windows, and elsewhere builds
geckcmp with `cargo`.

## How `compile` numbers things

Like the GECK, geckcmp keeps a script's existing variable indices and reference list (save games
depend on variable indices) and only numbers new ones. Scripts that read other scripts'
variables (`Quest.var`) are compiled in passes until nothing changes, so a variable added in the
same compile is found and declaration order does
not matter. A script whose output is unchanged is left byte-for-byte alone.

## AI policy

See [AI_POLICY.md](AI_POLICY.md) for how this project approaches AI tools, and what that means for
contributions.

## License

MIT. See [LICENSE](LICENSE).
