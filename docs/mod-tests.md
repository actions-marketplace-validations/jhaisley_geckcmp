# Mod tests

`geckcmp verify` compiles every script's stored source and compares the result with the
bytecode, variables, references and header the plugin holds (see
[known-differences.md](known-differences.md) for how matching works). Mods compiled by the GECK
with xNVSE are a real-world test of the xNVSE syntax beyond the vanilla masters.

**Setup:** a modlist that started as Viva New Vegas (VNV), with more mods added by hand, as
installed on 2026-12-28. Every plugin that holds scripts was checked against its masters from
the modlist and the game's Data folder. geckcmp
commit 03f7884, with command tables from `geckcmp extract --live` (xNVSE and its plugins loaded
in the GECK).

**Result:** 5,469 of 5,713 scripts identical (95.7%) across 35 plugins
with scripts. YUP ships twice, in "YUP - Base Game and All DLC" and its "(hidden LOD)" copy, with the same file; it is counted once.

| Mod (folder) | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| Advanced Recon - Main File 1 - TECH | Advanced Recon Tech.esm | 60 / 60 |  |
| Agua Fria | AguaFria.esm | 24 / 41 | `continue` not supported (6); unknown object (5); missing ) (3); `break` not supported (2) |
| Bad Touch NVSE | Bad Touch.esm | 3 / 4 | unknown name (1) |
| Beam Rifle Sniper Orange | Beam Rifle Sniper.esp | 1 / 1 |  |
| Better Brotherhood | Better Brotherhood.esm | 11 / 19 | typed function parameters (4); `{` in expression (1); unknown name (1); unknown object (1) |
| Better Character Creation | Better Character Creation.esm | 3 / 4 | bytecode differs (1) |
| Cheat Terminal | FalloutNVCheatTerminal.esp | 7 / 7 |  |
| Christine Follower | ChristineFollower.esp | 4 / 5 | unknown object (1) |
| ChristineSniperStart | ChristineSniperStart.esp | 0 / 1 | unknown object (1) |
| Climate Control - 3D Rain | CC - 3D Rain.esp | 0 / 1 | bytecode differs (1) |
| Climate Control - Rain | CC - Rain.esp | 1 / 2 | bytecode differs (1) |
| DYNAVISION 3 | DYNAVISION 3.esm | 21 / 23 | `.` in expression (1); unknown object (1) |
| Enhanced Movement | Enhanced Movement.esp | 11 / 39 | unknown object (15); `.` in expression (4); `{` in expression (3); unknown name (2) |
| Essential DLC Enhancements Merged | DLC Enhancements.esp | 17 / 19 | `{` in expression (1); unknown object (1) |
| Fixed ESMs | DeadMoney.esm | 346 / 347 | unknown object (1) |
| Fixed ESMs | FalloutNV.esm | 2580 / 2581 | reads a variable its target no longer has (1) |
| Fixed ESMs | GunRunnersArsenal.esm | 28 / 28 |  |
| Fixed ESMs | HonestHearts.esm | 236 / 239 | unknown object (2); bytecode differs (1) |
| Fixed ESMs | LonesomeRoad.esm | 240 / 242 | unknown object (1); bytecode differs (1) |
| Fixed ESMs | OldWorldBlues.esm | 274 / 278 | unknown object (3); bytecode differs (1) |
| Goodies | ExtraGoodies.esp | 40 / 53 | unknown object (6); `{` in expression (4); bytecode differs (2); typed function parameters (1) |
| Goodies | Goodies.esp | 82 / 109 | bytecode differs (15); `{` in expression (4); unknown name (3); `continue` not supported (2) |
| JIP Companions Command and Control | JIP Companions Command & Control.esp | 13 / 20 | `continue` not supported (3); `break` not supported (1); `.` in expression (1); unknown command (1) |
| Just Assorted Mods | JustAssortedMods.esp | 9 / 52 | unknown object (17); `continue` not supported (9); bytecode differs (6); unknown name (5) |
| ML Utilities Checker | ML Utilities Checker.esm | 0 / 1 | bytecode differs (1) |
| Return to Sierra Madre | return_deadmoney.esp | 1 / 1 |  |
| Speculatores Augusti | SpeculatoresAugusti.esp | 35 / 35 |  |
| Sunshine on my Shoulders | Sunshine On My Shoulders.esm | 3 / 3 |  |
| The Living Desert - Main File | TLD_Travelers.esm | 53 / 53 |  |
| The Mod Configuration Menu | The Mod Configuration Menu.esp | 5 / 5 |  |
| Unofficial Patch NVSE Plus | Unofficial Patch NVSE Plus.esp | 36 / 70 | `,` in Call (20); missing ) (3); bytecode differs (3); unknown name (2) |
| Vanessa | VanessaFollowerNV.esm | 305 / 308 | `GetSecondsPassed` in expression (1); unknown command (1); unknown object (1) |
| Vanilla UI Plus (New Vegas) | Vanilla UI Plus.esp | 3 / 7 | `$` in expression (1); `$` in arguments (1); unknown block type _Function (1); unknown name (1) |
| YUP - Base Game and All DLC | YUP - Base Game + All DLC.esm | 912 / 924 | expected a command (6); bytecode differs (3); `15F316` in expression (1); unknown object (1) |
| YUPDate | YUPDate.esm | 105 / 131 | bytecode differs (24); missing ) (2) |

