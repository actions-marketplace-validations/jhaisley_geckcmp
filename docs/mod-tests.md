# Mod tests

`geckcmp verify` compiles every script's stored source and compares the result with the
bytecode, variables, references and header the plugin holds (see
[known-differences.md](known-differences.md) for how matching works). Mods compiled by the GECK
with xNVSE are a real-world test of the xNVSE syntax beyond the vanilla masters.

**Mods tested:** 35 plugins with scripts, on 2026-12-28 with geckcmp 79f1f98. 5,512 of 5,713
scripts identical (96.5%).

| Mod (folder) | Plugin | Identical | Main reasons for the rest |
|---|---|---|---|
| Advanced Recon - Main File 1 - TECH | Advanced Recon Tech.esm | 60 / 60 |  |
| Agua Fria | AguaFria.esm | 29 / 41 | unknown object (5); missing ) (3); `$` in arguments (2); unknown name (1) |
| Bad Touch NVSE | Bad Touch.esm | 3 / 4 | unknown name (1) |
| Beam Rifle Sniper Orange | Beam Rifle Sniper.esp | 1 / 1 |  |
| Better Brotherhood | Better Brotherhood.esm | 16 / 19 | `{` in expression (1); unknown name (1); bytecode differs (1) |
| Better Character Creation | Better Character Creation.esm | 3 / 4 | bytecode differs (1) |
| Cheat Terminal | FalloutNVCheatTerminal.esp | 7 / 7 |  |
| Christine Follower | ChristineFollower.esp | 4 / 5 | unknown object (1) |
| ChristineSniperStart | ChristineSniperStart.esp | 1 / 1 |  |
| Climate Control - 3D Rain | CC - 3D Rain.esp | 0 / 1 | bytecode differs (1) |
| Climate Control - Rain | CC - Rain.esp | 1 / 2 | bytecode differs (1) |
| DYNAVISION 3 | DYNAVISION 3.esm | 21 / 23 | `.` in expression (1); unknown object (1) |
| Enhanced Movement | Enhanced Movement.esp | 11 / 39 | unknown object (16); `.` in expression (4); `{` in expression (3); unknown name (2) |
| Essential DLC Enhancements Merged | DLC Enhancements.esp | 17 / 19 | `{` in expression (1); unknown object (1) |
| Fixed ESMs | DeadMoney.esm | 346 / 347 | unknown object (1) |
| Fixed ESMs | FalloutNV.esm | 2580 / 2581 | reads a variable its target no longer has (1) |
| Fixed ESMs | GunRunnersArsenal.esm | 28 / 28 |  |
| Fixed ESMs | HonestHearts.esm | 236 / 239 | unknown object (2); bytecode differs (1) |
| Fixed ESMs | LonesomeRoad.esm | 240 / 242 | unknown object (1); bytecode differs (1) |
| Fixed ESMs | OldWorldBlues.esm | 274 / 278 | unknown object (3); bytecode differs (1) |
| Goodies | ExtraGoodies.esp | 40 / 53 | unknown object (6); `{` in expression (5); bytecode differs (2) |
| Goodies | Goodies.esp | 84 / 109 | bytecode differs (15); `{` in expression (4); unknown name (3); reads a variable its target no longer has (1) |
| JIP Companions Command and Control | JIP Companions Command & Control.esp | 14 / 20 | `.` in expression (2); unknown object (2); unknown command (1); bytecode differs (1) |
| Just Assorted Mods | JustAssortedMods.esp | 10 / 52 | unknown object (19); bytecode differs (9); unknown name (6); `$` in arguments (3) |
| ML Utilities Checker | ML Utilities Checker.esm | 0 / 1 | bytecode differs (1) |
| Return to Sierra Madre | return_deadmoney.esp | 1 / 1 |  |
| Speculatores Augusti | SpeculatoresAugusti.esp | 35 / 35 |  |
| Sunshine on my Shoulders | Sunshine On My Shoulders.esm | 3 / 3 |  |
| The Living Desert - Main File | TLD_Travelers.esm | 53 / 53 |  |
| The Mod Configuration Menu | The Mod Configuration Menu.esp | 5 / 5 |  |
| Unofficial Patch NVSE Plus | Unofficial Patch NVSE Plus.esp | 56 / 70 | bytecode differs (4); missing ) (3); unknown name (3); unexpected , after let expression (1) |
| Vanessa | VanessaFollowerNV.esm | 305 / 308 | `GetSecondsPassed` in expression (1); unknown command (1); unknown object (1) |
| Vanilla UI Plus (New Vegas) | Vanilla UI Plus.esp | 3 / 7 | `$` in expression (1); `$` in arguments (1); unknown block type _Function (1); unknown name (1) |
| YUP - Base Game and All DLC | YUP - Base Game + All DLC.esm | 920 / 924 | bytecode differs (3); header differs (1) |
| YUPDate | YUPDate.esm | 105 / 131 | bytecode differs (24); missing ) (2) |

"Fixed ESMs" are VNV's patched copies of the vanilla masters, so their counts differ slightly
from the Steam masters in known-differences.md.

## What the failures are

- **Newer xNVSE syntax not supported yet:** lambdas (`{} => expr` and an inline
  `begin function {} ... end`, reported as `{` in an expression and as unknown name `begin`).
- **unknown object:** a name with no matching record. Some are stale records like the ones in
  known-differences.md; some are numbers given to a plugin command whose parameter types in the
  extracted table don't match (`AuxVarSetFlt "*_EMReloadJump" 0` in Enhanced Movement). Not yet
  sorted out.
- **`.` in expression:** a quest variable as a command's argument inside `if`
  (`if IsKeyPressed EMLean.iLeanLeftKey`).
- **bytecode differs:** compiles, but to different bytecode. Not yet investigated.

## Fixed while testing

- Source text ends at a NUL (many tools store SCTX with a terminator).
- A master's own masters that the plugin doesn't list (YUP and NVMIM patches) no longer stop it
  loading.
- `x = expr` without `let` compiles as `let x := expr`.
- Local variable order is ignored: xEdit saves variables sorted by index, the GECK in
  declaration order, and the game finds them by index.
- `Continue` and `Break` in `while` and `foreach` loops.
- A comma after the function in `Call` (`Call Fn, 20, 20`).
- Typed parameters in a function header (`Begin Function {ref rActor, int iCount}`) declare
  the ones not declared yet.
- FormIDs written in hex: bare with 6 to 8 digits (`... 0010AF14`), or quoted with any number
  of digits before a `.` or as an expression operand (`"127EAC".Disable`,
  `set rForm to "00107811"`).

## Running it

```powershell
geckcmp verify "<mods>\<Mod>\<Plugin>.esp" --data "<game>\Data" --data "<mods>\<Master's mod>"
```

Pass a `--data` folder for every mod that holds one of the plugin's masters.