"Fixed ESMs" are VNV's patched copies of the vanilla masters, so their counts differ slightly
from the Steam masters in known-differences.md.

Not checked:

- Advanced Recon Gear-Locations Doc Mitchell.esp (Advanced Recon Gear - Doc Mitchell Stash (CHEAT)): master Advanced Recon Gear.esm not found next to the plugin or in the data folders.
- Plugins with no scripts: Advanced Recon Armor.esp, Atmospheric Lighting Tweaks.esp, Bouncing Natural Breasts.esp, DIM TYPE3clothesRETAIL.esp, fixy crap ue.esp, FNV FaceGen Fix.esp, Goodies - Better Brotherhood Patch.esp, Goodies - Simple Character Expansions Patch.esp, HighPriorityLOD.esp, Landscape Disposition Fix.esm, Landscape Texture Improvements - YUP Patch.esm, Landscape Texture Improvements.esm, ModTest2.esp, MojaveDelight.esp, NVMIM - YUP Patch.esp, NVMIM - YUPDate Patch.esp, NVMIM.esp, Placement Fixes.esm, Simple Character Expansions.esm, Strip Lights Region Fix.esm, TreeLOD_Vanilla.esp, VNV LOD Plugins.esp.

## What the failures are

- **Newer xNVSE syntax not supported yet:** `continue` and `break`, commas between `Call`
  arguments, typed function parameters (`Begin Function {ref rQuest, int iObjective}`), lambdas
  (`{} => expr` and an inline `begin function {} ... end`, reported as `{` in an expression and
  as unknown name `begin`), FormIDs written as hex (`SetOnDialogTopicEventHandler ... 0010AF14`)
  or as strings (`"127EAC".Disable`, reported as "expected a command").
- **unknown object:** a name with no matching record. Some are hex FormIDs (above), some are
  stale records like the ones in known-differences.md. Not yet sorted out.
- **bytecode differs:** compiles, but to different bytecode. Not yet investigated.

## Fixed while testing

- Source text ends at a NUL (many tools store SCTX with a terminator).
- A master's own masters that the plugin doesn't list (YUP and NVMIM patches) no longer stop it
  loading.
- `x = expr` without `let` compiles as `let x := expr`.
- Local variable order is ignored: xEdit saves variables sorted by index, the GECK in
  declaration order, and the game finds them by index.

## Running it

```powershell
geckcmp verify "<mods>\<Mod>\<Plugin>.esp" --data "<game>\Data" --data "<mods>\<Master's mod>"
```

Pass a `--data` folder for every mod that holds one of the plugin's masters.
